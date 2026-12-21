# 论文采集与定时调度

## 来源与采集管线

公开来源为 Europe PMC 与 PubMed。采集结果经规范化、校验、去重后，直接事务写入 SQLite（论文、期刊、运行记录），不依赖静态论文语料或内容构建步骤。

### 并行与可靠性

- 两个来源并行执行；PubMed 多批次详情抓取也并行执行。
- 共享 `Fetcher` 以线程安全限速锁串行化限速请求开始时间，避免并发触发上游限流。
- 瞬时错误重试：HTTP 408、425、429、5xx 与网络错误按配置重试/退避；不要将超长查询直接拼成单个 GET URL。
- Fetcher 支持表单 URL 编码的 POST body 与 GET 回退。
- **Europe PMC**：长 ISSN 查询按期刊分组分批（每批有界，保持在边缘代理 URL 限制以下），并发获取各批并全局去重；部分批次失败不得丢失其他成功批次。
- **PubMed**：E-utilities 优先使用表单 POST，HTTP 错误时回退 GET；附带 `tool=DailyPaper` 与可选联系邮箱（`DAILYPAPER_COLLECTOR_EMAIL`）。
- 单来源失败必须隔离并上报来源错误，不得影响其他来源结果；重试不得重复加入已存在的归一化 DOI/标题候选。

### 规范化与去重

- `collector/normalize.py` 负责 DOI、标题、日期等归一化及稳定去重键。
- 摘要文本规范化：来源摘要（尤其 Europe PMC `abstractText`）可能含 JATS/HTML 标签与实体。`require_abstract` 先用 `html_to_text` 转成纯文本再检查最小长度：解码实体，移除真实 HTML/JATS 标签；`<h4>`/`<p>`/`<br>` 等块级标签转为词边界，`<sup>`/`<i>` 等内联标签不插入空格；`x<y and z>w`、`p<0.05`、`FPs + FNs` 等正文比较符保留。清洗后的摘要用于入库、标签/翻译/推荐。
- 启动时 `create_app` 调用 `store.repair_abstract_markup`，幂等清洗历史 `Paper.abstract` 与 `Paper.abstract_zh` 中残留的 HTML/JATS 标签与实体；只在文本实际变化时写回，不改译文时间/模型、评分、收藏、PDF 或 AI 字段。
- 候选与数据库论文按归一化 DOI/标题去重；已见键保存在本地采集状态中。
- 结果写入时创建/复用采集日期对应的 `Run`、`Journal` 与 `Paper` 记录，并通过 `sync_paper_keywords` 将每篇论文的 `tags` 同步写入规范化 `Keyword`/`PaperKeyword` 关联（同一事务、去除重复与空白），保持事务一致性；`collector/fileio.py` 为采集配置与状态提供同目录临时文件的原子 JSON 写入。

### 进度上报

- `collector/progress.py` 提供线程安全的 `CollectionProgress` 快照：阶段、百分比、消息、开始/更新时间与每来源状态（请求数、原始命中、新候选、错误等）。
- `GET /api/collect/status` 暴露运行状态、进度快照、来源状态、最近运行/错误和调度信息。
- 前端全局顶部横幅、首次引导页、推荐页空状态与设置页显示阶段、百分比、来源进度条和失败来源；单来源失败只显示对应错误。

## Rust 采集 crate（迁移中）

- `frontend/src-tauri/crates/dailypaper-collector/` 负责 Rust 版公开来源采集：`models` 定义 `CollectedPaper`/`PaperLink`/`TagRule`/`ProviderReport`，`text`/`normalize` 提供空白归一、HTML/JATS 标记清洗与实体解码、DOI/标题归一化、去重键、稳定 `pool-*` ID、日期解析、摘要最小长度和标签规则匹配，并与 Python 规范化行为保持一致（离线单测覆盖）。
- 每篇论文的来源元信息通过 `CollectedPaper::to_source_record(fetched_at)` 映射为 `PaperSourceRecord`，由 `dailypaper-storage` 的 `paper_sources` 表持久化（组合主键 `paper_id + source + source_id`，保存来源 URL、发表日期、期刊、ISSN、作者 JSON、关键词 JSON、扩展 JSON 与抓取时间）；支持同一论文多条来源记录，便于来源去重与溯源。
- `config.rs` 解析 `config/collector.json` 并规范化关键词/期刊/ISSN/标签规则/来源开关与超时、重试、退避、限速、每来源上限和摘要最小长度；`http.rs` 提供异步 `reqwest` `HttpFetcher`：全局限速串行化请求开始时间、408/425/429/5xx 与网络错误按配置重试退避、4xx 状态错误不重试、PubMed POST 表单失败时仅对 HTTP 状态错误回退 GET、错误只输出安全分类/状态码。
- `providers/` 实现 `EuropePmcProvider`（JSON 分页、结果合法性校验、按 ID 去重、长 ISSN 查询分批并发并按候选 ID 全局去重、部分批次失败保留其他批次并上报部分错误）与 `PubMedProvider`（ESearch JSON 取 PMID、EFetch XML 按 150 批量抓取、作者/关键词/ISSN/DOI/PMID/PMCID/日期解析、按 ISSN 解析已选期刊、证据不足记录直接丢弃）。两者均保留每篇论文的来源元信息（`source`、`source_id`、`source_url`、作者、ISSN、来源 ID 扩展字段）并映射为 `CollectedPaper`/`PaperSourceRecord`。默认离线单测使用本地 mock HTTP 服务，不访问真实网络。
- `service.rs`/`time.rs` 提供 Rust 采集编排：`resolve_window` 从显式参数、`latestRun` 与北京时间今日解析窗口并按 `windowDays` 回溯；`collect(config, storage, options)` 校验来源与窗口、按配置并发调用已启用 provider（单来源失败包装为 `ProviderReport.error` 而不影响其他来源）、合并本地 `existing_paper_keys` 与 `seen_keys` 做跨来源/既有数据去重、`apply=false` 时仅返回 dry-run 报告不写库，`apply=true` 时组装检查期刊计数与候选批次调用 `dailypaper-storage::apply_collection_batch` 事务入库，并返回与 Python 对齐的 `RunReport::as_dict` 字段；`RunReport` 保留新候选对象与来源报告供后续状态/进度/API 使用。
- `config_store.rs`/`state.rs` 通过 `dailypaper-storage` 的私有文件 API 读取 bundled 默认配置或用户 `config/collector.json`，`ensure_user_config` 首次复制默认值，`save_schedule_config` 只更新 `schedule.times/hour/enabled` 并保留其他配置与未知字段；状态文件 `collector-state.json`（`version`/`lastRunAt`/`runs`/`seenKeys`/`lastError`，最多保留 20 条运行摘要与 20000 个已见键）、期刊选择 `collector-journals.json` 与暂存 `collector/latest.json`（包含报告摘要与候选列表）均通过 storage 原子写入；损坏状态/期刊选择文件按缺失/`None` 回退。
- `collect()` 现同时写入暂存文件、合并 state 中的 `seenKeys` 去重、在 apply 后把新候选去重键并入 state，并记录 `lastRunAt`/`runs`/清空 `lastError`；`collect_with_progress` 额外发送来源开始/完成、去重/写入阶段与完成/失败进度。`progress.rs` 提供线程安全 `CollectionProgress`/`ProgressSnapshot`/`SourceProgress`（总体阶段、百分比、来源状态、原始命中、候选与错误）。
- `scheduler.rs` 按北京时间（UTC+8）计算多时间点最近到期槽位、下一次运行时间（`+08:00` ISO）与 `lastRunAt`/已触发槽位去重；`CollectorManager` 提供 `status`、`update_schedule`、带单任务锁的异步 `trigger`（已运行时返回安全冲突结果）、`tick` 定时检查（每槽位每天只触发一次）与 `spawn_scheduler` 30 秒轮询任务，并暴露最近报告、错误与进度；网络 I/O 不进入 CPU Rayon 线程池。
- `journal_selection.rs` 在配置的全部期刊与已保存选择间过滤未知项，保存时去除空白/重复并校验未知期刊与 200 个上限；`collector-state` 历史与状态通过 `history`/Manager 方法可读。Rust 采集 IPC 已暴露给 Tauri：`get_collector_status`、`get_collector_schedule`、`update_collector_schedule`、`trigger_collect`（校验来源并映射运行冲突错误）、`get_collector_journals`、`save_collector_journals`、`get_collector_history`，前端 `services/collector.ts` 在 Tauri 下改走 typed IPC、浏览器兼容模式继续走 `/api/collect/*`。

## 调度

- `config/collector.json` 提供公开采集默认值（关键词、期刊、窗口、限制、调度等）；首次 `serve` 复制到 `<data-dir>/config/collector.json`，用户本地修改不回写仓库。
- `schedule.times` 支持一个或多个每日采集时间（北京时间 `Asia/Shanghai`，`HH:MM`）：
  - 最多 12 个；空列表/非法时间被拒绝；重复值规范化去重。
  - 兼容旧的 `schedule.hour`；保存时写入用户本地配置并同步第一项到 `hour`。
- 调度器按最近已到达且尚未被 `lastRunAt` 满足的时间点触发，同一时间点每天只触发一次；多时间点互不重复；计算并暴露下一次运行时间。
- 设置页与 `/api/collect/schedule`（GET/POST）读取/保存时间与启用开关。
- 数据目录迁移进行中触发采集返回 409；采集运行中触发数据目录迁移也被拒绝。

## 期刊与状态

- `/api/collect/journals` GET/POST 读取与保存期刊范围；按 `core` / `extended` 分组返回可用期刊与已选列表；未知期刊/超过 200 本被拒绝。
- 采集历史：`GET /api/collect/history` 返回本地运行历史记录（`collector-state.json`）。
- 期刊选择保存在数据目录的 `collector-journals.json`，与仓库配置分离。

## CLI 采集

- `dailypaper collect --dry-run` / `--apply`；支持 `--source pubmed|europepmc`、`--since`、`--until`、`--collected-date`、`--limit`。
- `--apply` 直接将验证后的新候选写入 SQLite；不读取或写入论文内容文件。

## 功能 API

| 方法 | 路径 | 用途 |
| --- | --- | --- |
| GET | `/api/collect/status` | 采集运行状态、实时进度、来源状态与调度摘要 |
| POST | `/api/collect/run` | 手动触发采集（可选 `source`、`apply`）；迁移中返回 409 |
| GET/POST | `/api/collect/journals` | 读取/保存分组期刊选择 |
| GET/POST | `/api/collect/schedule` | 读取/保存多个每日采集时间与启用状态 |
| GET | `/api/collect/history` | 本地采集历史与最近运行时间 |

## 相关测试与验证

- `tests/test_collector.py`：来源适配、Europe PMC 分批、PubMed POST/GET 回退、重试、去重、进度与并行、摘要 HTML/JATS 清洗与启动修复。
- `tests/test_schedule_and_migration.py`：时间格式规范化、旧 `hour` 兼容、多槽触发去重、下次运行时间与配置持久化。
- `tests/test_onboarding_parallel.py`：并行进度快照与来源失败隔离。
- 真实网络可靠性检查：Europe PMC/PubMed 在长查询/瞬时错误下仍可返回候选；测试默认离线使用合成响应，不访问网络。
