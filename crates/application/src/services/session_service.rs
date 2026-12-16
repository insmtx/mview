//! Session 用例：创建、修改、克隆、删除、查询。
//!
//! 规则：删除会话 ≠ 删除 Profile；运行中会话不可删除；克隆为 Stopped 源会话
//! 创建独立 Profile 与新 Session；元数据写入与目录操作采用补偿事务。

use async_trait::async_trait;
use mview_domain::session::Session;
use mview_shared::error::AppResult;

#[derive(Debug, Clone)]
pub struct CreateSessionCommand {
    pub name: String,
    pub note: String,
    pub group_id: Option<String>,
    pub tags: Vec<String>,
    pub template_id: Option<String>,
    pub proxy_id: Option<String>,
    pub extension_ids: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct UpdateSessionCommand {
    pub name: Option<String>,
    pub note: Option<String>,
    pub group_id: Option<Option<String>>,
    pub tags: Option<Vec<String>>,
    pub proxy_id: Option<Option<String>>,
}

#[derive(Debug, Clone, Default)]
pub struct SessionQuery {
    pub keyword: Option<String>,
    pub group_id: Option<String>,
    pub tag: Option<String>,
    pub state: Option<String>,
}

#[async_trait]
pub trait SessionService: Send + Sync {
    async fn create(&self, command: CreateSessionCommand) -> AppResult<Session>;
    async fn update(&self, id: &str, command: UpdateSessionCommand) -> AppResult<Session>;
    async fn clone_session(&self, id: &str, new_name: Option<String>) -> AppResult<Session>;
    async fn delete(&self, id: &str, delete_profile: bool) -> AppResult<()>;
    async fn get(&self, id: &str) -> AppResult<Option<Session>>;
    async fn list(&self, query: SessionQuery) -> AppResult<Vec<Session>>;
}
