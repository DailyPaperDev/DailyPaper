# DailyPaper 待开发任务

本目录记录已经明确方向、但**尚未实现**的改进任务。`status: pending` 的任务只代表待开发，不代表已经授权直接修改代码；开始实现前先确认范围和优先级。

## 约定

- 一个任务一个 Markdown 文件，文件名使用 ASCII。
- 每个任务包含 front matter、目标、当前基线、范围、验收标准、待确认项。
- 状态值：`pending`（待开发）、`in_progress`（开发中）、`blocked`（被阻塞）、`done`（已完成）。
- 认领任务时把 `status` 改为 `in_progress`，并补充 `owner`、`branch`、`claimed_at`；认领提交推送成功后立即创建指向 `main` 的 Draft PR 表示开发中，才算成功。开发过程中使用小步提交并频繁同步 `origin/main`；具体流程与防冲突规则见 [docs/workflows/development.md](../../docs/workflows/development.md)。
- 任务描述中的路径是当前仓库的相对路径；实现后按 [docs/README.md](../../docs/README.md) 的更新矩阵同步更新 `README.md`、受影响的分层文档，并在增删/重命名文件时更新 [docs/frontend-index.md](../../docs/frontend-index.md) 或 [docs/backend-index.md](../../docs/backend-index.md)。所有变更只能通过指向 `main` 的 PR 合并，禁止直接推送 `main`。
- 不把 API Key、读者数据库、下载的 PDF、日志或临时文件写入本目录。

## 任务索引

| ID | 任务 | 优先级 | 状态 |
| --- | --- | --- | --- |
| [DP-001](DP-001-python-auto-collect.md) | Python 自动采集论文 | P1 | done |
| [DP-002](DP-002-ai-providers-endpoint.md) | 前端支持更多 AI provider，并可修改 API endpoint | P1 | done |
| [DP-003](DP-003-pdf-download-viewer.md) | 自动下载开放获取 PDF，并在前端打开 PDF | P1 | done |
| [DP-004](DP-004-unified-paper-card.md) | 统一文章卡片布局与中英文、展开交互 | P1 | done |
| [DP-005](DP-005-configurable-paths-migration.md) | 支持配置数据库/论文下载位置与迁移 | P1 | done |
| [DP-006](DP-006-zero-data-bootstrap.md) | 支持空数据首次启动并采集首批论文 | P0 | done |
| [DP-007](DP-007-first-run-onboarding.md) | 增加首次使用引导与空状态闭环 | P1 | done |
| [DP-008](DP-008-private-data-backup-restore.md) | 提供本地私有数据备份与恢复 | P1 | done |
| [DP-009](DP-009-onboarding-compact-settings-parallel-collect.md) | 首次启动引导、精简设置与并行采集进度 | P1 | done |
| [DP-010](DP-010-collection-schedule-and-data-path-migration.md) | 采集时间配置与设置页数据目录迁移 | P1 | done |
| [DP-011](DP-011-recommendation-redesign.md) | 推荐系统重构、多维解释、评分归档与自定义偏好 | P1 | done |
| [DP-012](DP-012-ai-insights-supplement.md) | AI 生成方法与贡献解读、补充材料链接与 AI 状态同步修复 | P1 | done |
| [DP-013](DP-013-multi-agent-conflict-prevention.md) | 多人协作防冲突与 PR 流程规范 | P1 | done |
| [DP-014](DP-014-docs-layering-agents-index.md) | 文档分层整理与 AGENTS.md 文件索引化 | P1 | done |
| [DP-015](DP-015-api-page-data-pagination.md) | 页面级 API 数据裁剪与论文列表分页 | P1 | done |
| [DP-016](DP-016-fulltext-insights-unlimited-pdf.md) | AI 方法/贡献解读改为全文依据并移除本地 PDF 大小限制 | P1 | done |
| [DP-017](DP-017-windows-test-compatibility.md) | 修复 Windows 下 7 项既有测试失败 | P2 | done |
| [DP-018](DP-018-abstract-html-cleanup.md) | 清洗摘要中的 HTML/JATS 标记与实体 | P1 | done |
| [DP-019](DP-019-ai-feature-toggles.md) | 设置页 AI 功能开关与界面裁剪 | P1 | done |
| [DP-020](DP-020-paper-pool.md) | 日报归档改为论文池 | P1 | done |
| [DP-021](DP-021-codebase-refactor.md) | 代码清理与前后端业务抽象重构 | P1 | done |
| [DP-022](DP-022-card-ui-icons-rating.md) | 论文卡片信息降噪、图标化与评分折叠交互 | P1 | done |
| [DP-023](DP-023-card-keyword-aggregation-icons.md) | 卡片关键词聚合与资源图标精细交互 | P1 | done |
| [DP-024](DP-024-pdf-reader-annotations.md) | 高保真 PDF 阅读器、划线与备注 | P1 | done |
| [DP-025](DP-025-global-light-dark-theme.md) | 全局 light/dark 主题适配 | P1 | done |
| [DP-026](DP-026-url-state-sync.md) | 页面与操作 URL 状态同步 | P1 | done |
| [DP-027](DP-027-pdf-annotation-fixes.md) | PDF 标记显示修复、预览与滚动条问题排查与跨页标记 | P1 | done |
| [DP-028](DP-028-tauri-rust-migration.md) | Tauri 桌面应用与 Rust 后端迁移 | P0 | done |
| [DP-029](DP-029-tauri-release-ci.md) | Tauri 发布 CI 与可下载安装包 Release | P1 | done |
| [DP-030](DP-030-pdf-proxy-ai-fixes.md) | 收藏 PDF 自动获取、动态代理检测与 OpenCode AI 连接修复 | P0 | done |
| [DP-031](DP-031-pdf-thumbnails-path-picker.md) | PDF 缩略图侧栏、页码跳转、文件夹选择器与设置页配置中心重构 | P1 | done |
| [DP-032](DP-032-i18n-zh-en.md) | 使用 vue-i18n 完成所有页面中英文适配 | P1 | done |
| [DP-033](DP-033-collector-date-range.md) | 论文采集器支持时间范围采集与去重 | P1 | done |
| [DP-034](DP-034-release-v0.4.1.md) | 准备并发布 v0.4.1 | P1 | done |
| [DP-035](DP-035-minor-ui-fixes.md) | 小红花图形化论文评分与 UI 细节修复 | P1 | done |
| [DP-036](DP-036-library.md) | Zotero 风格文献库 Library 与推荐/论文池合并 | P0 | done |
| [DP-037](DP-037-code-slimming.md) | 前端组件库化与前后端死代码清理 | P0 | done |
| [DP-038](DP-038-ui-fixes.md) | UI 交互修复、Library 回收站与 Crossref 元信息更新 | P1 | done |
| [DP-039](DP-039-tray-metadata-fixes.md) | 最小化到托盘可靠性修复与 CrossRef 元信息查询回退 | P1 | done |
| [DP-040](DP-040-library-details-collapse.md) | 修复 Library 详情面板展开后无法折叠 | P1 | done |
| [DP-041](DP-041-library-toolbar-simplify.md) | 简化 Library 顶部工具栏并改为表头右键选择列 | P1 | done |
| [DP-042](DP-042-release-v0.5.0.md) | 准备并发布 v0.5.0 | P1 | done |
| [DP-043](DP-043-close-to-tray.md) | 标题栏最小化到任务栏、关闭才隐藏到托盘 | P1 | done |
| [DP-044](DP-044-library-sidebar-collapse.md) | Library 分组/标签筛选标题与侧栏拖拽折叠 | P1 | done |
| [DP-045](DP-045-pdf-oxide-auto-crossref.md) | PDF 解析切换 pdf_oxide 与 Library 入库自动 CrossRef 刷新 | P1 | done |
| [DP-046](DP-046-release-v0.5.1.md) | 准备并发布 v0.5.1 | P1 | done |
| [DP-047](DP-047-pdf-library-ui-fixes.md) | PDF 预览滚动条、Library 自动/右键下载、详情交互、论文池边界与 PDF 标记修复 | P1 | done |
| [DP-048](DP-048-pdf-reading-agent.md) | PDF 阅读 Agent、预解析索引与 Agent UI Kit | P0 | done |
| [DP-049](DP-049-agent-ui-enhancements.md) | Agent UI 交互增强：表格滚动、全屏列宽、粘性折叠、图片缩放、HTML 沙箱、复制下载、回复语言、待确认标记跳转与多粒度引用 | P1 | done |
| [DP-050](DP-050-release-v0.5.2.md) | 准备并发布 v0.5.2 | P1 | done |
| [DP-051](DP-051-journal-if-title-translation-ux.md) | 期刊 2026 IF、标题翻译、论文池多关键词与桌面交互修复 | P1 | done |
| [DP-052](DP-052-data-directory-display.md) | 修复首次引导与设置页的数据目录显示 | P2 | done |
| [DP-053](DP-053-agent-artifact-fixes.md) | Agent 产物原生保存、HTML/SVG 渲染修复、侧栏 70% 上限与 PDF 聚焦高亮优化 | P1 | done |
| [DP-054](DP-054-release-v0.5.3.md) | 准备并发布 v0.5.3 | P1 | in_progress |
| [DP-055](DP-055-network-proxy-enhancement.md) | 修复并增强动态代理与网络客户端 | P0 | done |
| [DP-056](DP-056-ui-improvements.md) | PDF 预览首击设置跳转、Agent 侧栏对话列宽、论文卡片标题操作悬停、设置反馈邮箱与 macOS/Windows 自绘标题栏 | P1 | done |
| [DP-057](DP-057-settings-input-save-pool-keyword.md) | 修复设置页输入保存焦点丢失与论文池自定义关键词交互 | P1 | done |
| [DP-058](DP-058-agent-conversation-history.md) | Agent 对话轮次统计、多行标记、zstd 分段与历史按需加载 | P1 | done |
| [DP-059](DP-059-ga4-analytics.md) | GA4 Loopback WebView 上报与无侵入业务插桩 | P1 | done |
| [DP-060](DP-060-arxiv-source.md) | 新增 arXiv 公开来源与学科分区选择 | P1 | done |
| [DP-061](DP-061-biorxiv-category-selection.md) | 为 bioRxiv 增加可选学科分区 | P1 | done |
| [DP-062](DP-062-paper-text-unescape.md) | 清洗采集论文文本中的转义字符与实体 | P1 | done |
| [DP-063](DP-063-collection-presets-settings-refactor.md) | 期刊与分区预设、arXiv 可读名称及设置页重构 | P1 | done |
| [DP-064](DP-064-ga-rate-limit.md) | GA4 上报防风暴限流与重复抑制 | P1 | done |
| [DP-065](DP-065-release-v0.5.4.md) | 准备并发布 v0.5.4 | P1 | done |
| [DP-066](DP-066-agent-multiturn-cache.md) | Agent 多轮上下文缓存、去重读取与原文坐标自动计算 | P1 | done |
| [DP-067](DP-067-dependency-upgrade.md) | 升级前后端依赖到最新正式版 | P1 | done |
| [DP-068](DP-068-supplemental-journal-collection.md) | 补充未收录期刊采集与 ISSN 修复 | P0 | done |
| [DP-069](DP-069-browser-publisher-crawler.md) | Tauri WebView 多出版社浏览器采集引擎 | P0 | done |
| [DP-071](DP-071-agent-memory-telemetry-ui.md) | Agent 运行时复用、动态 token compact、Provider 模型上下文/输出规格、总结与复制 UI、多 Provider 模型发现与切换 | P1 | done |
| [DP-072](DP-072-ai-provider-ui-alignment.md) | AI Provider 设置 UI 对齐 DeepSeek Harness | P1 | done |
| [DP-073](DP-073-agent-context-memory-refactor.md) | Agent 上下文引擎与长期记忆系统重构（上下文投影、工具结果治理、溢出恢复、FTS 记忆召回与 UI） | P0 | done |
| [DP-074](DP-074-release-v0.5.5.md) | 准备并发布 v0.5.5 | P1 | in_progress |
