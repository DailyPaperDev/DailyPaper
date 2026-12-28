---
id: DP-061
title: 为 bioRxiv 增加可选学科分区
status: done
priority: P1
area: collector
created: 2026-12-28
owner: dwpeng
branch: task/DP-060-062-collector-sources
claimed_at: 2026-12-28
---

# DP-061 为 bioRxiv 增加可选学科分区

## 目标

像 arXiv 一样为 bioRxiv 提供官方学科目录，让用户选择需要的学科分区后再采集，减少无关论文。

## 当前基线

- bioRxiv provider 只能按时间窗口抓取全量结果，没有分区目录、分区选择持久化或前端选择入口。
- 复用通用分区组件后，bioRxiv 与 arXiv 应具有一致的选择、保存与引导体验。

## 范围与验收标准

- 内置 27 个 bioRxiv 官方学科分区（单个 `all` 分组）；默认选择 `Bioinformatics`、`Genomics`、`Genetics`、`Molecular Biology`、`Cell Biology`，校验 1–27 个合法分区。
- 分区选择持久化到 `collector-biorxiv-categories.json`；读取优先保存值，其次配置 `sources.biorxiv.categories`，最后内置默认值；手动/定时采集前注入 `CollectOptions.biorxiv_categories`。
- 部分分区逐区请求（单个 `category` 参数，空白转下划线并小写），全选 27 个时不传 `category` 获取全量；本地按规范化分区名（忽略大小写、空白、下划线与连字符）过滤。
- 提供 `get_collector_biorxiv_categories` / `save_collector_biorxiv_categories` IPC；设置页与首次引导复用 `CollectorCategoryPicker`，未选分区时阻止采集。
- 保持关键词过滤、版本去重、已知论文跳过、分页上限与 80 页上限；关闭来源时保留已保存分区。
- 同步配置迁移、前后端索引、功能与架构文档，并补充离线测试。

## 实现记录

- 新增 `biorxiv_categories.rs`、`biorxiv_selection.rs`，并在 `providers/biorxiv.rs` 实现逐分区查询、全量请求、本地规范化过滤与分区候选构建。
- `config.rs`/`config_store.rs`/`state.rs`/`service.rs`/`scheduler.rs`/`lib.rs` 接入 bioRxiv 分区配置、v4 迁移与采集注入；`dailypaper-api` 与 Tauri 壳层新增 IPC。
- 前端复用 `CollectorCategoryPicker.vue` 提供 bioRxiv 分区选择，接入 `SettingsPage.vue`、`OnboardingPage.vue`、collector store、service、类型与中英文文案；设置页选择变更立即保存，引导页开始采集前保存。
- 补充 `tests/biorxiv.rs` 分区查询/过滤/错误用例、`tests/biorxiv_selection.rs` 持久化与边界用例，并更新 collator/config/manager/service、设置页、引导页与 CSS 测试。

## 验证结果

- 前端：`npm run typecheck`、`npm test`（81 文件 / 1165 项）、`npm run test:css`（8 文件 / 139 项）、`npm run build` 通过。
- Rust：`cargo fmt --all -- --check`、`cargo check --workspace --all-targets --offline`、`cargo clippy --workspace --all-targets --offline -- -D warnings`、`cargo test --workspace --offline -- --test-threads=1` 通过。
- 已合入最新 `origin/main` 并解决设置页与文档合并冲突，分区勾选遵循设置页即时保存规范。
- `git diff --check` 通过；工作位于任务分支 `task/DP-060-062-collector-sources`。

## 待确认项

无。
