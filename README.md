# Chrome 多会话管理器

基于 Chrome 原生能力的本地多浏览器会话管理平台（Local Browser Session Manager），用于创建、维护和远程控制多套相互隔离的 Chrome 浏览器会话。

- **隔离**：每个会话对应独立的 Chrome `--user-data-dir`，Cookie、缓存、本地存储、扩展程序完全隔离。
- **控制**：基于 Chrome DevTools Protocol（CDP）实现页面、标签、存储、脚本与截图控制。
- **可靠**：统一 Runtime 状态机、Windows Job Object 进程树管理、崩溃恢复与重启对账。
- **安全**：本地优先；调试端口仅回环访问；不自动上传 Cookie 等会话数据；远程控制与快照导出需显式触发并端到端加密。

## 命令行工具

`mview-cli` 提供与桌面端相同的打开浏览器能力：每次调用都会创建一个全新的隔离会话（独立 Profile），在后台启动 Chrome 后退出。与桌面端共用同一数据目录与数据库，新建会话可在桌面端查看。

```bash
# 使用默认初始页面 https://sxs.dongao.cn/
mview-cli

# 指定初始页面
mview-cli https://example.com
mview-cli --url https://example.com

# 开发时直接运行
cargo run -p mview-cli -- https://example.com
```

`make build` 会同时在 `bundle/` 输出 `mview-cli`（Windows 为 `mview-cli.exe`）。

## 文档导航

| 文档 | 内容 |
|---|---|
| [docs/产品需求_V1.md](docs/产品需求_V1.md) | 需求规格与边界（V1） |
| [docs/架构设计.md](docs/架构设计.md) | 技术架构基线：分层、模块、数据模型、远程 Agent/中继、会话快照、安全、测试与交付 |
| [docs/实施路线图.md](docs/实施路线图.md) | 9 个研发阶段的模块/接口/数据结构与验收标准 |

## 技术栈

| 层 | 选型 |
|---|---|
| 桌面应用 | Tauri 2 + React + TypeScript |
| 本地核心服务 | Rust（模块化单体） |
| 浏览器控制 | CDP（WebSocket，Browser 级连接 + Target 路由） |
| 本地数据 | SQLite（WAL）+ 文件系统 |
| 远程控制面 | TLS 1.3 + WSS + 中继服务（零知识转发） |
| 工程化 | pnpm + Vite + Cargo + 版本化 Migration |

## 架构分层

```
Presentation（React + Tauri IPC）
      │
Application（Session / Lifecycle / Batch / Recovery / Snapshot / Remote）
      │
Domain（Session / Profile / Browser / Target / Proxy / Extension / Snapshot / Device）
      │
Infrastructure（Chrome Process / CDP / SQLite / File System / Port / Credentials / Crypto / Transport）
      │
Windows + Chrome
```

设计原则：

1. 浏览器内核不自研，复用系统已安装的 Chrome；
2. Session 是业务实体，Profile 是用户数据资产，Runtime 是运行载体，三者分离；
3. 业务模块不直接依赖 CDP、SQLite 或操作系统进程，全部经抽象接口访问；
4. 本地功能不依赖中继；远程与快照能力显式启用；
5. 模块化单体，不引入微服务、消息队列、通用插件框架；媒体能力只预留接口。

## 目录规划

```
apps/desktop/        Tauri 桌面应用与 React 前端
crates/domain/       领域模型（无 I/O）
crates/application/  应用服务与用例编排
crates/infrastructure/ 基础设施适配器
crates/contracts/    本地/远程统一契约
services/relay/      中继服务（独立部署）
migrations/          SQLite 迁移脚本
tests/               分层测试与兼容性/恢复/安全测试
docs/                中文文档
```

## 实施路线概览

1. 基础工程与系统底座
2. Profile 与 Session
3. Chrome Runtime
4. CDP 控制体系
5. 代理、扩展与模板
6. 会话快照与导出
7. 远程控制 Agent 与中继接口
8. 完整 GUI、批量操作与任务调度
9. 质量与正式交付

当前状态：**文档已就绪，工程代码待按阶段一启动**。

## 文档约定

- `docs/` 下的文档统一使用中文文件名。
- 核心架构决策持续沉淀到 `docs/decisions/`（ADR），协议契约沉淀到 `docs/protocols/`。
- 文档中的接口类型为契约草案，代码实现以 `crates/contracts` 为单一来源并保持同步。

## Windows 7 安装说明

WebView2 Runtime 110 及以上版本不再支持 Windows 7/8/8.1。Windows 安装包由 NSIS 钩子（`apps/desktop/src-tauri/windows/hooks.nsh`）接管 WebView2 安装：

- Windows 10/11：在线下载官方 WebView2 Bootstrapper 并静默安装最新版；
- Windows 7/8/8.1：内嵌并静默安装最后支持这些系统的 109.0.1518.78 独立离线安装包，不再自动下载不兼容的新版。

在 Windows 本地构建 NSIS 安装包前，需先执行 `bash scripts/fetch-webview2-win7.sh` 获取内嵌的 109 安装包（Release 工作流会自动执行）。Windows 7 需为 SP1；若安装时报 `-2147024769`（`0x8007007F`，找不到指定的过程），请先安装系统更新 KB2533623 与 KB3063858 后重新运行安装程序。

## CI 与发布

- `.github/workflows/ci.yml`：PR / main push 执行架构边界校验、前端类型检查与构建、Rust 检查/测试/Clippy。
- `.github/workflows/release.yml`：仅由标准 tag `vX.Y.Z`（如 `v1.2.3`，无前导零、无预发布后缀）触发；校验 tag 与各版本文件一致后，构建 Windows NSIS、macOS（arm64/x64）、Linux（deb/AppImage）产物并发布 GitHub Release。

发布步骤：同步修改 `Cargo.toml`、`package.json`、`apps/desktop/package.json`、`apps/desktop/src-tauri/tauri.conf.json` 中的版本号，然后执行：

```bash
git tag v0.1.0
git push origin v0.1.0
```

非 `vX.Y.Z` 的 tag（如 `v1.2`、`v1.2.3-beta`、`v01.2.3`）不会被发布流水线接受。
