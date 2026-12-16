//! 会话进程树资源采集：CPU / 内存 / 句柄数（按平台能力）+ 时间窗口节流。
//!
//! 采集只读取进程观测信息，不修改进程状态；采样频率受 `min_interval_ms`
//! 限制，UI 高频轮询时直接复用缓存结果。

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use mview_application::ports::{ResourceMonitor, ResourceUsage, RuntimeRepository};
use mview_shared::error::AppResult;
use mview_shared::now_unix_millis;

/// 默认节流窗口（毫秒）。
pub const DEFAULT_SAMPLE_INTERVAL_MS: i64 = 500;

pub struct SystemResourceMonitor {
    instances: Arc<dyn RuntimeRepository>,
    min_interval_ms: i64,
    cache: Mutex<HashMap<String, ResourceUsage>>,
}

impl SystemResourceMonitor {
    pub fn new(instances: Arc<dyn RuntimeRepository>) -> Self {
        Self::with_interval(instances, DEFAULT_SAMPLE_INTERVAL_MS)
    }

    pub fn with_interval(instances: Arc<dyn RuntimeRepository>, min_interval_ms: i64) -> Self {
        Self {
            instances,
            min_interval_ms: min_interval_ms.max(0),
            cache: Mutex::new(HashMap::new()),
        }
    }

    fn cached_fresh(&self, session_id: &str, now_ms: i64) -> Option<ResourceUsage> {
        let cache = self.cache.lock().ok()?;
        let cached = cache.get(session_id)?;
        if now_ms.saturating_sub(cached.sampled_at_ms) < self.min_interval_ms {
            Some(cached.clone())
        } else {
            None
        }
    }
}

#[async_trait]
impl ResourceMonitor for SystemResourceMonitor {
    async fn sample(&self, session_id: &str) -> AppResult<Option<ResourceUsage>> {
        let now_ms = now_unix_millis();
        if let Some(cached) = self.cached_fresh(session_id, now_ms) {
            return Ok(Some(cached));
        }
        let Some(instance) = self.instances.latest_for_session(session_id).await? else {
            return Ok(None);
        };
        if !instance.state.is_active() {
            return Ok(None);
        }
        let Some(pid) = instance.pid else {
            return Ok(None);
        };
        let Some(tree) = sample_process_tree(pid) else {
            return Ok(None);
        };
        // 采样时刻在采集完成后记录，避免阻塞式采样耗时被计入节流窗口。
        let sampled_at_ms = now_unix_millis();
        let usage = ResourceUsage {
            session_id: session_id.to_string(),
            pid: Some(pid),
            cpu_percent: tree.cpu_percent,
            memory_bytes: tree.memory_bytes,
            handle_count: tree.handle_count,
            process_count: tree.process_count,
            sampled_at_ms,
        };
        if let Ok(mut cache) = self.cache.lock() {
            cache.insert(session_id.to_string(), usage.clone());
        }
        Ok(Some(usage))
    }

    async fn sample_all(&self) -> AppResult<Vec<ResourceUsage>> {
        let active = self.instances.list_active().await?;
        let mut results = Vec::new();
        for instance in active {
            if let Some(usage) = self.sample(&instance.session_id).await? {
                results.push(usage);
            }
        }
        Ok(results)
    }
}

struct TreeUsage {
    cpu_percent: Option<f64>,
    memory_bytes: Option<u64>,
    handle_count: Option<u32>,
    process_count: u32,
}

#[cfg(unix)]
fn sample_process_tree(root_pid: u32) -> Option<TreeUsage> {
    let output = std::process::Command::new("ps")
        .args(["-axo", "pid=,ppid=,pcpu=,rss="])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut stats: HashMap<u32, (f64, u64)> = HashMap::new();
    for line in stdout.lines() {
        let mut parts = line.split_whitespace();
        let (Some(pid), Some(ppid), Some(cpu), Some(rss)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let (Ok(pid), Ok(ppid), Ok(cpu), Ok(rss)) = (
            pid.parse::<u32>(),
            ppid.parse::<u32>(),
            cpu.parse::<f64>(),
            rss.parse::<u64>(),
        ) else {
            continue;
        };
        stats.insert(pid, (cpu, rss));
        children.entry(ppid).or_default().push(pid);
    }
    if !stats.contains_key(&root_pid) {
        return None;
    }
    let mut queue = vec![root_pid];
    let mut seen = std::collections::HashSet::new();
    let mut total_cpu = 0.0_f64;
    let mut total_rss_kb = 0_u64;
    let mut count = 0_u32;
    while let Some(pid) = queue.pop() {
        if !seen.insert(pid) {
            continue;
        }
        if !stats.contains_key(&pid) {
            continue;
        }
        if let Some((cpu, rss)) = stats.get(&pid) {
            total_cpu += *cpu;
            total_rss_kb = total_rss_kb.saturating_add(*rss);
            count += 1;
        }
        if let Some(kids) = children.get(&pid) {
            queue.extend(kids.iter().copied());
        }
    }
    Some(TreeUsage {
        cpu_percent: Some((total_cpu * 100.0).round() / 100.0),
        memory_bytes: Some(total_rss_kb.saturating_mul(1024)),
        handle_count: None,
        process_count: count,
    })
}

#[cfg(windows)]
fn sample_process_tree(root_pid: u32) -> Option<TreeUsage> {
    let script = "Get-CimInstance Win32_Process | ForEach-Object { \"$($_.ProcessId)|$($_.ParentProcessId)|$($_.WorkingSetSize)|$($_.HandleCount)\" }";
    let output = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut stats: HashMap<u32, (u64, u32)> = HashMap::new();
    for line in stdout.lines() {
        let parts: Vec<&str> = line.trim().split('|').collect();
        if parts.len() < 4 {
            continue;
        }
        let (Ok(pid), Ok(ppid), Ok(rss), Ok(handles)) = (
            parts[0].parse::<u32>(),
            parts[1].parse::<u32>(),
            parts[2].parse::<u64>(),
            parts[3].parse::<u32>(),
        ) else {
            continue;
        };
        stats.insert(pid, (rss, handles));
        children.entry(ppid).or_default().push(pid);
    }
    if !stats.contains_key(&root_pid) {
        return None;
    }
    let mut queue = vec![root_pid];
    let mut seen = std::collections::HashSet::new();
    let mut total_rss = 0_u64;
    let mut total_handles = 0_u32;
    let mut count = 0_u32;
    while let Some(pid) = queue.pop() {
        if !seen.insert(pid) {
            continue;
        }
        let Some((rss, handles)) = stats.get(&pid) else {
            continue;
        };
        total_rss = total_rss.saturating_add(*rss);
        total_handles = total_handles.saturating_add(*handles);
        count += 1;
        if let Some(kids) = children.get(&pid) {
            queue.extend(kids.iter().copied());
        }
    }
    Some(TreeUsage {
        cpu_percent: None,
        memory_bytes: Some(total_rss),
        handle_count: Some(total_handles),
        process_count: count,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use mview_application::ports::RuntimeRepository;
    use mview_domain::browser::BrowserState;
    use mview_domain::runtime::RuntimeInstance;
    use mview_shared::error::AppResult;

    use super::*;

    struct CurrentProcessRepo {
        pid: u32,
    }

    #[async_trait]
    impl RuntimeRepository for CurrentProcessRepo {
        async fn find_active_for_session(
            &self,
            _session_id: &str,
        ) -> AppResult<Option<RuntimeInstance>> {
            Ok(None)
        }
        async fn find_active_for_profile(
            &self,
            _profile_id: &str,
        ) -> AppResult<Option<RuntimeInstance>> {
            Ok(None)
        }
        async fn latest_for_session(&self, session_id: &str) -> AppResult<Option<RuntimeInstance>> {
            Ok(Some(instance(session_id, self.pid)))
        }
        async fn list_active(&self) -> AppResult<Vec<RuntimeInstance>> {
            Ok(vec![instance("s1", self.pid)])
        }
        async fn list_latest(&self) -> AppResult<Vec<RuntimeInstance>> {
            Ok(vec![instance("s1", self.pid)])
        }
        async fn save(&self, _instance: &RuntimeInstance) -> AppResult<()> {
            Ok(())
        }
    }

    fn instance(session_id: &str, pid: u32) -> RuntimeInstance {
        RuntimeInstance {
            id: "rt".into(),
            session_id: session_id.into(),
            profile_id: "profile".into(),
            pid: Some(pid),
            process_started_at: Some(1),
            exe_path: None,
            chrome_version: None,
            profile_dir: "/tmp/profile".into(),
            debug_port: None,
            ws_endpoint: None,
            state: BrowserState::Running,
            last_heartbeat_at: None,
            error_code: None,
            started_at: 1,
            stopped_at: None,
        }
    }

    #[tokio::test]
    async fn samples_current_process_and_throttles() {
        let repo: Arc<dyn RuntimeRepository> = Arc::new(CurrentProcessRepo {
            pid: std::process::id(),
        });
        let monitor = SystemResourceMonitor::with_interval(repo, 80);
        let first = monitor.sample("s1").await.unwrap().expect("usage");
        assert_eq!(first.session_id, "s1");
        assert!(first.process_count >= 1);
        #[cfg(unix)]
        {
            assert!(first.memory_bytes.unwrap_or(0) > 0);
            assert!(first.cpu_percent.is_some());
        }

        // 节流窗口内返回缓存（采样时间不变）。
        tokio::time::sleep(Duration::from_millis(20)).await;
        let cached = monitor.sample("s1").await.unwrap().expect("cached usage");
        assert_eq!(cached.sampled_at_ms, first.sampled_at_ms);

        // 超过窗口后重新采样。
        tokio::time::sleep(Duration::from_millis(90)).await;
        let refreshed = monitor
            .sample("s1")
            .await
            .unwrap()
            .expect("refreshed usage");
        assert!(refreshed.sampled_at_ms > first.sampled_at_ms);
    }
}
