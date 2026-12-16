//! 应用层命令对象与查询条件（不依赖传输格式）。

#[derive(Debug, Clone)]
pub struct CreateSessionCommand {
    pub name: String,
    pub note: String,
    pub group_id: Option<String>,
    pub tags: Vec<String>,
    pub template_id: Option<String>,
    pub proxy_id: Option<String>,
    pub extension_ids: Vec<String>,
    pub ua_override: Option<String>,
}

impl Default for CreateSessionCommand {
    fn default() -> Self {
        Self {
            name: String::new(),
            note: String::new(),
            group_id: None,
            tags: Vec::new(),
            template_id: None,
            proxy_id: None,
            extension_ids: Vec::new(),
            ua_override: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct UpdateSessionCommand {
    pub name: Option<String>,
    pub note: Option<String>,
    pub group_id: Option<Option<String>>,
    pub tags: Option<Vec<String>>,
    pub proxy_id: Option<Option<String>>,
    pub extension_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default)]
pub struct SessionQuery {
    pub keyword: Option<String>,
    pub group_id: Option<String>,
    pub tag: Option<String>,
    pub state: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct CloneSessionCommand {
    pub new_name: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct DeleteSessionOptions {
    /// 是否同时清理 Profile 数据目录与 Profile 记录。
    pub remove_profile_directory: bool,
    /// 删除前二次确认；缺失时领域层拒绝删除。
    pub confirmed: bool,
}

#[derive(Debug, Clone)]
pub struct SaveTemplateCommand {
    pub id: Option<String>,
    pub name: String,
    pub description: Option<String>,
    pub proxy_id: Option<String>,
    pub extension_ids: Vec<String>,
    pub launch_config: mview_domain::template::LaunchConfig,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct CreateGroupCommand {
    pub name: String,
    pub sort_order: i32,
}
