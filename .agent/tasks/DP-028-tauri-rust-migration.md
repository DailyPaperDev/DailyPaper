---
id: DP-028
title: Tauri 桌面应用与 Rust 后端迁移
priority: P0
status: done
owner: dwpeng
branch: task/DP-028-tauri-rust-desktop-foundation
claimed_at: 2026-12-21
---

# DP-028: Tauri 桌面应用与 Rust 后端迁移

## 目标

将 DailyPaper 从 Python/FastAPI + 浏览器 Web 应用迁移为纯 Rust + Vue 3 的 Tauri 2 桌面应用，保留既有功能与本地 SQLite 数据，并将项目整理为标准 Tauri 根目录结构。

## 完成内容

### 后端与 Rust crates

- `src-tauri/` 为标准 Tauri 根目录；Cargo workspace 依赖集中在 `[workspace.dependencies]`，成员通过 `workspace = true` 引用；crate 级集成测试位于各 `crates/*/tests/`。
- `dailypaper-storage`：SQLx/SQLite 增量 migrations、全部本地数据（论文/关键词/来源元信息、采集事务批次、评分与档案、收藏/笔记/收藏页分页、推荐偏好、AI provider/开关/缓存、每日快照、PDF 元数据/标注、引导元数据）、私有文件安全读写、旧数据导入、显式数据目录迁移与校验型 ZIP 备份/恢复。
- `dailypaper-recommend`（新增）：完整移植本地多信号可解释推荐引擎 `RecommendationModel`（TF-IDF/标签/期刊/意图/新鲜度/探索与多样性重排、维度与理由、正负来源、统计与信号）；论文池按采集日分组/查询解析/全文匹配/全部排序（未评分档位 3.5 正确位于 4 与 3 之间）；论文池、每日推荐与偏好页面读模型（服务端过滤/分页/隐藏/评分/收藏/本地 PDF 裁剪）；每日推荐 `ensure`/`rebuild` 快照与完成态冻结。
- `dailypaper-api`：新增 `get_pool_page`、`get_recommendations_page`、`get_preferences`、`ensure_daily_recommendation`、`rebuild_daily_recommendation` 薄 IPC commands；已有 runtime/bootstrap/收藏/反馈/PDF/标注/采集/AI/引导/路径迁移命令保持；移除提示文案中对已删除 Python CLI 的引用。
- `dailypaper-runtime`/`paths`/`collector`/`ai`/`pdf`/`core`：运行时目录与 tracing/外链系统浏览器打开、路径解析与位置指针、公开来源采集与调度、基于 rig 的 AI 调用、基于 pdf4rag 的全文缓存与开放获取 PDF、PDFium WASM 本地阅读数据。
- 删除全部 Python 实现、Python 测试/配置/锁文件与启动脚本（`src/dailypaper/`, `tests/`, `pyproject.toml`, `uv.lock`, `.python-version`, `start.sh`, `start.cmd`, `scripts/`, `.venv/`）；保留 `config/collector.json` 供 collector crate 内嵌与首次启动复制。

### 前端与桌面体验

- `frontend/` 已迁移至仓库根标准 Tauri 结构：`src/`, `public/`, `src-tauri/`，根 `package.json`、`package-lock.json`、`tsconfig.json`、`vite.config.ts`、`index.html`；更新 `src-tauri/src/lib.rs` debug 默认数据目录为 `../runtime` 与 collector 内嵌配置相对路径。
- 删除全部 Web 兼容分支：`services/http.ts`、所有 `isTauri()` HTTP fallback、Vite API 代理与 `VITE_API_*` 类型、浏览器 `createWebHistory`、App 浏览器失败/加载/标题栏分支、AppTabs 浏览器主题按钮与 shell 条件、`html[data-shell="desktop"]` CSS 门控、PdfViewer 浏览器 `/api/.../pdf` 文件 URL 回退。
- 所有前端服务直接调用 `src/services/desktop.ts` typed IPC；新增桌面页面读模型/每日推荐 wrappers；`vite.config.ts` 移除代理，路由固定 hash history。
- 保留此前完成的桌面能力：无原生边框自绘标题栏、可折叠侧栏、KeepAlive 页面缓存、多 PDF 标签与状态保留、外链系统浏览器、收藏持久化/收藏页分页、light/dark、图标等。
- 采集多线程与实时进度：Europe PMC 长查询分批与分页、PubMed EFetch 分批并发（worker 上限统一提升为 16），PubMed XML 解析移入 `spawn_blocking` 阻塞线程池；双来源使用独立 HTTP 客户端/限流器并发；provider 通过 `Arc<CollectionProgress>` 上报页/批次/命中/候选进度，`CollectionProgress` 增加线程安全 listener 与并发单调更新；`CollectorManager` 触发时绑定 listener，Tauri 壳层经 `Emitter::emit("collector-progress", snapshot)` 推送并在运行结束后发送最终快照；前端 `collector` store 注册 `listen("collector-progress")` 实时更新进度、结束去抖刷新报告并检查更新，仅事件不可用时回退轮询。

### 增量清理、重构与缺陷修复（2026-12-22）

- Rust 模块整理：`dailypaper-recommend` 将 `engine.rs` 拆为 `engine/{mod,features,ranking}.rs`、`pages.rs` 拆为 `pages/{mod,pool,recommendations,preferences,daily}.rs`，对外导出保持不变；`dailypaper-storage` 抽取 `sql.rs`（UTC 时间/论文存在检查）与 `fs_util.rs`（sidecar、`VACUUM INTO` 快照）供各模块复用；`dailypaper-api` 抽取 `validation.rs` 统一论文/标注 ID 校验；collector provider 共用 `SourceProgressReporter` 上报进度；清除全部 Clippy 警告并修复残余 lint。
- 前端整理：样式从 `src/styles.css` 拆为 `src/styles/*.css`（保持导入顺序，构建 CSS 与拆分前字节一致）；`domain/errors.ts` 统一 `errorMessage`、`domain/storage.ts` 安全封装 `localStorage`；PDF 颜色/备注/几何与论文卡片资源浮层分别拆为 `usePdfMarkColor`、`usePdfNotes`、`useResourceGroupPopover` 与 `domain/pdfAnnotations` 几何函数。
- 缺陷修复：切换 PDF 标签前先 flush 备注并在在途保存时按捕获的 paperId/最新草稿串行续存，避免丢备注；搜索输入防抖立即 `cancelPending()` 使旧查询响应失效；论文池路径非法 ISO 日期归一为 `null`；HTTP 限速器锁内预留时间槽、锁外等待避免并发阻塞；采集 `trigger` 返回布尔值供引导页在启动失败时重置开始态；清理标题栏重复 `:class`/import。

### bioRxiv 来源与 PubMed XML 解析修复（2026-12-22）

- PubMed：`roxmltree` 解析启用 `allow_dtd` 以兼容真实 EFetch 响应自带的 `<!DOCTYPE PubmedArticleSet ...>`（此前默认拒绝 DTD 导致真实数据全部报 XML 解析失败）；月份缩写解析改为按字符前缀，避免非 ASCII 月份触发字节切片 panic。
- bioRxiv：新增 `BioRxivProvider`（`providers/biorxiv.rs`），调用 `https://api.biorxiv.org/details/biorxiv/{since}/{until}/{cursor}`（每页 30 条、按 `messages[0].total` 分页、最多最近 80 页、多页最多 16 worker 并发、`no posts found` 视为空），按配置关键词本地过滤标题/摘要、规范化 DOI 保留最高 `version`、按发表日期倒序取候选；期刊名固定为 `bioRxiv`（`journal_group=extended`，不依赖期刊列表/不把 category 当期刊），`source_id` 为 DOI、`source_url` 带版本、`extra` 保存 category/version/type/license/publishedDoi/jatsxml/server。
- 来源编排/配置：`KNOWN_SOURCES` 与 API `trigger_collect` 支持 `biorxiv`；`service.rs` 改用 `JoinSet` 为每个启用来源创建独立 `HttpFetcher`/限流器并发执行；默认 `config/collector.json` 升为 version 2 并启用 `sources.biorxiv`，启动/配置重载时 `ensure_user_config` 将旧 version 1 配置补齐 `sources.biorxiv`（保留用户字段）；前端统一 `sourceLabel` 显示 bioRxiv。

### 采集 16 并发与 bioRxiv 推荐修复（2026-12-22）

- 并发：collector 新增统一 `MAX_CONCURRENT_WORKERS = 16`，Europe PMC 分批、PubMed EFetch 分批、bioRxiv 分页全部使用 16 worker 上限（每来源仍独立 HTTP 客户端/限流器，上游限速配置继续生效）；Europe PMC 并发测试扩展至 16 批并断言高并发 in-flight。
- 推荐：`ensure_daily_recommendation` 在未完成快照发现当日论文池数量变化时自动重建（已完成快照仍冻结），返回 `created: false, rebuilt: true`；无评分且无意图时按期刊候选比例（D'Hondt）分配每日推荐名额、期刊内按发表日新→旧选取，避免按入库顺序把新采集的 bioRxiv 排除；推荐引擎补充 bioRxiv 主题/关键词正常评分测试；前端推荐 store 对缺失或未完成快照调用 ensure，并在检查更新后刷新未完成快照。

### 标题栏下滚动条修复（2026-12-22）

- 将 `html/body` 设为 `overflow: hidden`，应用内容改由 `#app` 独立纵向滚动（位于固定标题栏下方），竖向滚动条不再贯穿标题栏。
- 新增 `domain/dom.ts` 的 `appScroller()`，统一 App 回到顶部、PDF 背景滚动锁定/恢复、卡片锚点恢复与每日推荐切日期回顶；PDF 打开时隐藏 `#app` 滚动条并在关闭后恢复位置。

### PDF 独立窗口、还原与全屏沉浸阅读（2026-12-22）

- 后端：`dailypaper-api` 新增 `pdf_window.rs`：`open_pdf_window` 校验论文 ID/标题并构造携带 `pdf`/`pdfTitle`/页面/缩放/适合宽度/备注面板/选中标注/阅读锚点 `pdfAnchorX/Y` 的 `index.html#/pdf-window?...` 路由，经 `WebviewWindowBuilder` 创建无原生边框（`decorations(false)`）、唯一 `pdf-*` label 的独立窗口；`restore_pdf_window` 通过 `pdf-restore-to-main` 事件向主窗口传递实时 `PdfWindowView` 并恢复/聚焦主窗口。新增 `capabilities/pdf-window.json` 为 `pdf-*` 窗口授予自绘标题栏拖动/最小化/最大化还原/关闭/销毁/全屏/焦点权限，主窗口 capability 增加全屏权限；新增 `tests/pdf_window.rs` 离线测试。
- 前端：`main.ts` 按窗口 label（`pdf-*`，兼容 hash 回退）挂载 `PdfWindowPage.vue`；独立窗口复用 `DesktopTitleBar` 自绘标题栏（标签关闭/标题栏关闭仅关闭独立窗口）与单实例 `PdfViewer standalone`，`/pdf-window` 路由从 `pdfTitle` 恢复标题、轻量 bootstrap 不启动轮询；`DesktopTitleBar` 增加 `pdf-window` 模式，`PdfViewer` 支持分离窗口/还原/全屏沉浸、阅读位置 anchor 捕获与恢复、备注完整 flush；`ui` store 增加 `pendingPdfRestore`，`App.vue` 监听 `pdf-restore-to-main` 还原到主窗口。
- 工具栏精简与交互：工具栏不再重复关闭/主题按钮（关闭使用窗口标题栏/标签关闭，主题复用全局标题栏切换），`#pdf-window-toggle` 在“分离到独立窗口/还原到主窗口”之间复用；`#pdf-fullscreen-toggle`/F11 进入全屏，`html.pdf-immersive` 隐藏标题栏/侧栏并让覆盖层铺满，沉浸工具栏浮动自动隐藏，鼠标移到顶部或聚焦时唤起，Escape 优先退出全屏；还原后保持页面、缩放/适合宽度、页面内阅读位置锚点、备注侧栏、选中标注与主窗口列表滚动位置。
- 样式与文档：`src/styles/pdf.css` 增加 `pdf-window-mode`/`is-standalone`/`is-immersive`/工具栏自动隐藏样式；同步更新 `README.md`、`AGENTS.md`、`docs/README.md`、`docs/architecture/{overview,backend,frontend}.md`、`docs/features/paper-reading.md`、`docs/workflows/verification.md`。

### PDF 独立窗口极简标题栏与快捷键（2026-12-22）

- 独立窗口极简标题栏：移除独立窗口 PDF 标签与页面内 PDF 工具栏；`DesktopTitleBar` 在 `pdf-window` 模式隐藏标签/检查更新/采集进度，左侧显示省略号截断的 PDF 文件名与紧随其后的页数胶囊，右侧通过 `PdfToolbarControls.vue` 复用精简控件集群（翻页/缩放/适应宽度/标注备注/分离还原）、light/dark 与窗口控制；控件经 `Teleport defer` 放入标题栏，无全屏/下载/关闭/主题重复按钮，独立窗口全屏时标题栏自动收起并在顶部/聚焦时唤起。
- 快捷键：`PdfViewer` 新增 PageUp/← 上一页、PageDown/→ 下一页、↑/↓ 平滑滚动约 120px、+/- 缩放、0 适应宽度、F11 切全屏；`Escape` 优先退出全屏，主覆盖层普通模式隐藏覆盖层，独立窗口普通模式不关闭窗口（使用标题栏关闭按钮）；输入框/可编辑元素聚焦时不拦截快捷键。全屏仅由 F11 触发，移除全屏按钮与下载按钮；同步更新文档。

### 文档

- 同步更新 `README.md`、`AGENTS.md`、`docs/README.md`、`docs/architecture/*.md`、`docs/features/*.md`、`docs/workflows/development.md`、`docs/workflows/verification.md`，移除 Python/Web 运行说明并更新标准 Tauri 目录与 IPC 描述。

## 验证结果

- `cargo fmt --all -- --check` 通过
- `cargo check --workspace` 通过
- `cargo test --workspace` 通过（全部 crate 集成测试，包括新增 `dailypaper-recommend` 的引擎、论文池、每日推荐、偏好与每日快照测试；`dailypaper-storage` 已有测试通过）
- `npm run typecheck` 通过
- `npm run build` 通过
- `npm run tauri:build -- --debug --no-bundle` 通过（标准根目录配置与 embedding 构建成功）
- 使用临时 `DAILYPAPER_DATA_DIR` 冒烟启动 debug 桌面二进制 12 秒无启动错误（超时退出）
- `git diff --check` 通过
- 实时进度增量验证：新增 `CollectionProgress` listener/并发单调测试、Europe PMC 页级进度与长查询并发 max-in-flight 测试、PubMed 阶段进度与多批 EFetch 并发测试、`CollectorManager` 实时事件与最终 `running=false` 顺序测试；`cargo fmt --all -- --check`、`cargo check --workspace`、`cargo test --workspace`、`npm run typecheck`、`npm run build`、`git diff --check` 均通过
- 推荐引擎在合成样本上与旧 Python 实现逐字段对比（分数、维度、理由、标签偏好、统计与来源）一致；标签并列序因旧实现依赖 Python set 哈希顺序，Rust 采用确定性字典序。
- 增量清理/重构验证：`cargo clippy --workspace --all-targets -- -D warnings` 零警告、`cargo fmt --all -- --check`、`cargo check --workspace --all-targets`、`cargo test --workspace`、`npm run typecheck`、`npm run build`、`git diff --check` 均通过；样式拆分前后构建 CSS 字节一致。
- bioRxiv/PubMed 修复验证：新增 PubMed DOCTYPE DTD/非 ASCII 月份测试、bioRxiv provider（关键词过滤/版本去重/分页并发/空响应/非法响应）与配置迁移、service 入库集成测试；`cargo fmt --all -- --check`、`cargo check --workspace --all-targets`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`npm run typecheck`、`npm run build`、`git diff --check` 均通过。
- 16 并发与推荐修复验证：新增/扩展 Europe PMC 16 批高并发、bioRxiv engine 评分、每日推荐过期快照自动刷新与无信号期刊比例公平选取（含 bioRxiv）测试；`cargo fmt --all -- --check`、`cargo check --workspace --all-targets`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`npm run typecheck`、`npm run build`、`git diff --check` 均通过。
- 滚动条修复验证：`npm run typecheck`、`npm run build`、`git diff --check` 通过，并重新构建启动桌面应用核对滚动条位于标题栏下方。
- PDF 独立窗口/还原/全屏验证：新增 `dailypaper-api` 窗口路由/标题测试全部通过；`cargo fmt --all -- --check`、`cargo check --workspace --all-targets`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`（无代理环境；带 `ALL_PROXY` 时既有 AI mock-localhost 测试受环境代理影响）、`npm run typecheck`、`npm run build`、`git diff --check` 通过；以 `runtime/` 数据路径真实启动桌面应用核对分离窗口自绘标题栏、位置/缩放/备注面板保持、还原回主窗口与全屏沉浸工具栏自动隐藏/Escape 退出。
- 极简独立窗口与快捷键验证：`npm run typecheck`、`npm run build`、`git diff --check` 通过；真实桌面核对独立窗口文件名省略号与页数胶囊、标题栏精简控件集群、无独立页面工具栏、快捷键翻页/缩放/滚动、F11 全屏标题栏自动隐藏与顶部唤起、Escape 退出全屏且不关闭窗口、还原主窗口状态保持。
