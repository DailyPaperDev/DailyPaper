---
id: DP-028
title: Tauri 桌面应用与 Rust 后端迁移
priority: P0
status: in_progress
owner: dwpeng
branch: task/DP-028-tauri-rust-desktop-foundation
claimed_at: 2026-12-21
---

# DP-028: Tauri 桌面应用与 Rust 后端迁移

## 目标

将 DailyPaper 从 Python/FastAPI + 浏览器 Web 应用逐步迁移为 Tauri 桌面应用。保留 Vue 3/TypeScript/Pinia 作为 UI，使用 Rust 实现应用后端及本机能力，并保留现有功能和本地数据。Web 页面和本地 HTTP 服务不再是正式运行方式。

## 当前基线

- Vue 前端通过 HTTP `/api/*` 调用 Python FastAPI；页面依赖浏览器路由、URL 查询状态和 Vite 代理。
- Python 后端使用 SQLAlchemy/SQLite，包含推荐、采集、AI、PDF、备份、恢复、数据迁移等功能。
- PDF 全文 Markdown 解析依赖 Python `guttersnipe`。
- 既有功能和行为验收以 `docs/features/` 与 `docs/architecture/` 为基准；当前 SQLite 数据及 `runtime/` 私有文件需兼容迁移。

## 技术约束

- Tauri 2 + Vue 3，使用 Tauri IPC commands/events；Tauri crate 只做参数校验/序列化和调用应用层 API，不承载领域业务逻辑。
- Rust 使用 Cargo workspace 按功能拆 crates；每个 crate 先提供稳定、可单独测试的 Rust API，再由 application/facade 组合，并由 Tauri IPC 转发给前端。
- 采集/网络功能 crate 使用异步 `reqwest`；AI 功能 crate 使用 `rig`；runtime/application crate 使用 `tracing`。
- PDF 功能 crate 使用 `pdf4rag` 做 PDF 到 Markdown；用真实论文 PDF 验证解析结果、缓存兼容和跨平台打包。
- CPU 密集型功能 crate 使用 Rayon；网络请求使用 async，不在线程池中阻塞；避免与 PDF 解析器内部 worker 形成过量嵌套并行。
- SQLite 延续现有 schema 和用户数据，不以删除/重建数据库解决迁移问题。
- API Key、笔记、评分和论文全文等本地私有数据不写入日志、URL、测试夹具或仓库。

## 实施阶段

1. **桌面基础层（当前阶段）**：建立 Cargo workspace、公共错误类型、runtime 功能 crate 与稳定 runtime API；接入现有 Vue 构建；Tauri shell 通过薄 IPC command 调用 runtime API；确立 tracing、配置与数据目录约定并完成桌面窗口/导航适配。
2. **数据与核心领域**：`dailypaper-storage` 负责管理所有本地数据：SQLx/SQLite 增量 schema（含 0002 `paper_sources` 来源元信息表与读写 API）、完整性检查、健康摘要、轻量 bootstrap API 与显式旧数据目录导入（数据库快照、PDF/本地配置复制、暂存校验与失败回滚）已完成；paths crate 已接入 runtime，使用 OS app-data 持久化当前数据目录并恢复路径；`dailypaper-api` 已承载全部前端 IPC（runtime info、bootstrap、旧数据 inspect/import 及 `legacy-import-progress` 事件），src-tauri 壳只装配状态；`dailypaper-collector` 已实现配置解析、模型/规范化/去重、来源元信息映射、基于 `reqwest`/`roxmltree` 的 Europe PMC/PubMed 异步 provider（重试、限速、POST/GET 回退、长查询分批并发与离线 mock 测试），以及窗口解析/双来源并发编排/去重/dry-run/来源隔离与经 storage 采集批次事务入库的 `service`、storage 私有文件持久化的配置/状态/暂存/期刊选择、进度快照、Asia/Shanghai 调度计算与 `CollectorManager` 手动/定时触发（含离线 mock 测试）；storage 增加 data_dir 私有文件安全读写 API；采集状态/调度/触发/期刊/历史 IPC 已接入 `dailypaper-api`，Tauri 启动装配 `CollectorManager` 与调度轮询，前端 `services/collector.ts` 在 Tauri 下切换到 typed IPC；storage 新增 AI provider CRUD/legacy 迁移与同步/掩码、AI 功能开关与译文/解读缓存，API 暴露 AI features/settings/providers/test/translate IPC，前端 AI 设置/provider/摘要翻译服务在 Tauri 下切换 IPC；`dailypaper-ai` 已基于 `rig` 实现 OpenAI-compatible/Anthropic/Gemini 调用及摘要翻译、全文方法/贡献解读、推荐偏好扩展任务（含 Key 脱敏、安全错误分类与 mock 测试）；`dailypaper-pdf` 已实现安全 URL/路径校验、流式 `reqwest` 下载（重定向/内容类型/超时/原子落盘、无固定大小上限）与 `pdf4rag` 单进程全文 Markdown 解析（真实 PDF 单测；内嵌 PDFium 打包体积与多 worker 宿主接入待验证）。storage 已增加 PDF 自动下载开关/开放获取链接缓存/本地 PDF 记录与标注 page-space quads CRUD（含旧单页/跨页格式兼容），`dailypaper-pdf` 已实现 OpenAlex/Unpaywall 开放获取查找与 `PdfService` 幂等下载/收藏夹缓存/自动下载/校验本地 PDF 读取，API 暴露 PDF 设置/下载/收藏夹查找/本地 PDF raw bytes/标注 IPC，前端 `pdf.ts`/`favorites.ts`/`PdfViewer.vue` 已在 Tauri 下切换 IPC 并以 Blob URL 复用字节；`FullTextService` 已实现本地/开放获取 PDF 的 `pdf4rag` 全文解析、校验/原子 `fulltext-cache` 与 Europe PMC JATS XML 回退，`interpret_paper` IPC 已接入前端 `insights.ts`；storage 已增加推荐偏好关键词/描述校验与 AI 派生字段/错误读写，`save_recommendation_profile`/`get_recommendation_profile` IPC 已接入前端 `recommendation.ts` 保存与 Rust 推荐偏好 AI 任务；paths crate 已提供 `PathConfig`/`PathsDescription` 读写与可更新 `RuntimePaths`，storage 已完成首次引导元数据/用户数据检测与 `VACUUM INTO` + PDF/配置校验的显式数据目录迁移，`dailypaper-api` 已暴露 `get_setup_status`/`change_setup_data_dir`/`complete_onboarding` 与 `get_local_paths`/`migrate_data_dir`/`get_path_migration_status` IPC（迁移中拒绝采集），前端 `setup.ts`/`paths.ts` 在 Tauri 下切换 IPC，`src-tauri` 装配状态并支持 storage/PDF/运行时路径/位置记录/采集配置热切换（含离线 crates 测试）；storage 已实现评分保存/批量/重置、评分档案列表/恢复（启用前自动归档）/删除与收藏/笔记 API，并接入 `dailypaper-api` 评分/归档/收藏 IPC 与前端 `feedback.ts`/`favorites.ts` Tauri 切换（含离线 crates 测试）；storage 已实现校验型 ZIP 备份/恢复 API（CLI/Tauri 入口待接入）；storage 已补论文/洞察字段读取、规范化关键词聚合计数与收藏夹 Markdown 导出，`get_keywords`/`export_favorites_markdown` IPC 与前端 `favorites.ts` 导出的 Tauri 切换已接入（含离线测试）；后续继续迁移推荐模型、论文池/推荐快照与偏好/收藏夹页面数据与设置，保持 API 既有数据语义和分页行为。
3. **采集与 AI**：先在 collector/network crate 实现稳定 provider/collector APIs，再接入 Tauri commands/events；以 reqwest 迁移 Europe PMC/PubMed、重试、调度。先在 AI crate 基于 rig 实现 provider service APIs 并测试，再经应用层和 IPC 暴露摘要翻译、方法/贡献解读和推荐偏好 AI；保留 provider 配置/endpoint 能力、安全错误分类及功能开关。
4. **PDF 与数据管理**：在 PDF crate 实现 PDF 查找/下载编排与 `pdf4rag` 全文解析 API，在 storage/API crate 实现 PDF 元数据与标注并接入 IPC（已完成 OpenAlex/Unpaywall 查找、`PdfService` 本地 PDF 服务、标注 CRUD、`FullTextService` 全文缓存/回退与 `interpret_paper` 解读 IPC/前端 Tauri 切换；真实论文 `pdf4rag` 解析兼容性继续验收；storage 已完成校验型 ZIP 备份/检查/恢复 API（`VACUUM INTO` 快照、PDF/清单 SHA-256、完整性/必需表校验、覆盖回滚备份、dry-run 与失败恢复），CLI/Tauri 入口后续接入）。备份/恢复和路径迁移遵循同样的独立 API → facade → IPC 顺序，保留失败回滚、进度事件和既有 SQLite/PDF 数据。
5. **桌面体验与退役旧栈**：已完成无原生边框窗口与自绘标题栏（拖动/双击最大化、light/dark 切换、检查更新、采集进度、最小化/最大化还原/关闭窗口）、可折叠桌面侧栏（图标导航、选中仅文字高亮、状态持久化）与更宽画布，以及由 `public/favicon.svg` 生成的 PNG/ICO/ICNS 应用图标；全部 Tauri IPC 命令已异步化（修复集合同步触发在非 Tokio 上下文 panic），桌面后端初始化移至异步任务完成后再延迟建窗，避免阻塞 UI 主线程；适配原生文件/目录选择、系统数据目录、路由/可恢复状态、键盘与窗口行为；已完成桌面标题栏 Chrome 风格 PDF 多标签页（打开/切换/关闭，多标签自动缩短宽度，选中仅文字高亮、无背景色块，标题栏仅保留应用图标，左侧栏导航隐藏覆盖层但保留标签与已挂载查看器实例及页码/缩放状态、PDF 覆盖层桌面保留侧栏）、Tauri 下全局拦截 HTTP(S) 外链经 `open_external_url` IPC 打开系统浏览器（`ExternalUrl` 校验无凭据 URL、`open` crate detached 启动），以及收藏页从 `list_local_pdfs` IPC 用 Rust SQLite/文件校验状态覆盖合并本地 PDF 状态，修复下载成功后切换页签按钮重现；路由页面通过 `<router-view>` + `<keep-alive>` 全量缓存并在页面路由 watcher 中校验当前 `route.name`，切换侧栏页面保留状态且不抖动；收藏页分页已迁移到 `get_favorites_page` Rust IPC（`Storage::favorites_page` 收藏/评分分页、隐藏过滤与标签 + `PdfService::local_pdfs_state` 当前页本地 PDF 合并，响应省略 recommendation 保留共享推荐状态，收藏切换后刷新已加载收藏页；`list_favorites` IPC 叠加到论文池/推荐页兼容响应避免旧库收藏星标回退），修复点击收藏后因兼容 HTTP 读取旧库而收藏页不出现的问题；验证目标 OS 打包后，逐步移除 FastAPI/uvicorn、Web CORS/代理和不再需要的 Python 业务依赖。

每阶段拆为可独立审查和验证的 PR；未完成的阶段应继续建立后续任务，不以本任务的 Tauri shell 成功启动作为全量迁移完成。

## 本阶段范围

- Tauri 2 桌面壳与 Rust 项目基础。
- Vue 保持现有组件/store/service 分层，新增 IPC adapter，避免页面直接耦合 Tauri command。
- 通过 IPC 暴露桌面运行时信息；所有业务 API 在对应 Rust command 完成迁移前继续由现有 Python 服务提供。
- runtime、storage 与 paths 独立 crates 提供稳定可测 API；runtime info 与 storage bootstrap 经薄 Tauri IPC 暴露，paths API 在启动时读取/持久化 app-data 数据目录位置；数据库 schema 只做完整性检查与增量补表，不复制/删除用户数据；记录后续 feature crates 对 reqwest、rig、pdf4rag 与 Rayon 的归属。
- 不在本阶段重写所有 Python 业务模块，也不删除旧 Web/Python 启动方式；它们是功能逐步迁移期间的临时兼容路径，全部迁移后再移除。

## 验收标准

- Tauri 开发环境可运行 Vue UI 和 Rust runtime-info command；现有页面业务暂时仍要求 Python API，直到对应 Rust command 完成迁移。
- IPC adapter 有类型化输入/输出和明确错误呈现；组件/store 不直接散布 command invoke。
- Rust 测试统一放在各 crate 的 `tests/` 目录并按模块拆分文件，mock HTTP 等共享支持位于 `tests/support/mod.rs`；离线集成测试覆盖 runtime/storage/paths/collector/ai/pdf API。
- runtime 与 storage crate API 有独立单元测试；Tauri IPC command 只映射 runtime API，不包含 crate 外的运行时业务副作用。storage bootstrap 在数据路径兼容后再暴露 IPC；后续各 feature crate 在自身 API/测试稳定后再暴露对应 IPC。
- 各 feature crate 按职责添加 reqwest、rig、pdf4rag 与 Rayon；CPU 并行与异步网络 I/O 分工清晰。
- 窗口使用桌面尺寸/布局基线；关键页面无明显横向溢出，键盘焦点可见，系统对话框能力有清晰接入点。
- Linux/macOS/Windows 的构建依赖和无法验证的平台明确记录；本机至少完成 Rust 测试、前端 typecheck/build 与 Tauri 启动验证。
- 同步更新 README、架构/验证文档和 AGENTS 文件索引；不提交运行时数据、API Key、PDF 或缓存。

## 风险与检查

- `pdf4rag` 近期发布，须先以真实 PDF 验证多栏顺序、表格/图片、缓存、PDFium 依赖和包体积。
- `rig` 对现有 AI provider、用户自定义 endpoint 与请求格式的覆盖需逐一核对；缺少能力时提供兼容 adapter，不能静默丢 provider。
- Tauri IPC 和文件系统能力需遵循最小权限；文件访问只允许应用数据目录或用户显式选择的路径。
- Rust schema 初始化与迁移必须兼容用户现有数据库，并在修改数据前备份/验证。
