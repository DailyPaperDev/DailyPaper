# 协作开发流程

待开发任务位于 `.agent/tasks/`。多人/多代理协作遵循 **小任务、短分支、Draft PR 先行、小步提交、频繁同步、仅 PR 合并**。开始开发前先同步远程并确认任务未被认领；**不要直接在 `main` 上开发任务**，也不要在没有成功推送认领提交和 Draft PR 的情况下开始实现。

## 基本原则

- 一个任务只对应一个任务分支和一个 PR；不要把多个无关任务塞进同一分支。
- 认领成功后立即推送并创建指向 `main` 的 Draft PR，让团队看到正在进行的工作与计划修改的共享文件，减少重复认领和并行修改同一区域。
- 已推送或已开 PR 的任务分支禁止 `rebase` 和 `git push --force`；需要同步时用 merge 合入 `origin/main`，保留可审计历史并方便 PR 合并。
- 分支生命周期尽量短（建议 1–2 个工作日内完成并合并）；大任务拆成多个可独立合并的小任务/阶段 PR，避免长期分支累积冲突。
- **任何变更合入 `main` 只能通过 PR**；不允许在本地 `main` 直接修改、直接 `git push origin main` 或绕过 PR 合并。PR 合并前必须处理冲突并完成必要验证。
- **每次开发完成后必须同步更新对应文档**；更新矩阵与维护规则见 [docs/README.md](../README.md)。

## 开发前同步 `main` 与任务分支

每次开始开发（包括继续已有任务）前，先确认工作区干净并同步远程：

```powershell
git status --short
git switch main
git fetch origin
git pull --ff-only
```

- 有未提交改动时，先提交到自己的任务分支或妥善暂存，不要用 `pull` 覆盖工作。
- `git pull` 失败、有冲突或远程不可达时，先解决 Git 问题；不要跳过同步直接开发。
- 在任务分支继续开发前，也要合入最新 `origin/main`。至少在每天首次开发、开始修改共享文件前、其他 PR 合并后、准备大提交或标记 PR Ready 前执行：

```powershell
git fetch origin
git merge --no-edit origin/main
```

- 已推送/已开 PR 的分支只使用 merge，不要用 `rebase` 重写已发布历史，也不要 `git push --force`。
- 合入 `origin/main` 遇到冲突时，在当前任务分支解决并保留双方功能，运行相关测试后再继续；不要丢弃或覆盖他人的已合并提交。

## 认领任务：分支 + Draft PR 先行

1. 只选择 `.agent/tasks/` 中 `status: pending` 的任务；先检查远程分支、打开 PR 和任务状态，已有同名任务分支、打开中的 PR 或任务已是 `in_progress` 时不得重复认领：

```powershell
git fetch origin
git ls-remote --heads origin "task/DP-<id>-*"
gh pr list --state open --search "DP-<id> in:title"
```

2. 从最新 `main` 创建任务分支，分支名使用 ASCII：

```powershell
git switch main
git pull --ff-only
git switch -c task/DP-001-python-auto-collect
```

3. 立即修改对应任务文件 front matter，明确表示“已认领、正在该分支开发”：

```yaml
status: in_progress
owner: <你的名字>
branch: task/DP-001-python-auto-collect
claimed_at: 2026-12-18
```

4. 立即提交并推送认领提交：

```powershell
git add .agent/tasks/DP-001-python-auto-collect.md
git commit -m "Claim DP-001: Python 自动采集论文"
git push -u origin task/DP-001-python-auto-collect
```

5. 推送成功后**立即创建一个指向 `main` 的 Draft PR**，表示该任务正在开发；PR 标题包含 `DP-<id>`，正文写明当前状态、范围和计划修改的共享文件：

```powershell
gh pr create --draft --base main --head task/DP-001-python-auto-collect --title "DP-001: Python 自动采集论文" --body "Status: in_progress

范围：...
计划修改的共享文件：..."
```

**认领成功的标志是：任务文件显示 `status: in_progress`、远程任务分支可见、且对应的 Draft PR 已创建并指向 `main`。** 这三点完成前不要开始实现；如果推送或创建 PR 失败，任务尚未成功认领，先解决 Git/网络/权限问题。不要把认领提交直接推到 `main`。若仓库暂时不支持 Draft PR，则创建普通 PR 并在标题/正文标注 `WIP / in_progress`，在完成前不得合并。

## 小步提交与增量推送

- 按单一逻辑职责拆分提交（例如：模型/后端逻辑、API、前端交互、测试、文档）；不要把功能实现、重构、格式化、无关文档和大量未验证改动堆在一个大提交里。
- 每个提交尽量可审查、可运行；除生成文件/迁移文件外，单次提交聚焦一个模块，建议有效改动控制在约 200–300 行以内，超过时继续拆分。
- 提交信息带任务 ID 和类型前缀，例如 `DP-001: feat: ...`、`DP-001: fix: ...`、`DP-001: test: ...`、`DP-001: docs: ...`；同一任务用多个小提交呈现方案演进。
- 每完成一个可验证的小步骤就提交并推送到任务分支（Draft PR 会持续更新），不要长时间只在本地堆积大量未推送提交。
- 推送前先执行同步步骤，运行相关测试并确认 `git diff --check` 无空白错误；不要把密钥、数据库、PDF、日志、缓存、`node_modules/`、`dist/` 或临时文件提交到 Git。

## 减少冲突的文件规则

- 只改与任务直接相关的文件和行；禁止顺手全文件格式化、批量重排 import/函数/样式、无必要重命名或移动既有符号/文件。不要修改其他任务分支正在处理的文件，除非本任务确实需要，并在 Draft PR 正文说明。
- 对共享热点文件（如 `src-tauri/crates/dailypaper-api/src/lib.rs`、`src-tauri/crates/dailypaper-storage/src/lib.rs`、`src-tauri/Cargo.toml`、`src/types/api.ts`、`src/stores/*`、`src/services/desktop.ts`、`src/styles.css`、`src/components/paper/PaperCard.vue`、`src/components/layout/DesktopTitleBar.vue`、`README.md`、`docs/**`、`AGENTS.md`、`.agent/tasks/README.md`）保持最小增量修改：
  - 新模型、函数、路由、类型、样式优先追加到文件现有分区末尾或对应扩展点，不搬动既有代码块；
  - 一个共享文件的相关修改尽量集中在独立的小提交中，PR 正文列出涉及的共享文件；
  - 任务索引与文档新增内容追加在对应表格/章节末尾，不重排既有条目或重写无关段落。
- 修改共享文件前先查看打开的 PR：`gh pr list --state open`。若其他进行中的 PR 正在修改同一共享文件，先协调合并顺序；后合并的分支负责合入最新 `origin/main` 并解决冲突。无法协调时拆分修改或等待依赖 PR 合并，不要互相覆盖。
- 数据库/API 演进优先采用向后兼容的追加方式（新表、新字段、新路由），把模型、API、前端类型和测试放在同一任务内的小提交序列中；不要在多个并行任务中拉扯同一旧结构。
- 提交前检查 `git diff --check`、`git diff --stat` 和冲突标记；只提交属于本任务的预期文件。

## 完成、冲突解决与 PR 合并

- 完成后把任务文件改为 `status: done`，补齐实现与验证结果；按 [docs/README.md](../README.md) 的更新矩阵同步更新对应文档，提交并推送到同一任务分支。
- 标记 Ready 前再次合入最新 `origin/main` 并解决冲突：

```powershell
git fetch origin
git merge --no-edit origin/main
```

- 如出现冲突，在当前任务分支手动解决并保留双方功能，重新运行相关测试；禁止用 `--force` 覆盖他人提交，不要跳过验证直接合并。
- 在 PR 正文补充变更摘要、测试/浏览器验证结果和影响范围；运行 [verification.md](verification.md) 要求的验证后，将 Draft PR 转为 Ready：

```powershell
gh pr ready <pr-number>
```

- 只通过 PR 合入 `main`，启用或执行 PR 合并：

```powershell
gh pr merge <pr-number> --auto --merge
```

- 合并后同步本地 `main` 并确认 PR 状态为 `MERGED`：

```powershell
git switch main
git pull --ff-only
gh pr view <pr-number> --json state,mergeCommit
```

## 放弃或暂停任务

- 把任务文件恢复为 `status: pending`，清空 `owner` / `branch` 并写明原因，提交并推送到原任务分支。
- 若已创建 Draft PR，先关闭 PR（`gh pr close <pr-number>`）并在任务/PR 中说明放弃原因；由维护者清理旧任务分支，避免后续认领因远程分支仍存在而受阻。
