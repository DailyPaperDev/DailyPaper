# AGENTS.md

DailyPaper 是 Tauri 2 桌面应用：Rust workspace 位于 `src-tauri/`，Vue 3 + TypeScript 前端位于 `src/`，内部 Agent UI 包位于 `packages/`。

## 开始前

1. 先读 [`docs/README.md`](docs/README.md)：其中维护文档阅读顺序、文档与目录索引、文档更新矩阵及协作规则。
2. 按任务查看对应 `docs/features/<feature>.md`；跨功能架构见 `docs/architecture/`，UI 规范见 [`docs/ui/design.md`](docs/ui/design.md)，测试规范见 [`docs/workflows/testing.md`](docs/workflows/testing.md)。
3. 定位文件时按端查看二级索引：前端见 [`docs/frontend-index.md`](docs/frontend-index.md)，后端见 [`docs/backend-index.md`](docs/backend-index.md)；实现细节继续查看索引指向的分层文档。任务索引见 [`.agent/tasks/README.md`](.agent/tasks/README.md)。日常搜索优先使用 `rg --files` 与 `rg`。

## 关键约束

- 不要在 `main` 直接开发；按 [docs/workflows/development.md](docs/workflows/development.md) 在独立任务分支和 Draft PR 中工作，同步 `main` 时使用 merge 而非 rebase/force push。
- 每次功能、修复、重构或接口变化完成后，按 [docs/README.md](docs/README.md) 的更新矩阵同步受影响文档，并与代码提交到同一任务分支/PR。
- 文档按层与功能拆分：功能行为写入 `docs/features/<feature>.md`；前端、后端与数据实现细节分别写入 `docs/architecture/{frontend,backend,data}/`；公共 UI 与测试规范分别写入 `docs/ui/design.md` 与 `docs/workflows/testing.md`。
- 二级索引只记录文件位置、简短职责与详情入口，不承载长篇实现细节；新增、删除或重命名文件时只更新 [`docs/frontend-index.md`](docs/frontend-index.md) 或 [`docs/backend-index.md`](docs/backend-index.md)，不要修改本文件。
- 提交前按 [docs/workflows/verification.md](docs/workflows/verification.md) 执行相关验证，并运行 `git diff --check`。
