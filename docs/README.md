# DailyPaper 文档

本目录是项目的技术文档与协作规则来源；`README.md` 是面向使用者的项目入口，`AGENTS.md` 只保留仓库文件索引。所有具体规则、架构说明和功能约束都写在 `docs/` 下。

## 文档分层与阅读顺序

1. **流程层 `docs/workflows/`**：开发前先读：
   - [development.md](workflows/development.md)：任务认领、分支、Draft PR、小步提交、冲突处理与仅 PR 合并流程。
   - [verification.md](workflows/verification.md)：桌面开发启动、Rust/前端测试命令、发布 CI/自动更新验证、真实桌面验证与数据安全。
2. **架构层 `docs/architecture/`**：跨功能的系统结构与约束：
   - [overview.md](architecture/overview.md)：Tauri 桌面总体架构、Rust crates 与前端数据流。
   - [backend.md](architecture/backend.md)：Rust workspace 各 crate 职责、采集并发与实时进度事件、IPC 边界与通用约定。
   - [frontend.md](architecture/frontend.md)：桌面端前端分层、页面/组件/store/service/domain 规则、路由、URL 状态同步、主题与 UI 基线。
   - [data.md](architecture/data.md)：SQLx/SQLite 模型、数据目录/路径解析、私有文件与备份安全。
3. **功能层 `docs/features/`**：按功能撰写行为、IPC 服务、交互不变量与验证点：
   - [recommendations.md](features/recommendations.md)：推荐算法、每日快照（候选取自论文池）、多维解释、自定义偏好、AI 辅助、评分归档与页面状态；推荐页内“推荐 / 论文池”视图切换与旧链接兼容。
   - [paper-reading.md](features/paper-reading.md)：统一论文卡片、关键词聚合、收藏/笔记/导出、按需翻译、基于全文的 AI 解读与 PDFium WASM 阅读器/标注/多标签/缩略图侧栏/页码输入/极简独立窗口/快捷键/全屏沉浸阅读。
   - [journal-metrics.md](features/journal-metrics.md)：97 本追踪期刊的 2026 年 JCR 影响因子（2025 JIF）数据、来源核验、eLife N/A、显示与配置 v3 迁移。
   - [reading-agent.md](features/reading-agent.md)：PDF 预解析逐页索引、本地阅读 Agent、前端页面快照、自动待确认标记、被引论文追问、JSONL 对话持久化与 Agent UI Kit。
   - [library.md](features/library.md)：Zotero 风格 Library 文献库——分组/标签、多 PDF 附件、PDF 导入与 Crossref 元信息搜索、DOI 添加与开放获取 PDF 自动下载、附件阅读器/独立窗口适配。
   - [collection.md](features/collection.md)：Europe PMC/PubMed/bioRxiv 公开来源采集、多线程并发重试、规范化去重、来源元信息、实时 `collector-progress` 进度与多时间点调度。
   - [onboarding-settings.md](features/onboarding-settings.md)：首次启动引导、两栏设置页与配置中心（应用/外观/论文采集/AI/数据/推荐）、AI provider/功能开关、采集配置、开机自启/托盘与系统文件夹选择器在线数据目录迁移。
   - [data-management.md](features/data-management.md)：显式数据目录迁移、私有文件与环境变量。
4. **任务层 `.agent/tasks/`**：任务文件与索引，记录范围、状态与验证结果（当前至 `DP-051`）；不代替长期文档。
5. `docs/architecture.md` 保留为旧链接的兼容跳转页，具体内容已拆分到 `docs/architecture/`。

## 每次开发后必须更新对应文档

**强制要求：每次开发（功能、修复、重构、接口、数据结构、UI、流程或测试方式变更）完成后，必须在同一任务分支/PR 中更新受影响的文档；代码与文档一起提交，不能只改代码。** 在任务文件标记 `status: done` 前检查下表并完成更新。

| 变更类型 | 必须更新的文档 |
| --- | --- |
| 功能、用户可见行为、启动方式、环境变量 | `README.md` + 对应 `docs/features/*.md` |
| Rust crate、Tauri IPC、校验/错误约定、存储或 AI 边界 | `docs/architecture/backend.md` + 对应功能文档 |
| 前端路由、页面、组件、store、service、domain、样式基线或交互不变量 | `docs/architecture/frontend.md` + 对应功能文档 |
| 数据库模型/表、数据目录布局、路径解析、私有数据约束 | `docs/architecture/data.md` + 对应功能文档 |
| 协作流程、分支/PR/提交/冲突规则 | `docs/workflows/development.md` |
| 启动、测试、验证方式 | `docs/workflows/verification.md` |
| 新增/删除/重命名源码或文档文件、目录职责变化 | `AGENTS.md` 文件索引 + 本文件索引（+ `README.md` 项目结构） |
| 任务认领/完成/验证记录 | `.agent/tasks/DP-*.md` + `.agent/tasks/README.md` |

## 文档维护规则

- 同一事实只在最合适的单一位置写一次，其他文档用链接引用，避免多处复制后失步。
- 新功能按功能新增 `docs/features/<feature>.md`，同时更新本文件索引和 `AGENTS.md` 文件索引；不要把新规则继续堆进 `AGENTS.md`。
- 文档中的路径、链接和命令必须指向真实存在的文件、目录或脚本；删除/重命名文件时同步修正所有引用，不留下旧文件名。
- 功能文档按功能边界拆分，架构文档保持跨功能视角；不要把大量功能细节重新合并成单个巨型架构文档。
- 仓库文件和路径使用 ASCII；文档中不得写入 API Key、读者数据库内容、PDF、日志、备份或临时数据。
- 任务文档记录实现与验证结果；`AGENTS.md` 只维护文件索引和文档更新入口。
