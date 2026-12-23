---
id: DP-034
title: 准备并发布 v0.4.1
status: in_progress
priority: P1
area: release
created: 2026-12-23
dependencies:
  - DP-029
  - DP-031
  - DP-032
  - DP-033
owner: dwpeng
branch: task/DP-034-release-v0.4.1
claimed_at: 2026-12-23
---

# DP-034 准备并发布 v0.4.1

## 目标

汇总 DP-031/DP-032/DP-033 的更新日志，将桌面应用版本号统一提升至 `0.4.1`，通过 PR 合并到 `main` 后推送 `v0.4.1` 标签触发发布工作流。

## 范围

1. 更新 `src/domain/changelog.ts` 与中英文 `changelog.v041` 文案，记录 v0.4.1 新增与改进；隐藏空的未发布条目。
2. 同步版本号：`package.json`、`package-lock.json`、`src-tauri/tauri.conf.json`、workspace 与各 crate `Cargo.toml`/`Cargo.lock`，并同步相关示例文档。
3. 运行前端/后端验证后合并 PR，推送 `v0.4.1` 标签并确认发布工作流启动。

## 验收标准

- [ ] 更新日志包含 v0.4.1 中英文条目且设置页正常展示。
- [ ] 所有版本号一致为 `0.4.1`，`latest.json` 端点不变。
- [ ] CI 构建/测试通过，PR 合并后 `v0.4.1` 标签触发 Release 工作流。

## 实现记录

（待实现后补充）

## 验证记录

（待实现后补充）
