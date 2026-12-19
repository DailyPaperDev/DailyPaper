---
id: DP-014
title: 文档分层整理与 AGENTS.md 文件索引化
status: done
priority: P1
area: docs/process
created: 2026-12-19
dependencies:
  - DP-013
owner: Claude
branch: task/DP-014-docs-layering-agents-index
claimed_at: 2026-12-19
---

# DP-014 文档分层整理与 AGENTS.md 文件索引化

## 目标

把当前集中在 `AGENTS.md` 与单文件 `docs/architecture.md` 中的规则、架构和功能说明拆分为分层、按功能组织的文档体系；`AGENTS.md` 只保留仓库文件索引与“每次开发后更新对应文档”的强制要求，具体信息统一放到 `docs/` 下。

## 范围

1. 建立文档分层：
   - `docs/README.md`：文档地图、阅读顺序与每次开发后的文档更新矩阵。
   - `docs/workflows/`：协作开发流程与验证方式。
   - `docs/architecture/`：系统总览、后端、前端、数据模型/存储。
   - `docs/features/`：按功能拆分的推荐、论文阅读/AI、采集、引导与设置、数据管理说明。
2. 将 `AGENTS.md` 中 UI 基线、交互不变量、前端结构、后端/数据约束、协作流程、运行验证规则分别迁移到对应层级文档，避免重复与无用信息。
3. 重写 `AGENTS.md` 为纯文件索引：列出仓库文档、源码目录/关键文件、测试、配置与脚本，说明开始开发前阅读 `docs/README.md`，以及每次开发完成后必须更新受影响文档。
4. 保留 `docs/architecture.md` 作为兼容跳转页，指向新的分层架构文档；更新 `README.md` 引用。
5. 同步更新 `.agent/tasks/README.md` 任务索引，并记录验证结果。

## 验收标准

- [x] `AGENTS.md` 只包含阅读/更新文档提示和文件索引，不再承载大段功能规则。
- [x] `docs/` 按 workflows / architecture / features 分层，每个功能有独立文档，内容不重复且保留既有约束。
- [x] `docs/README.md` 明确每次开发后必须更新对应文档的矩阵与规则。
- [x] 所有文档内部链接和文件路径指向真实存在的文件/目录；无残留旧架构文档引用。
- [x] 本次更新遵循 DP-013 流程：任务分支、Draft PR、小步提交、Ready、仅 PR 合并。

## 实现与验证记录

- 新增文档总览 `docs/README.md`：定义 workflows / architecture / features 分层、阅读顺序与每次开发后的强制文档更新矩阵。
- 新增流程文档 `docs/workflows/development.md`、`docs/workflows/verification.md`，完整迁移原 `AGENTS.md` 的协作规则与运行验证要求。
- 将原单文件架构文档拆分为 `docs/architecture/overview.md`、`backend.md`、`frontend.md`、`data.md`；保留 `docs/architecture.md` 作为兼容跳转页。
- 按功能新增 `docs/features/recommendations.md`、`paper-reading.md`、`collection.md`、`onboarding-settings.md`、`data-management.md`，保留既有交互不变量、API 与测试说明。
- 将 `AGENTS.md` 重写为纯文件索引（115 行），明确“开始开发前阅读 docs/README.md”和“每次开发完成后必须更新对应文档”；同步更新 `README.md` 文档入口与 `.agent/tasks/README.md`。
- 验证（纯文档改动）：`git diff --check` 通过；Markdown 相对链接检查 15 个文档 0 缺失；AGENTS 目录/文件索引与源码、测试、配置、脚本实际路径核对一致；按 DP-013 流程通过任务分支、Draft PR、小步提交与 PR 自动合并。
