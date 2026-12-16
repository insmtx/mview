//! Profile 用例：独立目录创建、克隆（白名单清锁）、回收区删除与占用检查。

use std::sync::Arc;

use async_trait::async_trait;
use mview_domain::profile::{Profile, ProfileStat};
use mview_shared::error::{AppError, AppResult};
use mview_shared::now_unix_secs;
use uuid::Uuid;

use crate::ports::{ProfileFs, ProfileRepository, RuntimeQuery};

/// Profile 一致性检查中的单条问题。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileConsistencyIssue {
    /// missing_directory / orphan_directory / size_mismatch
    pub kind: String,
    pub profile_id: Option<String>,
    pub directory: String,
    pub message: String,
}

/// 数据库元数据与受管 Profile 目录的一致性检查结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileConsistencyReport {
    pub profile_count: u32,
    pub directory_count: u32,
    pub issues: Vec<ProfileConsistencyIssue>,
}

#[async_trait]
pub trait ProfileService: Send + Sync {
    async fn create_profile(&self) -> AppResult<Profile>;
    async fn clone_profile(&self, source_profile_id: &str) -> AppResult<Profile>;
    async fn delete_profile(&self, profile_id: &str, remove_directory: bool) -> AppResult<()>;
    async fn stat(&self, profile_id: &str) -> AppResult<ProfileStat>;
    async fn get(&self, profile_id: &str) -> AppResult<Option<Profile>>;
    async fn list(&self) -> AppResult<Vec<Profile>>;
    /// 检查数据库元数据与磁盘目录是否一致（缺失目录、孤立目录、大小不一致）。
    async fn check_consistency(&self) -> AppResult<ProfileConsistencyReport>;
}

pub struct ProfileServiceImpl {
    profiles: Arc<dyn ProfileRepository>,
    fs: Arc<dyn ProfileFs>,
    runtime: Arc<dyn RuntimeQuery>,
}

impl ProfileServiceImpl {
    pub fn new(
        profiles: Arc<dyn ProfileRepository>,
        fs: Arc<dyn ProfileFs>,
        runtime: Arc<dyn RuntimeQuery>,
    ) -> Self {
        Self {
            profiles,
            fs,
            runtime,
        }
    }
}

#[async_trait]
impl ProfileService for ProfileServiceImpl {
    async fn create_profile(&self) -> AppResult<Profile> {
        let id = Uuid::new_v4().to_string();
        let directory = self.fs.create_directory(&id).await?;
        let profile = Profile {
            id: id.clone(),
            directory,
            size: 0,
            chrome_version: None,
            created_at: now_unix_secs(),
            last_used_at: None,
        };
        if let Err(err) = self.profiles.save(&profile).await {
            // 补偿事务：数据库写入失败时回滚目录。
            let _ = self.fs.remove_directory(&id).await;
            return Err(err);
        }
        Ok(profile)
    }

    async fn clone_profile(&self, source_profile_id: &str) -> AppResult<Profile> {
        let source = self
            .profiles
            .get(source_profile_id)
            .await?
            .ok_or_else(|| AppError::new("PROFILE_NOT_FOUND", "source profile not found"))?;

        if self.runtime.is_profile_active(&source.id).await? {
            return Err(AppError::new(
                "PROFILE_BUSY",
                "source profile is in use; stop the session before cloning",
            ));
        }

        let new_id = Uuid::new_v4().to_string();
        let directory = self.fs.clone_directory(&source.id, &new_id).await?;
        let stat = self.fs.stat(&new_id).await.unwrap_or(ProfileStat {
            profile_id: new_id.clone(),
            size: 0,
            file_count: 0,
            exists: true,
        });
        let profile = Profile {
            id: new_id.clone(),
            directory,
            size: stat.size,
            chrome_version: source.chrome_version.clone(),
            created_at: now_unix_secs(),
            last_used_at: None,
        };
        if let Err(err) = self.profiles.save(&profile).await {
            let _ = self.fs.remove_directory(&new_id).await;
            return Err(err);
        }
        Ok(profile)
    }

    async fn delete_profile(&self, profile_id: &str, remove_directory: bool) -> AppResult<()> {
        let profile = self
            .profiles
            .get(profile_id)
            .await?
            .ok_or_else(|| AppError::new("PROFILE_NOT_FOUND", "profile not found"))?;

        if self.runtime.is_profile_active(&profile.id).await? {
            return Err(AppError::new(
                "PROFILE_BUSY",
                "profile is in use by a running session",
            ));
        }

        if remove_directory {
            // 先处理文件系统，失败时保留记录以便重试。
            self.fs.remove_directory(&profile.id).await?;
        }
        self.profiles.delete(&profile.id).await
    }

    async fn stat(&self, profile_id: &str) -> AppResult<ProfileStat> {
        if self.profiles.get(profile_id).await?.is_none() {
            return Err(AppError::new("PROFILE_NOT_FOUND", "profile not found"));
        }
        self.fs.stat(profile_id).await
    }

    async fn get(&self, profile_id: &str) -> AppResult<Option<Profile>> {
        self.profiles.get(profile_id).await
    }

    async fn list(&self) -> AppResult<Vec<Profile>> {
        self.profiles.list().await
    }

    async fn check_consistency(&self) -> AppResult<ProfileConsistencyReport> {
        let profiles = self.profiles.list().await?;
        let directories = self.fs.list_directories().await?;
        let mut issues = Vec::new();

        for profile in &profiles {
            let stat = self.fs.stat(&profile.id).await?;
            if !stat.exists {
                issues.push(ProfileConsistencyIssue {
                    kind: "missing_directory".to_string(),
                    profile_id: Some(profile.id.clone()),
                    directory: profile.directory.clone(),
                    message: "profile metadata exists but directory is missing".to_string(),
                });
            } else if stat.size != profile.size {
                issues.push(ProfileConsistencyIssue {
                    kind: "size_mismatch".to_string(),
                    profile_id: Some(profile.id.clone()),
                    directory: profile.directory.clone(),
                    message: format!(
                        "recorded size {} differs from on-disk size {}",
                        profile.size, stat.size
                    ),
                });
            }
        }

        let known_profile_ids: std::collections::HashSet<&str> =
            profiles.iter().map(|p| p.id.as_str()).collect();
        for directory in &directories {
            if !known_profile_ids.contains(directory.as_str()) {
                issues.push(ProfileConsistencyIssue {
                    kind: "orphan_directory".to_string(),
                    profile_id: None,
                    directory: format!("profiles/{directory}"),
                    message: "profile directory has no database metadata".to_string(),
                });
            }
        }

        Ok(ProfileConsistencyReport {
            profile_count: profiles.len() as u32,
            directory_count: directories.len() as u32,
            issues,
        })
    }
}
