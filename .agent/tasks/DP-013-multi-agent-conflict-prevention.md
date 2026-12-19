---
id: DP-013
title: 多人协作防冲突与 PR 流程规范
status: in_progress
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

- [ ] `AGENTS.md` 第 5 节明确“分支 + Draft PR 先行”的认领成功标志与命令。
- [ ] 明确小步提交拆分原则、提交信息格式、频繁推送与禁止强制推送规则。
- [ ] 明确共享文件/共享文档/数据库与 API 的防冲突约束，以及跨 PR 遇冲突时的处理顺序。
- [ ] 明确完成、Ready、PR 自动合并、任务放弃/暂停和本地 `main` 同步流程。
- [ ] 本次规范更新自身通过 Draft PR → Ready → PR 合并流程合入 `main`。
