---
id: DP-068
title: 补充未收录期刊采集与 ISSN 修复
status: done
priority: P0
area: collection
created: 2026-12-29
owner: dwpeng
branch: task/DP-068-supplemental-journal-collection
claimed_at: 2026-12-29
---

# DP-068 补充未收录期刊采集与 ISSN 修复

## 目标

复核 193 本追踪期刊在 PubMed/Europe PMC 的收录情况，修复错误 ISSN，并为 PubMed/Europe PMC 未收录的期刊增加独立补充采集来源，避免这些期刊的论文长期漏采，同时不引入高频请求或重复入库。

## 当前基线

- 复核窗口为 2025-12-29 至 2026-12-29，来源覆盖 PubMed、Europe PMC、OpenAlex、Crossref 与 NLM Catalog。
- 11 本期刊存在 ISSN 配错或缺失；修复后 PubMed/Europe PMC 可恢复收录。
- 修正 ISSN 后仍有 32 本追踪期刊在 PubMed/Europe PMC 无收录；OpenAlex 按 `primary_location.source.issn` 可检索到这 32 本期刊的 DOI 与元信息，部分论文无摘要。
- 当前采集来源仅有 `europepmc`、`pubmed`、`biorxiv`、`arxiv`，配置版本为 5；论文池来源过滤与 API 来源校验也硬编码这四个来源。

## 范围与验收标准

- 修正 `config/collector.json` 中 11 本期刊的错误或缺失 ISSN，并增加 v5→v6 配置迁移，保留用户其它配置与未知字段。
- 新增 OpenAlex 补充采集来源，仅针对配置中的 32 本补充期刊按 ISSN 与日期窗口查询；查询遵守限速、分页和单来源上限，跳过已入库论文并生成稳定去重键。
- OpenAlex 摘要由 `abstract_inverted_index` 还原；缺失摘要时保留标题、DOI、日期、作者与来源链接，不伪造摘要，并保证关键词过滤与自动标签可用。
- 新来源同步接入来源枚举、服务调度、API 校验、论文池过滤、配置保存、设置页/引导页开关、来源显示名称与测试。
- 记录复核结果、ISSN 修复列表、32 本补充期刊清单及实现方式到长期文档与任务记录。
- 验证通过 Rust 与前端相关测试、静态检查、构建及 `git diff --check`。

## 计划修改的共享文件

- `config/collector.json`
- `src-tauri/crates/dailypaper-collector/`、`src-tauri/crates/dailypaper-api/`、`src-tauri/crates/dailypaper-core/`、`src-tauri/crates/dailypaper-storage/`
- `src/components/settings/sources.ts`、`src/stores/config.ts`、`src/domain/format.ts` 与相关测试
- `docs/features/collection.md`、`docs/architecture/backend/collector.md`、`docs/architecture/frontend/collection.md`
- `.agent/tasks/README.md`

## 实现记录

- 复核 193 本追踪期刊在 2025-12-29 至 2026-12-29 的 PubMed、Europe PMC、OpenAlex、Crossref 与 NLM Catalog 收录情况：修正 11 本期刊的错误或缺失 ISSN；修正后仍有 32 本在 PubMed/Europe PMC 无收录，纳入 `sources.openalex.journals`；`Biosystems Engineering` 与 `Precision Agriculture` 已由 Europe PMC 覆盖，不纳入补充名单。
- `config/collector.json` 升级为 v6；`config_store.rs` 增加 v5→v6 迁移，修复 11 本 ISSN、补齐 OpenAlex 来源与补充期刊清单，同时保留用户关键词、已有来源、调度、期刊设置与未知字段。
- 新增 `providers/openalex.rs`：按补充期刊 ISSN 批次查询日期窗口、`type:article` 与关键词；合并页被 `meta.count` 截断时，对首页未覆盖的期刊按其 ISSN 单独补查，避免高产期刊挤满 200 条导致低产期刊漏采；还原 `abstract_inverted_index`，允许缺失/短摘要，去重并跳过已入库论文，按期刊轮询取样后应用 `limit`。
- OpenAlex 已接入来源枚举、服务编排、调度与 Tauri 初始化、API 来源校验、论文池过滤、应用配置默认值、设置页/引导页来源开关与来源显示名称，并新增 provider、迁移、服务落库和论文池测试。
- 同步更新 README、采集/期刊指标/论文池/推荐/引导设置文档、前后端架构文档、后端索引与验证清单。

## 验证结果

- 真实数据校验：193 本期刊逐刊核对 PubMed/Europe PMC/OpenAlex/Crossref/NLM Catalog；以真实 OpenAlex 请求验证 ISSN/日期/类型/关键词过滤，并针对合并查询截断场景补充“按缺失期刊补查”回归测试。
- Rust：`cargo fmt --all -- --check`、清除代理后 `cargo check --workspace --all-targets --offline --locked`、`cargo clippy --workspace --all-targets --offline --locked -- -D warnings`、`cargo test --workspace --offline --locked -- --test-threads=1` 全部通过。
- 前端：`npm run typecheck`、`npm run build`、`npm run test:css`（140 项）、`npm test`（83 文件 / 1201 项）全部通过。
- 差异检查：`git diff --check` 通过。

## 待确认项

无。
