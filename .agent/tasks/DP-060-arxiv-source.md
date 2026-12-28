---
id: DP-060
title: 新增 arXiv 公开来源与学科分区选择
status: done
priority: P1
area: collector
created: 2026-12-28
owner: dwpeng
branch: task/DP-060-062-collector-sources
claimed_at: 2026-12-28
---

# DP-060 新增 arXiv 公开来源与学科分区选择

## 目标

将 arXiv 作为公开论文采集源接入 DailyPaper，并允许用户按学科分区限制采集范围，避免直接抓取 arXiv 全量论文。

## 当前基线

- 采集器只支持 Europe PMC、PubMed 与 bioRxiv，缺少 arXiv Atom API provider。
- 没有 arXiv 官方分区目录、分区选择持久化、配置迁移与设置页/首次引导入口。

## 范围与验收标准

- 接入 `arxiv` 来源与 Atom API provider：按所选分区与时间范围构造查询，分页、排序、关键词过滤、版本归一化、已知论文跳过与候选数量限制完整生效。
- 内置 8 个大类、155 个官方分区；默认选择 `q-bio.GN`、`q-bio.QM`、`q-bio.BM`、`cs.LG`、`stat.ML`，保存时规范化并校验 1–20 个合法分区。
- 分区选择持久化到 `collector-arxiv-categories.json`；配置缺失时回退 `config/collector.json` 或内置默认值；手动/定时采集启动前读取并注入 `CollectOptions`。
- 提供 `get_collector_arxiv_categories` / `save_collector_arxiv_categories` IPC；设置页与首次引导显示分组分区选择器，未选分区时阻止采集。
- 结果规范 DOI 为 `10.48550/arXiv.{base_id}`，`journal=arXiv`、`journal_group=extended`，保留 category/categories/version/pdfUrl/publishedDoi/comment/journalRef 元信息。
- 更新配置、迁移、前后端索引、功能与架构文档，并补充离线测试。

## 实现记录

- 新增 `arxiv_categories.rs`、`arxiv_selection.rs` 与 `providers/arxiv.rs`；`config.rs`/`config_store.rs`/`state.rs`/`service.rs`/`scheduler.rs`/`lib.rs` 接入 arXiv 来源、v4 配置迁移、分区持久化与采集注入。
- `dailypaper-api` 与 Tauri 壳层新增 arXiv 分区 IPC；`config/collector.json` 默认启用 arXiv 并带 5 个默认分区。
- 前端新增通用 `CollectorCategoryPicker.vue`（`source` 支持 `arxiv`/`biorxiv`），接入 `SettingsPage.vue`、`OnboardingPage.vue`、collector store、service、类型与中英文文案；设置页选择变更立即保存，引导页开始采集前强制保存。
- 新增/更新 `tests/arxiv.rs`、`tests/arxiv_selection.rs`、`tests/config*.rs`、`tests/manager.rs`、`tests/service.rs`、`tests/components/collector-category-picker.test.ts` 等测试，并同步 README、collection/onboarding 功能文档、collector/runtime-config/storage/IPC/数据目录文档与前后端索引。

## 验证结果

- 前端：`npm run typecheck`、`npm test`（81 文件 / 1165 项）、`npm run test:css`（8 文件 / 139 项）、`npm run build` 通过。
- Rust：`cargo fmt --all -- --check`、`cargo check --workspace --all-targets --offline`、`cargo clippy --workspace --all-targets --offline -- -D warnings`、`cargo test --workspace --offline -- --test-threads=1` 通过。
- 已合入最新 `origin/main` 并解决设置页与文档合并冲突，分区勾选遵循设置页即时保存规范。
- `git diff --check` 通过；工作位于任务分支 `task/DP-060-062-collector-sources`。

## 待确认项

无。
