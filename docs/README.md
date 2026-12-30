# DailyPaper 文档

本目录是项目的技术文档与协作规则来源；根 `README.md` 面向使用者，[`AGENTS.md`](../AGENTS.md) 只保留 Agent 入口、关键约束与检索方式。所有具体规则、架构说明、UI/测试规范与功能约束都写在 `docs/` 下。

## 文档分层与阅读顺序

1. **流程层 `docs/workflows/`**：开发前先读：
   - [development.md](workflows/development.md)：任务认领、分支、Draft PR、小步提交、冲突处理与仅 PR 合并流程。
   - [verification.md](workflows/verification.md)：桌面开发启动、测试命令、发布 CI/自动更新验证、真实桌面验证与数据安全。
   - [testing.md](workflows/testing.md)：测试分层、文件放置、mock/隔离边界、断言规范与按变更类型的最低测试要求。
2. **架构层 `docs/architecture/`**：跨功能系统结构与约束，细节按模块继续分层：
   - [overview.md](architecture/overview.md)：Tauri 桌面总体架构、边界与数据流。
   - [backend.md](architecture/backend.md)：Rust workspace 分层与 crate 边界；细节位于 `architecture/backend/`（`workspace-ipc`、`runtime-config`、`net`、`storage`、`recommendations`、`collector`、`browser`、`ai`、`pdf`、`agent`、`ga`）。
   - [frontend.md](architecture/frontend.md)：前端分层、页面/组件/store/service/domain 规则、路由与 URL 状态；细节位于 `architecture/frontend/`（`desktop-shell`、`analytics`、`onboarding-settings`、`collection`、`recommendations`、`journal-metrics`、`data-management`、`paper-reading`、`library`、`reading-agent`）。
   - [data.md](architecture/data.md)：SQLite 模型、数据目录/路径解析、迁移与私有文件安全；细节位于 `architecture/data/`（`sqlite`、`directories`、`migration`、`security`）。
3. **UI 规范层 `docs/ui/`**：
   - [design.md](ui/design.md)：跨页面视觉/布局/组件/交互/可访问性规范与评审清单（含 Agent 产物、PDF 高亮等专题约束）。
4. **功能层 `docs/features/`**：按功能记录用户可见行为、前后端实现边界、IPC/数据影响、交互不变量与验证点：
   - [recommendations.md](features/recommendations.md)：推荐算法、每日快照、多维解释、自定义偏好、AI 辅助与评分归档。
   - [paper-reading.md](features/paper-reading.md)：统一论文卡片、收藏/笔记、按需翻译、AI 解读与 PDF 阅读器。
   - [journal-metrics.md](features/journal-metrics.md)：193 本追踪期刊的 2026 年 JCR 影响因子（2025 JIF）数据与显示（96 本已核验，其余显示 N/A）。
   - [reading-agent.md](features/reading-agent.md)：PDF 预解析索引、本地阅读 Agent、JSONL 对话、SVG/HTML 产物与 Agent UI Kit。
   - [library.md](features/library.md)：Zotero 风格 Library：分组/标签、多 PDF 附件、导入/DOI 添加与阅读器适配。
   - [collection.md](features/collection.md)：Europe PMC/PubMed/bioRxiv/arXiv/OpenAlex 公开来源与 Frontiers/MDPI 浏览器来源采集、专业预设与可读学科分区、并发重试、去重、进度、调度与发布商策略。
   - [onboarding-settings.md](features/onboarding-settings.md)：首次启动引导、设置页、配置中心、AI provider 与数据目录迁移。
   - [desktop-shell.md](features/desktop-shell.md)：自绘标题栏、侧栏、更新/托盘、国际化、主题/UI Kit、全局滚动条与发布保护。
   - [analytics.md](features/analytics.md)：GA4 无侵入自动埋点（页面/交互/业务白名单）、Loopback 隔离、限流与防循环保护、环境变量开关与隐私边界。
   - [data-management.md](features/data-management.md)：本地数据模型、显式迁移、私有文件与环境变量。
5. **任务层 `.agent/tasks/`**：任务文件与索引，记录范围、状态与验证结果；不代替长期文档。
6. `docs/architecture.md` 保留为旧链接的兼容跳转页。

## 二级文件索引

[`AGENTS.md`](../AGENTS.md) 不再维护一级文件索引。定位具体文件时按端查看二级索引：

- 前端索引 [frontend-index.md](frontend-index.md)：前端文档入口、根配置、`src/`、`packages/`、`tests/`。
- 后端索引 [backend-index.md](backend-index.md)：后端与数据文档入口、根配置、`src-tauri/`、Rust crates 与集成测试。

二级索引只记录“路径 → 简短职责 → 详情文档入口”，不得把长篇实现细节写回索引；实现细节归属对应 `architecture/{frontend,backend,data}/*.md`、`features/*.md`、`ui/design.md` 或 `workflows/testing.md`。新增/删除/重命名文件时只更新对应端索引，不修改 `AGENTS.md`。

## 每次开发后必须更新对应文档

**强制要求：每次开发（功能、修复、重构、接口、数据结构、UI、流程或测试方式变更）完成后，必须在同一任务分支/PR 中更新受影响的文档；代码与文档一起提交，不能只改代码。** 在任务文件标记 `status: done` 前检查下表并完成更新。

| 变更类型 | 必须更新的文档 |
| --- | --- |
| 功能、用户可见行为、启动方式、环境变量 | `README.md` + 对应 `docs/features/*.md` |
| Rust crate、Tauri IPC、校验/错误约定、存储或 AI 边界 | 对应 `docs/architecture/backend/*.md` + 对应功能文档 |
| 前端路由、页面、组件、store、service、domain 或交互不变量 | 对应 `docs/architecture/frontend/*.md` + 对应功能文档 |
| 公共 UI 设计、视觉/组件/交互/可访问性规范 | `docs/ui/design.md` + 相关前端架构/功能文档 |
| 测试分层、用例放置、mock/断言规范 | `docs/workflows/testing.md` |
| 数据库模型/表、数据目录布局、路径解析、迁移或私有数据约束 | 对应 `docs/architecture/data/*.md` + 对应功能文档 |
| 协作流程、分支/PR/提交/冲突规则 | `docs/workflows/development.md` |
| 启动、测试命令、发布 CI/自动更新、手工验收方式 | `docs/workflows/verification.md` |
| 新增/删除/重命名源码或文档文件、目录职责变化 | `docs/frontend-index.md` 或 `docs/backend-index.md`（必要时同步 `README.md` 项目结构；不修改 `AGENTS.md` 文件列表） |
| 任务认领/完成/验证记录 | `.agent/tasks/DP-*.md` + `.agent/tasks/README.md` |

## 文档维护规则

- 同一事实只在最合适的单一位置写一次；其他文档用链接引用，避免多处复制后失步。
- 文档按层与功能拆分：架构索引只保留跨功能约束与子文档入口，实现细节写入 `architecture/{frontend,backend,data}/*.md` 或 `features/*.md`；不要重新合并成巨型单文件。
- 新功能按功能新增 `docs/features/<feature>.md`，更新本文件功能索引与受影响的架构层文档；涉及文件增删再更新对应二级索引，不把规则写入 `AGENTS.md`。
- `AGENTS.md` 只保留入口、关键约束与检索方式；禁止把一级文件索引重新写回 `AGENTS.md`。
- 文档中的路径、链接和命令必须指向真实存在的文件、目录或脚本；删除/重命名文件时同步修正所有引用，不留下旧文件名。
- 仓库文件和路径使用 ASCII；文档中不得写入 API Key、读者数据库内容、PDF、日志、备份或临时数据。
- 任务文档记录实现与验证结果；长期规则写入对应分层文档。
