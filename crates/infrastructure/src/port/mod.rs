//! 端口管理适配器：动态模式与固定区间模式（租约 + OS 探测）。
//!
//! 端口不能仅凭数据库记录判断可用，必须向 OS 核对。

use std::collections::HashMap;
use std::net::TcpListener;
use std::sync::Mutex;

use mview_domain::port::{PortLease, PortMode};
use mview_shared::error::{AppError, AppResult};

pub fn is_port_available(port: u16) -> bool {
    if port == 0 {
        return false;
    }
    TcpListener::bind(("127.0.0.1", port)).is_ok()
}

pub fn validate_mode(mode: &PortMode) -> AppResult<()> {
    mode.validate()
        .map_err(|e| AppError::new("VALIDATION_INVALID", e.to_string()))
}

/// 端口租约管理：动态模式返回 0（由 Chrome 自身选择端口），
/// 固定区间模式在区间内执行租约 + OS 可用性探测。
#[derive(Default)]
pub struct PortAllocator {
    leases: Mutex<HashMap<u16, String>>,
}

impl PortAllocator {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn acquire(&self, mode: &PortMode, session_id: &str) -> AppResult<PortLease> {
        validate_mode(mode)?;
        match mode {
            PortMode::Dynamic => Ok(PortLease {
                session_id: session_id.to_string(),
                port: 0,
            }),
            PortMode::FixedRange { start, end } => {
                let mut leases = self
                    .leases
                    .lock()
                    .map_err(|_| AppError::internal("port allocator lock poisoned"))?;
                // 同一会话的重复租约先幂等释放，避免自锁。
                leases.retain(|_, holder| holder != session_id);
                for port in *start..=*end {
                    if leases.contains_key(&port) {
                        continue;
                    }
                    if !is_port_available(port) {
                        continue;
                    }
                    leases.insert(port, session_id.to_string());
                    return Ok(PortLease {
                        session_id: session_id.to_string(),
                        port,
                    });
                }
                Err(AppError::new(
                    "PORT_UNAVAILABLE",
                    format!("no available debugging port in range {start}-{end}"),
                ))
            }
        }
    }

    /// 幂等释放租约：仅当当前持有者匹配时才移除。
    pub fn release(&self, lease: &PortLease) {
        if lease.port == 0 {
            return;
        }
        if let Ok(mut leases) = self.leases.lock() {
            if leases.get(&lease.port).map(String::as_str) == Some(lease.session_id.as_str()) {
                leases.remove(&lease.port);
            }
        }
    }

    pub fn release_session(&self, session_id: &str) {
        if let Ok(mut leases) = self.leases.lock() {
            leases.retain(|_, holder| holder != session_id);
        }
    }

    /// 应用重启对账时恢复固定端口占用关系，防止后续启动复用同一端口。
    pub fn reserve(&self, port: u16, session_id: &str) {
        if port == 0 {
            return;
        }
        if let Ok(mut leases) = self.leases.lock() {
            leases.entry(port).or_insert_with(|| session_id.to_string());
        }
    }

    pub fn leased_ports(&self) -> Vec<u16> {
        self.leases
            .lock()
            .map(|leases| leases.keys().copied().collect())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dynamic_mode_returns_zero_port() {
        let allocator = PortAllocator::new();
        let lease = allocator.acquire(&PortMode::Dynamic, "s1").unwrap();
        assert_eq!(lease.port, 0);
        allocator.release(&lease);
    }

    #[test]
    fn fixed_range_allocates_and_releases_distinct_ports() {
        // 在高端临时端口区间寻找一个当前可同时租出两个端口的测试区间；
        // OS 端口存在并发抢占，采用直接尝试分配避免检查与使用之间的竞态。
        let mut chosen = None;
        for base in (50_000..60_000).step_by(2) {
            if !is_port_available(base) || !is_port_available(base + 1) {
                continue;
            }
            let mode = PortMode::FixedRange {
                start: base,
                end: base + 1,
            };
            let allocator = PortAllocator::new();
            let Ok(lease1) = allocator.acquire(&mode, "s1") else {
                continue;
            };
            let Ok(lease2) = allocator.acquire(&mode, "s2") else {
                allocator.release(&lease1);
                continue;
            };
            chosen = Some((allocator, mode, lease1, lease2));
            break;
        }
        let (allocator, mode, lease1, lease2) = chosen.expect("no free port pair in range");
        assert_ne!(lease1.port, lease2.port);
        let err = allocator.acquire(&mode, "s3").unwrap_err();
        assert_eq!(err.code, "PORT_UNAVAILABLE");

        allocator.release(&lease1);
        let lease3 = allocator.acquire(&mode, "s3").unwrap();
        assert_eq!(lease3.port, lease1.port);
        allocator.release(&lease2);
        allocator.release(&lease3);
        assert!(allocator.leased_ports().is_empty());
    }

    #[test]
    fn rejects_invalid_range() {
        let allocator = PortAllocator::new();
        let err = allocator
            .acquire(
                &PortMode::FixedRange {
                    start: 40000,
                    end: 30000,
                },
                "s1",
            )
            .unwrap_err();
        assert_eq!(err.code, "VALIDATION_INVALID");
    }
}
