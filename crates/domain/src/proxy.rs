//! 代理配置：凭据只存引用（credentialRef），密码不入 SQLite 明文。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProxyType {
    Http,
    Https,
    Socks5,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyConfig {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: ProxyType,
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub credential_ref: Option<String>,
    #[serde(default)]
    pub note: String,
    pub group_id: Option<String>,
}

impl ProxyConfig {
    /// 生成 Chrome `--proxy-server` 参数值（不含认证信息）。
    pub fn to_proxy_server(&self) -> String {
        let scheme = match self.kind {
            ProxyType::Http => "http",
            ProxyType::Https => "https",
            ProxyType::Socks5 => "socks5",
        };
        format!("{scheme}://{}:{}", self.host, self.port)
    }
}
