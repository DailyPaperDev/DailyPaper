# 后端分层：Workspace 与 IPC 边界

Rust 后端全部位于 `src-tauri/`，由 Tauri 应用壳、共享领域 crates、`dailypaper-api` 薄 IPC 层与各 crate 集成测试组成。本文件记录 workspace 依赖方向、Tauri 壳层职责、IPC 模块边界与跨层约定；各领域的实现细节见同级分层文档。

## Workspace 结构

- 所有成员与第三方依赖版本/特性集中声明在 `src-tauri/Cargo.toml` 的 `[workspace.dependencies]`，成员 `Cargo.toml` 只通过 `workspace = true` 引用；直接依赖使用稳定版本，不使用 rc/pre-release。
- 依赖方向为：`dailypaper-core`/`dailypaper-runtime`/`dailypaper-paths`/`dailypaper-net` → 领域 crate（`storage`、`pdf`、`ai`、`collector`、`browser`、`recommend`、`agent`、`ga`）→ `dailypaper-api` → Tauri 应用壳。领域 crate 不反向依赖 Tauri 或 `dailypaper-api`。
- `dailypaper-api` 是前端 IPC 的唯一适配层，只做输入校验、调用稳定 crate API、序列化响应与安全错误字符串映射，不承载领域算法或直接编写 SQL。
- `src-tauri/crates/*/tests/` 保存 crate 级集成测试，按模块拆分文件；共享 mock HTTP、临时数据库等辅助放在 `tests/support/mod.rs`，不在 `src/` 中另放 `tests.rs`。

## Tauri 壳与能力配置

- `src/main.rs` 在 WSL/WSLg 且未显式设置 `GDK_BACKEND` 时默认使用 `x11` 以便窗口精确居中；`src/lib.rs` 注册 `tauri-plugin-updater`、`tauri-plugin-process`、`tauri-plugin-dialog` 与 `tauri-plugin-autostart`，启用托盘特性并实现 `TrayController` 与 `set_minimize_to_tray`。
- 应用启动时在 `tauri::async_runtime::spawn` 中完成后端初始化，再回到主线程创建窗口：加载 runtime/config/paths/storage、动态代理检测与后台 watcher、`CollectorManager`、`PdfService`、`PdfSourceServer`、`FavoritePdfJobs`、`FullTextService`、`AgentService` 与调度轮询；`setup` 同时注册 `GaRuntimeState`（默认启用 `G-HF70VPS5VB`，可用环境变量覆盖或关闭）与 `BrowserRuntimeState::from_env()`（默认强制发布商策略，可显式配置 robots 模式与精确授权主机白名单，非法配置回退强制模式）；初始化阶段将 `BrowserPageBridge` 注册到 `CollectorManager`，使 Frontiers/MDPI 手动与定时采集复用同一 WebView 运行时；随后根据 `should_open_onboarding` 创建 `onboarding` 或 `main` 窗口。
- 主窗口、引导窗口与 `pdf_window.rs` 创建的独立 PDF 窗口统一使用 `.devtools(cfg!(debug_assertions))`：release 构建关闭 WebView 检查器，开发构建保留右键与调试工具。
- `tauri.conf.json` 声明显式 `label` 的无原生边框主窗口与独立 `onboarding` 窗口（816×540 固定居中、无阴影、不可最大化），并配置 `bundle.createUpdaterArtifacts`、macOS ad-hoc 签名与 GitHub Release updater 端点。
- `capabilities/default.json` 覆盖 `main`/`onboarding`，授予 updater/process/autostart 与窗口、对话框权限（含 `dialog:allow-open`/`allow-confirm`/`allow-message`/`allow-save`、`core:window:allow-hide` 等）；`capabilities/pdf-window.json` 以 `pdf-*` glob 覆盖独立 PDF 窗口，授予其自绘标题栏拖动/窗口控制、全屏与 `dialog:allow-save` 权限。
- `publisher-collector` 与 `analytics-transport` 隐藏 WebView 均不写入 `capabilities/`，远程页面没有 Tauri IPC 权限；`publisher-collector` 另通过导航白名单、禁止新窗口/下载/权限请求隔离发布商页面。
- 发布 CI 在 `.github/workflows/release.yml` 校验标签版本、构建三平台安装包、生成 updater 签名与 `latest.json`，全部成功后发布 GitHub Release。

## `dailypaper-api` 模块边界

| 模块 | 职责 |
| --- | --- |
| `runtime.rs` | runtime info、`bootstrap`、独立 PDF 窗口创建/还原，以及 `save_agent_artifact` 产物原生保存（校验路径/内容后写入用户选定绝对路径） |
| `config.rs` | 配置中心 `get_app_config`/`save_app_config`，持久化 `config/app.json` 并同步采集偏好 |
| `storage.rs` / `pages.rs` / `recommendation.rs` | 存储摘要、论文池/每日推荐/偏好分页读模型、每日推荐 ensure/rebuild |
| `favorites.rs` / `favorite_pdf.rs` / `feedback.rs` | 收藏、收藏页分页与导出、评分档案；收藏 PDF 后台任务去重/取消/自动重试状态机与 `favorite-pdf-progress` 事件；启动恢复与手动重试 |
| `pdf.rs` / `pdf_source.rs` / `pdf_window.rs` | PDF 设置/下载/重试/本地字节/后端元信息/标注 CRUD；本地回环 PDF 字节端点与短时令牌 URL 解析；独立 PDF 窗口的创建、路由参数与 `pdf-restore-to-main` 还原事件 |
| `library.rs` | Library 页面/分组/标签/多附件、导入 PDF 与重复决策、DOI 添加、发送到 Library、PDF 来源列表与手动下载、CrossRef 元信息刷新、回收站与彻底删除 |
| `collector.rs` | 采集状态、日程、期刊与 arXiv/bioRxiv 分区选择、手动触发（支持可选 `range`）与实时进度结果 |
| `browser.rs` | 隐藏 WebView 多出版社采集：`get_browser_publishers`/`browser_extract_page`、发布商域名白名单、串行加载与提取、可选 `maxPages` 顺序翻页、域名限速/退避、缓存、挑战检测与 `BrowserRuntimeState` |
| `ai.rs` | AI 功能开关（翻译、解读、推荐偏好与 `agentFollowUps`）、provider 设置/连接测试、摘要/标题翻译、全文解读与推荐偏好辅助 |
| `setup.rs` / `paths.rs` | 首次引导完成/空库目录切换、当前数据目录读取与显式数据目录迁移状态 |
| `agent.rs` | 11 个阅读 Agent 命令：启动/取消运行、快照提交、会话列表/读取/重命名/删除/搜索、待确认标注保留/丢弃与回复后延伸问题生成 |
| `ga.rs` | GA4 `gtag.js` 隐藏 WebView 适配与 `ga_track_events` 命令：进程级事件限流、回环服务、客户端 ID、导航/下载限制与超时清理；Measurement ID 被设为空/`off`/`disabled` 时返回 `disabled` |
| `validation.rs` | `paper_id`/`annotation_id` 等共享输入 ID 清理与校验 |

## IPC 约定与事件

- 所有 Tauri commands 均为 async；错误统一转换为安全的用户可读字符串，不包含密钥、笔记、全文、PDF 内容或本地绝对路径。
- 请求与响应中的 ID 先经 `validation.rs` 清理/校验；列表与搜索命令按可选 `paperId` 过滤时拒绝空 ID；提示词/命令不返回绝对路径或私有文件内容。
- 前端仅通过 `src/services/desktop.ts` 及功能 service 访问 IPC，不把 `@tauri-apps/api` 散布到页面/组件。
- 后端事件只定义一套并保持稳定：采集进度 `collector-progress`、收藏 PDF 进度 `favorite-pdf-progress`、独立 PDF 窗口还原 `pdf-restore-to-main`；Agent 流式事件经 Tauri Channel 传输。

## 跨层约定

- 网络 I/O 使用 async `reqwest`，所有普通客户端经 `dailypaper-net::SharedClient` / `ProxySettings::apply` 跟随动态代理（Tauri updater 插件自身读取系统代理）；CPU 密集任务（PDF 解析、XML 解析、并行计算等）与异步 I/O 分工明确，不阻塞 UI 主线程。
- SQLite 以 `dailypaper-storage` 为唯一来源；不删除或重建既有数据库，schema 只做增量 migrations；迁移失败保持原库/原目标。
- 私有文件路径由数据目录解析并校验；不写绝对路径到数据库/响应；不向日志、URL 或错误输出 API Key、笔记、全文等私有内容。
- 添加或修改后端行为时同步更新对应 crate 的离线测试：临时数据库、合成论文与 mock HTTP，不读取真实 `runtime/` 或网络。

## 测试入口

- `cargo test --workspace` 覆盖全部 crates；`dailypaper-api` 集成测试共享临时 SQLite 连接池，需单线程运行（`--test-threads=1`）。
- `src-tauri/crates/*/tests/` 按模块提供离线集成测试；`src-tauri/src/lib.rs` 的窗口/托盘行为与 capability 变更同时核对前端桌面契约测试。
