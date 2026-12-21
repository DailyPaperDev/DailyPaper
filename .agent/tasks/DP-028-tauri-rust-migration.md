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

- Tauri 2 + Vue 3，使用 Tauri IPC commands/events；不保留本机 HTTP API 作为桌面应用的必需后端。
- Rust 网络 I/O 使用异步 `reqwest`；AI 能力基于 `rig`；日志与诊断使用 `tracing`。
- PDF 到 Markdown 使用 `pdf4rag` crate；用真实论文 PDF 验证解析结果、缓存兼容和跨平台打包。
- Rayon 用于 CPU 密集型任务的多线程处理；网络请求使用 async，不在线程池中阻塞；避免与 PDF 解析器内部 worker 形成过量嵌套并行。
- SQLite 延续现有 schema 和用户数据，不以删除/重建数据库解决迁移问题。
- API Key、笔记、评分和论文全文等本地私有数据不写入日志、URL、测试夹具或仓库。

## 实施阶段

1. **桌面基础层（当前阶段）**：搭建 Tauri/Rust 项目，接入现有 Vue 构建；实现 typed IPC/service 边界与最小健康/初始化命令；确立 Rust 错误、tracing 日志、配置与数据目录的约定；完成桌面窗口及基本导航适配。
2. **数据与核心领域**：Rust SQLite/schema 初始化、路径解析、bootstrap、论文池、收藏、评分、推荐、偏好、onboarding 与设置；保持 API 既有数据语义和分页行为。
3. **采集与 AI**：以 reqwest 迁移 Europe PMC/PubMed、重试、调度及 provider 请求；以 rig 实现摘要翻译、方法/贡献解读和推荐偏好 AI；保留 provider 配置/endpoint 能力、安全错误分类及功能开关。
4. **PDF 与数据管理**：迁移 PDF 查找/下载、标注 CRUD、`pdf4rag` 全文解析/缓存、备份/恢复和路径迁移；保留失败回滚、进度事件和既有 SQLite/PDF 数据。
5. **桌面体验与退役旧栈**：适配原生文件/目录选择、系统数据目录、路由/可恢复状态、键盘与窗口行为；验证目标 OS 打包后，逐步移除 FastAPI/uvicorn、Web CORS/代理和不再需要的 Python 业务依赖。

每阶段拆为可独立审查和验证的 PR；未完成的阶段应继续建立后续任务，不以本任务的 Tauri shell 成功启动作为全量迁移完成。

## 本阶段范围

- Tauri 2 桌面壳与 Rust 项目基础。
- Vue 保持现有组件/store/service 分层，新增 IPC adapter，避免页面直接耦合 Tauri command。
- 最小健康状态/bootstrap command 和 command error 约定。
- 记录目标依赖职责与可验证的后续迁移顺序。
- 不在本阶段重写所有 Python 业务模块，也不删除旧 Web/Python 启动方式；移除工作需待功能迁移完成后单独验收。

## 验收标准

- Tauri 开发环境可运行 Vue UI 和 Rust command，不要求启动 Python API 或 HTTP 服务。
- IPC adapter 有类型化输入/输出和明确错误呈现；组件/store 不直接散布 command invoke。
- Rust 后端配置并按职责采用 reqwest、tracing、rig、pdf4rag 与 Rayon；CPU 并行与异步网络 I/O 分工清晰。
- 窗口使用桌面尺寸/布局基线；关键页面无明显横向溢出，键盘焦点可见，系统对话框能力有清晰接入点。
- Linux/macOS/Windows 的构建依赖和无法验证的平台明确记录；本机至少完成 Rust 测试、前端 typecheck/build 与 Tauri 启动验证。
- 同步更新 README、架构/验证文档和 AGENTS 文件索引；不提交运行时数据、API Key、PDF 或缓存。

## 风险与检查

- `pdf4rag` 近期发布，须先以真实 PDF 验证多栏顺序、表格/图片、缓存、PDFium 依赖和包体积。
- `rig` 对现有 AI provider、用户自定义 endpoint 与请求格式的覆盖需逐一核对；缺少能力时提供兼容 adapter，不能静默丢 provider。
- Tauri IPC 和文件系统能力需遵循最小权限；文件访问只允许应用数据目录或用户显式选择的路径。
- Rust schema 初始化与迁移必须兼容用户现有数据库，并在修改数据前备份/验证。
