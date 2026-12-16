//! Relay 服务（独立部署，协议与 mview-contracts 对齐）。
//!
//! 职责边界：
//! - 设备注册、在线状态、鉴权与短期令牌签发；
//! - WebSocket 长连接路由远端控制器与桌面 Agent 的统一信封；
//! - 快照密文零知识暂存与一次性取件（不持有解密密钥）；
//! - 对外 REST/OpenAPI 控制器接口（文档见 docs/protocols/）；
//! - 不开放任何入站连接直达本机 CDP，不转发媒体数据面。

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "mview_relay=info".into()),
        )
        .init();

    tracing::info!(
        protocol_version = mview_shared::PROTOCOL_VERSION.get(),
        app_version = mview_shared::APP_VERSION,
        "mview-relay initialized (skeleton; control plane implementation pending)"
    );
}
