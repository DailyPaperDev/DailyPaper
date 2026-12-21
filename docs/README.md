# DailyPaper 文档

本目录是项目的技术文档与协作规则来源；`README.md` 是面向使用者的项目入口，`AGENTS.md` 只保留仓库文件索引。所有具体规则、架构说明和功能约束都写在 `docs/` 下。

## 文档分层与阅读顺序

1. **流程层 `docs/workflows/`**：如何协作开发与验证。每次开发前先读：
   - [development.md](workflows/development.md)：任务认领、分支、Draft PR、小步提交、冲突处理与仅 PR 合并流程。
   - [verification.md](workflows/verification.md)：运行服务、测试命令与真实浏览器验证要求。
2. **架构层 `docs/architecture/`**：跨功能的系统结构与约束：
   - [overview.md](architecture/overview.md)：系统边界、组件关系与总体数据流。
   - [backend.md](architecture/backend.md)：后端模块职责、API-only 约束与通用约定。
   - [frontend.md](architecture/frontend.md)：前端分层、页面/组件/store/service/domain 规则、全局 URL 状态同步、全局 light/dark 主题、路由与 UI 基线。
   - [data.md](architecture/data.md)：数据库模型、ORM 规则、运行时数据目录、路径解析与私有数据安全。
3. **功能层 `docs/features/`**：按功能撰写行为、API、交互不变量与验证点：
   - [recommendations.md](features/recommendations.md)：推荐算法、每日快照（候选取自论文池）、多维解释、自定义偏好、AI 辅助、URL 分页/隐藏状态与评分归档。
   - [paper-reading.md](features/paper-reading.md)：统一论文卡片（信息降噪、关键词点击聚合、图标 tooltip/按类型高亮/同类型链接分组面板、评分折叠/悬停展开、保留多行阅读、展开/译文 URL 同步）、完整论文池（`PaperPoolPage`/`PoolControls`、`usePagedRequest` 共享分页，按天/期刊/关键词/时间排序与筛选 URL 同步）、回到顶部按钮、按需翻译、基于全文的 AI 方法/贡献解读、直达补充材料图标、收藏/笔记（本地 PDF 状态以 Rust SQLite 为准并在收藏页刷新合并）与 PDFium WASM 本地 PDF 阅读器（高分屏/缩放瓦片、选区颜色预览、跨页文本选区标记、备注自动保存、自定义滚动条与背景滚动锁、跟随全局 light/dark 主题、URL 视图恢复与锁定/错误降级）；Tauri 桌面标题栏提供 Chrome 风格 PDF 多标签页（打开/切换/关闭，选中仅文字高亮）并通过系统浏览器打开 HTTP(S) 外链。
   - [collection.md](features/collection.md)：公开来源采集、并发与重试、来源隔离、进度与多时间点定时调度。
   - [onboarding-settings.md](features/onboarding-settings.md)：首次启动引导、精简设置页、AI provider 配置、采集时间编辑、在线数据目录迁移与引导/面板 URL 参数。
   - [data-management.md](features/data-management.md)：本地备份/恢复、显式迁移与运行时配置安全。
4. **任务层 `.agent/tasks/`**：任务文件与索引，记录待开发/开发中的工作、认领状态和验证结果（当前至 `DP-028`）；不代替长期文档。
5. `docs/architecture.md` 保留为旧链接的兼容跳转页，具体内容已拆分到 `docs/architecture/`。

## 每次开发后必须更新对应文档

**强制要求：每次开发（功能、修复、重构、接口、数据结构、UI、流程或测试方式变更）完成后，必须在同一任务分支/PR 中更新受影响的文档；代码与文档一起提交，不能只改代码。** 在任务文件标记 `status: done` 前检查下表并完成更新。

| 变更类型 | 必须更新的文档 |
| --- | --- |
| 功能、用户可见行为、启动方式、环境变量、CLI | `README.md` + 对应 `docs/features/*.md` |
| 后端模块、API、校验/错误约定、AI 调用边界 | `docs/architecture/backend.md` + 对应功能文档 |
| 前端路由、页面、组件、store、service、domain、样式基线或交互不变量 | `docs/architecture/frontend.md` + 对应功能文档 |
| 数据库模型/表、ORM 规则、路径解析、运行时数据布局、私有数据约束 | `docs/architecture/data.md` + 对应功能文档 |
| 协作流程、分支/PR/提交/冲突规则 | `docs/workflows/development.md` |
| 运行、测试、浏览器验证方式 | `docs/workflows/verification.md` |
| 新增/删除/重命名源码或文档文件、目录职责变化 | `AGENTS.md` 文件索引 + 本文件索引（+ `README.md` 项目结构） |
| 任务认领/完成/验证记录 | `.agent/tasks/DP-*.md` + `.agent/tasks/README.md` |

## 文档维护规则

- 同一事实只在最合适的单一位置写一次，其他文档用链接引用，避免多处复制后失步。
- 新功能按功能新增 `docs/features/<feature>.md`，同时更新本文件索引和 `AGENTS.md` 文件索引；不要把新规则继续堆进 `AGENTS.md`。
- 文档中的路径、链接和命令必须指向真实存在的文件、目录或脚本；删除/重命名文件时同步修正所有引用，不留下旧文件名。
- 功能文档按功能边界拆分，架构文档保持跨功能视角；不要把大量功能细节重新合并成单个巨型架构文档。
- 仓库文件和路径使用 ASCII；文档中不得写入 API Key、读者数据库内容、PDF、日志、备份或临时数据。
- 任务文档记录实现与验证结果；`AGENTS.md` 只维护文件索引和文档更新入口。
