//! Profile 用例：独立目录创建、克隆（白名单清锁）、回收区删除与占用检查。

use std::sync::Arc;

use async_trait::async_trait;
use mview_domain::profile::{Profile, ProfileStat};
use mview_shared::error::{AppError, AppResult};
use mview_shared::now_unix_secs;
use uuid::Uuid;

use crate::ports::{ProfileFs, ProfileRepository, RuntimeQuery};

#[async_trait]
pub trait ProfileService: Send + Sync {
    async fn create_profile(&self) -> AppResult<Profile>;
    async fn clone_profile(&self, source_profile_id: &str) -> AppResult<Profile>;
    async fn delete_profile(&self, profile_id: &str, remove_directory: bool) -> AppResult<()>;
    async fn stat(&self, profile_id: &str) -> AppResult<ProfileStat>;
    async fn get(&self, profile_id: &str) -> AppResult<Option<Profile>>;
    async fn list(&self) -> AppResult<Vec<Profile>>;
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
}
