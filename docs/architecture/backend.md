# 后端架构（Rust workspace）

后端全部为 Rust，位于 `src-tauri/`，由 Tauri 应用壳、`dailypaper-api` 薄 IPC 层与若干领域 crate 组成。所有成员与第三方依赖版本/特性集中声明在 `src-tauri/Cargo.toml` 的 `[workspace.dependencies]`，成员 `Cargo.toml` 只通过 `workspace = true` 引用；直接依赖使用最新稳定版本，不使用 rc/pre-release。Rust 集成测试统一放在各 crate 的 `tests/` 目录，按模块拆分，共享支持放在 `tests/support/mod.rs`。

## 分层文档

| 文档 | 范围 |
| --- | --- |
| [workspace-ipc.md](backend/workspace-ipc.md) | Workspace 结构、Tauri 壳、`dailypaper-api` 模块/命令边界、事件与通用约定 |
| [runtime-config.md](backend/runtime-config.md) | `dailypaper-core` 配置中心、`runtime`/`paths`、窗口/托盘/引导与系统集成 |
| [storage.md](backend/storage.md) | `dailypaper-storage` 模块职责、SQLite/读模型不变量、迁移与私有文件钩子 |
| [recommendations.md](backend/recommendations.md) | 推荐引擎、论文池查询、偏好与每日推荐读模型 |
| [net.md](backend/net.md) | 动态代理检测、`SharedClient` 缓存/刷新与网络约束 |
| [collector.md](backend/collector.md) | 采集配置/来源、时间范围、去重、并发编排、实时进度与调度 |
| [browser.md](backend/browser.md) | Tauri 隐藏 WebView 多出版社采集、发布商策略、域名限速、缓存、挑战检测与页面提取 |
| [ai.md](backend/ai.md) | AI provider、Rig 模型构建、动态代理传输与单轮任务 |
| [pdf.md](backend/pdf.md) | PDF 来源发现/落地页解析/下载、元信息/全文解析与逐页预解析索引 |
| [agent.md](backend/agent.md) | PDF 阅读 Agent 运行/工具、JSONL 对话、待确认标注、回复语言与 HTML/SVG 提示词 |
| [ga.md](backend/ga.md) | Google Analytics 4 Loopback WebView 隔离传输、速率保护、`client_id` 持久化与安全约束 |

跨层测试分层与断言要求见 [测试规范](../workflows/testing.md)。数据模型与迁移细节见 [数据架构](data.md)；跨功能行为、IPC 命令与验证点见 [文档索引](../README.md)。

## Crates 与分层

- **基础层**：`dailypaper-core`（共享错误/配置中心）、`dailypaper-runtime`（启动、tracing、外链）、`dailypaper-paths`（目录解析/私有权限）、`dailypaper-net`（动态代理与共享 HTTP 客户端）。
- **数据层**：`dailypaper-storage`（SQLx/SQLite、私有文件、migrations、读模型与迁移）。
- **领域层**：`dailypaper-collector`（公开来源采集/调度）、`dailypaper-browser`（发布商策略、限速/退避、缓存、挑战检测与页面提取）、`dailypaper-ai`（provider 与单轮任务）、`dailypaper-pdf`（PDF 获取/解析/索引）、`dailypaper-recommend`（推荐/论文池）、`dailypaper-agent`（阅读 Agent 与工具循环）、`dailypaper-ga`（GA4 回环 WebView 隔离传输、事件令牌桶与 `client_id` 持久化）。
- **适配层**：`dailypaper-api`（async Tauri commands、输入校验、安全错误与事件）→ `src-tauri/src/`（Tauri 壳与窗口/托盘生命周期）。

## 跨层约定

- 网络 I/O 使用 async `reqwest`，普通客户端统一经 `dailypaper-net::SharedClient` 跟随动态代理；CPU 密集型解析在阻塞线程池执行，不阻塞 UI 主线程。
- 需要浏览器渲染的出版社页面统一走 `dailypaper-api/src/browser.rs` 的隐藏 WebView 适配层，只使用默认浏览器能力与真实页面加载，不伪造指纹或绕过访问控制；Frontiers/MDPI 已通过 `BrowserPageBridge` 接入 `dailypaper-collector` 的 `BrowserProvider`，默认强制执行发布商静态策略，仅显式 `DAILYPAPER_BROWSER_ROBOTS=off` 且目标精确主机在 `DAILYPAPER_BROWSER_AUTHORIZED_HOSTS` 白名单内时允许受控覆盖，策略与缓存逻辑放在 `dailypaper-browser`。
- SQLite 以 `dailypaper-storage` 为唯一来源，schema 只做向后兼容的增量 migrations；迁移失败保持原库/原目标。
- 私有文件路径先经数据目录解析与校验；不把绝对路径写入数据库/响应，不向日志、URL 或错误输出 API Key、笔记、全文等私有内容。
- `dailypaper-api` 只做薄适配，不承载领域算法或 SQL；错误统一转为安全可读字符串，前端只经 services 调用 IPC。
- 添加/修改后端行为时同步更新对应 crate 的离线测试（临时数据库、合成数据、mock HTTP），不读取真实 `runtime/` 或访问外网。
