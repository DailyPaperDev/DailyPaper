---
id: DP-013
title: 多人协作防冲突与 PR 流程规范
status: done
priority: P1
area: docs/process
created: 2026-12-19
dependencies: []
owner: Claude
branch: task/DP-013-multi-agent-conflict-prevention
claimed_at: 2026-12-19
---

# DP-013 多人协作防冲突与 PR 流程规范

## 目标

在 `AGENTS.md` 中建立多人/多代理协作时的分支、Draft PR、小步提交、同步、共享文件修改和 PR 合并规则，降低长期分支与集中式大提交造成的代码冲突，并确保所有合入 `main` 的变更只通过 PR 完成。

## 范围

1. 认领任务时从最新 `main` 创建任务分支，推送认领提交后立即创建指向 `main` 的 Draft PR 表示开发中。
2. 任务分支发布后不得 rebase/force-push；按工作日/合并窗口合入最新 `origin/main`。
3. 将大改动拆成逻辑单一、可验证的小提交，频繁推送到任务分支/Draft PR。
4. 明确共享文件的最小化修改、追加式扩展、格式化限制、跨 PR 协调和冲突解决责任。
5. 完成时将任务改为 `done`、更新验证、转 Ready 并仅通过 PR 合并；放弃/暂停时关闭 Draft PR 并恢复任务状态。
6. 同步更新 `.agent/tasks/README.md` 的任务约定与索引。

## 验收标准

- [x] `AGENTS.md` 第 5 节明确“分支 + Draft PR 先行”的认领成功标志与命令。
- [x] 明确小步提交拆分原则、提交信息格式、频繁推送与禁止强制推送规则。
- [x] 明确共享文件/共享文档/数据库与 API 的防冲突约束，以及跨 PR 遇冲突时的处理顺序。
- [x] 明确完成、Ready、PR 自动合并、任务放弃/暂停和本地 `main` 同步流程。
- [x] 本次规范更新自身通过 Draft PR → Ready → PR 合并流程合入 `main`。

## 实现与验证记录

- 更新 `AGENTS.md` 第 5 节：分支与 Draft PR 先行认领、已发布分支禁止 rebase/force-push、合入 `origin/main` 同步、小步提交与增量推送、共享热点文件最小增量规则、冲突解决责任、Ready 与仅 PR 自动合并流程、任务放弃/暂停清理规则。
- 更新 `.agent/tasks/README.md` 约定，明确 Draft PR 认领标志与禁止直接推送 `main`。
- 本次更新自身按新规则执行：任务分支 -> 认领提交 -> Draft PR #7 -> 小步 docs 提交 -> 状态 done -> Ready PR -> PR 合并。
- 纯文档流程更新，无代码改动；已执行 `git diff --check` 与 Markdown/命令检查。
