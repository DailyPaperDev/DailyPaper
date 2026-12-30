# 后端分层：公开来源采集与调度

`dailypaper-collector` 负责 Europe PMC、PubMed、bioRxiv、arXiv、Frontiers 与 MDPI 的配置、异步抓取、规范化去重、并编排写入 SQLite，并通过线程安全进度快照向前端推送实时状态。用户可见行为与前端接入见 [collection.md](../../features/collection.md)。

多出版社浏览器采集基础能力独立放在 `dailypaper-browser` 与 `dailypaper-api/src/browser.rs`，详见 [browser.md](browser.md)。Frontiers 与 MDPI 已通过 `BrowserPageFetcher`/`BrowserProvider` 接入手动与定时采集；Springer Nature、Elsevier、Wiley 尚未接入 provider。

## 配置与持久化

- 编译期内嵌 `config/collector.json` 默认配置；启动时确保写入数据目录 `config/collector.json` 并按 `version` 迁移：
  - `version < 2` 补齐默认 `sources.biorxiv`。
  - `version < 3` 从内嵌默认合并缺失的 `journals.extended` 与 `journalIssns`，保留用户 `keywords`、已有来源/期刊设置与未知字段。
  - `version < 4` 补齐默认 `sources.arxiv`/`sources.biorxiv` 与各自的 5 个默认分区；若来源对象已存在则只补缺失的 `categories`，保留其 `enabled`/`baseUrl`/未知字段。
  - `version < 5` 从内嵌默认合并缺失的 `journals.extended` 与 `journalIssns`（新增 96 本，使 extended 达到 181），保留用户已有来源、期刊清单覆盖项与未知字段；独立的 `collector-journals.json` / 分区选择文件不被改动。
  - `version < 6` 补齐 `sources.frontiers`/`sources.mdpi`：缺失来源复制内置 `baseUrl`/`journalUrls`/`maxPages` 与开关，已有来源只补缺失字段并保留用户覆盖项；独立期刊与分区选择文件不被改动。
  - 当前 `version = 6`，包含 `concurrency: 16`、`maxPerSource`、六个来源开关与 193 本追踪期刊（`core` 12 / `extended` 181）。
- `DAILYPAPER_COLLECTOR_CONFIG` 可指定自定义配置路径，`DAILYPAPER_COLLECTOR_EMAIL` 可选联系邮箱；私有配置/状态/暂存/期刊与 arXiv/bioRxiv 分区选择经 storage 相对路径 API 原子读写（`collector-state.json`、`collector-journals.json`、`collector-arxiv-categories.json`、`collector-biorxiv-categories.json` 等）。
- 校验来源、期刊分组（`core`/`extended`/`flagship`）、Asia/Shanghai 多时间点调度与抓取参数；期刊选择最多 200 本，拒绝未知期刊，去空白/去重。bioRxiv 与 arXiv 不按期刊筛选，论文 `journal` 分别固定为 `bioRxiv`/`arXiv`、`journal_group` 为 `extended`。Frontiers/MDPI 的 `SourceConfig.journalUrls` 提供“期刊名 → 列表页 URL”显式映射，支持相对 URL 按 `baseUrl` 解析并在发起请求前校验发布商允许域名；`maxPages` 规范化为 1–20（默认 2，内置 Frontiers 3 / MDPI 2）。
- arXiv 分区内置 8 个大类分组共 155 个官方分区；中文/英文可读名称由前端 `collectorCategories.ts` 映射，后端仍以官方 ID 收发和持久化。默认选择 `q-bio.GN`、`q-bio.QM`、`q-bio.BM`、`cs.LG`、`stat.ML`。保存分区时规范化空白/大小写并去重，要求 1–20 个合法分区，未知分区或超出上限返回错误；读取时优先使用 `collector-arxiv-categories.json`，无效/缺失时回退 `config/collector.json` 的 `sources.arxiv.categories`，再回退内置默认值。arXiv 不按期刊筛选，论文 `journal` 固定为 `arXiv`、`journal_group` 为 `extended`。
- bioRxiv 分区内置 27 个官方学科分区（单个 `all` 分组）；默认选择 `Bioinformatics`、`Genomics`、`Genetics`、`Molecular Biology`、`Cell Biology`。保存分区时规范化空白/大小写并去重，要求 1–27 个合法分区，未知分区返回错误；读取时优先使用 `collector-biorxiv-categories.json`，无效/缺失时回退 `config/collector.json` 的 `sources.biorxiv.categories`，再回退内置默认值。
- `CollectorConfig.concurrency` 默认 16（1–32），为各来源 provider 的并发 worker 上限；`maxPerSource` 默认 25（1–200）。`app.json` 中 `collector` 偏好由配置中心同步：启动时应用，`save_app_config` 调 `CollectorManager::apply_preferences` 写回 `config/collector.json`（保留 baseUrl/用户字段），同步失败则 IPC 返回错误且不提交配置中心。

## 时间范围与去重

- `CollectRange` 支持 `days`（最近 N 天，含 Asia/Shanghai 今日，1–3650）或 `since`/`until`（合法 `YYYY-MM-DD`、开始不晚于结束、最多 3650 天）；混用天数/日期、缺一端、越界或顺序错误返回 `CollectError::InvalidRange`。`CollectorManager::trigger_with_range` 在启动前校验解析，经 `CollectOptions.since/until` 透传给全部 provider；定时调度仍沿用配置 `windowDays`/`latestRun` 默认窗口。
- 采集启动前汇总 `collector-state.json`、`seen_keys` 与 `storage.existing_paper_keys()` 的规范化 DOI/标题去重键并传给各 provider；Europe PMC（含分批路径）、PubMed、bioRxiv、arXiv 与 Frontiers/MDPI 在候选构建/筛选阶段跳过已入库论文，直到凑满 `limit` 个新候选或范围耗尽。
- 分页兜底：Europe PMC 最多检索 50 页；PubMed 首页命中达到 limit 但已知论文跳过导致候选不足时追加 `retstart` 页，最多 20 页；bioRxiv 在按日期截断 limit 前跳过已知版本，并在多分区时按查询数均分最多 80 页；arXiv 每页 100 条、最多 10 页，按 `start` 翻页并在候选达到 limit 或 `totalResults` 耗尽时停止；Frontiers/MDPI 对每个已选目标按配置 `maxPages`（1–20）顺序翻页，遇到已访问 URL 循环、域外/未授权下一页、达到上限或聚合文章数达到 `totalItems` 即停止。`ProviderReport.skipped_known` 计入 `RunReport.deduplicated`，服务层 `deduplicate` 处理跨来源/同批重复，存储事务内 `paper_exists` 作为最终兜底。
- 预印本升级：`existing_paper_keys` 标记 `is_preprint`，仅属于预印本的 DOI/标题键视为可升级键，不作为最终重复键；期刊版本候选写入时 `apply_collection_batch` 通过别名/规范化标题查找已有预印本，以期刊版本更新标题/期刊/DOI/摘要/标签/链接/来源元数据并记录旧别名；预印本晚到或同版本重复则跳过。

## 抓取与并发编排

- HTTP 客户端经 `dailypaper-net::SharedClient` 跟随动态代理，设置超时、限速与瞬时失败重试（408/429/5xx 等）；限速器在互斥锁内只预留下一时间槽、锁外等待，避免持锁阻塞并发请求。每个启用来源各自使用独立客户端/限流器，避免上游互相阻塞。
- `service.rs` 解析采集窗口，在 Tokio 多线程 runtime 上通过 `JoinSet` 按 `KNOWN_SOURCES` 顺序并行调用 provider；provider 共用 `CollectorConfig.concurrency` 的并发上限。HTTP 来源各自持有独立客户端/限流器；Frontiers/MDPI 共享 `BrowserPageFetcher`，由 Tauri `BrowserPageBridge` 复用的 `BrowserRuntimeState.operation` 异步互斥锁保证隐藏 WebView 串行加载与提取，不会和并发 HTTP 来源叠加成多 WebView 抓取。
  - Europe PMC：长查询按期刊批次（每批 20 个 ISSN）拆分并用 `JoinSet` + `Semaphore` 限流，报告检索页/候选数。
  - PubMed：esearch/EFetch 分批并发（每批 150 个 PMID），支持 POST 表单与 GET 回退；XML 解析经 `tokio::task::spawn_blocking` 交给阻塞线程池并启用 DTD 解析，月份按字符前缀安全处理。
  - bioRxiv：`https://api.biorxiv.org/details/biorxiv/{since}/{until}/{cursor}` 每页 30 条，按 `messages[0].total` 分页、最多 80 页，`no posts found` 视为空；选部分分区时按分区逐个请求并只传一个 `category` 参数（空白转下划线并小写），全选 27 个时不传 `category` 获取全量；部分分区结果再按规范化 category（忽略大小写、空白、下划线与连字符差异）在本地过滤；随后按配置 `keywords` 对标题/摘要做不区分大小写匹配（匹配数计入 `rawHits`），按规范化 DOI 保留最高 `version`；`source_id` 为 DOI，`source_url` 带版本号，`extra` 保留 category/version/type/license/publishedDoi/jatsxml/server。
  - arXiv：`https://export.arxiv.org/api/query` 按用户分区构造 `(cat:a OR cat:b) AND submittedDate:[since0000 TO until2359]`，每页 100 条、最多 10 页，`sortBy=submittedDate` 降序；解析 Atom 条目的 ID/版本/标题/摘要/作者/发布日期/主分类/全部分类/PDF/DOI/comment/journalRef，按配置 `keywords` 过滤标题/摘要（匹配数计入 `rawHits`），按去版本小写 ID 去重并跳过已知论文；`source_id` 为去版本 ID，`source_url` 为 `https://arxiv.org/abs/{id}`，canonical DOI 为 `10.48550/arXiv.{base_id}`，`extra` 保留 doi/category/categories/version/pdfUrl/publishedDoi/comment/journalRef。空分区、无效日期、无效 Base URL、无效 XML 或非 Atom feed 返回明确来源错误。
- Frontiers / MDPI：`BrowserProvider` 仅遍历 `journalUrls` 中当前已选且被追踪的期刊，按目标顺序调用 `BrowserPageFetcher::fetch_page`（`PageMode::List`、配置 `maxPages`、`force_refresh=false`），映射标题/DOI/期刊/ISSN/日期/作者/摘要/关键词与 `extra`（publisher/journal/volume/issue/pages/articleType/language/pdfUrl）；按日期窗口、关键词与已知论文过滤，达到 `limit` 停止。单目标失败保留其他成功结果并记录首错；未注册浏览器运行时或 URL 不合法时在发起请求前返回明确来源错误。
- 文本清洗：`text.rs` 对反斜杠/Unicode 转义、HTML/XML 命名与数字实体、Unicode 代理对和多层嵌套实体做有界解码；`html_to_text` 在解码后保守剥离 HTML/JATS 标签，识别 `jats:` 等命名空间与块级边界，保留数学比较符和常见 LaTeX 命令。`build_candidate_inner` 统一清洗标题、摘要、作者、期刊、关键词/标签、来源 ID/ISSN 与 `extra` 中可读字符串，再执行摘要最小长度、去重键和标签规则，保证各来源最终候选无标签、实体或转义残留。
- 单个来源失败包装进来源报告，不阻断其他来源。`apply=false` 只返回报告；`apply=true` 组装 `CollectionBatch` 调用 `Storage::apply_collection_batch` 单事务写入 run、期刊、候选论文、关键词、`paper_sources` 与 meta。

## 进度、调度与 IPC

- `CollectionProgress` 维护线程安全进度快照（阶段 `starting`→`collecting`→`deduplicating`→`saving`→`done`/`failed`、百分比、消息、各来源 `pending`/`running`/`done`/`failed`）。provider 通过共享 `SourceProgressReporter` 上报页/批级进度；`update_source` 对百分比、命中数与候选数取单调最大值，避免并发来源回退。
- 每次变更通过 `ProgressListener` 通知；`CollectorManager` 在手动/定时触发时绑定监听器，Tauri 壳层向 WebView 发送 `collector-progress` 事件（含初始快照，运行结束且状态落盘后发送最终快照）；`get_collector_status` 作为查询/事件监听失败时的后备。
- `scheduler.rs` 按配置的多时间点（Asia/Shanghai）计算下一运行时刻；`CollectorManager` 维护单任务锁，防止手动与定时并发，记录上次运行、下一运行、最近报告与错误。
- 每次手动或定时采集开始前，`CollectorManager` 读取已保存的 arXiv 与 bioRxiv 分区选择并注入 `CollectOptions.arxiv_categories`/`CollectOptions.biorxiv_categories`；`collect_with_progress` 仅在配置已有对应来源时替换其 `categories`，不会意外启用未配置来源。Tauri `setup` 注册 `BrowserRuntimeState::from_env()` 后，应用初始化通过 `CollectorManager::set_browser_fetcher` 注入 `BrowserPageBridge`；`trigger`/`tick` 经 `collect_with_progress_and_browser` 传入该桥接器，未注册时 HTTP 来源正常、Frontiers/MDPI 报告“浏览器采集运行时未初始化”。
- IPC 模块 `collector.rs` 提供 `get_collector_status`、`update_collector_schedule`、`trigger_collect`（支持可选 `range` 与来源，来源含 `europepmc`/`pubmed`/`biorxiv`/`arxiv`/`frontiers`/`mdpi`）、`get_collector_journals`、`save_collector_journals`、`get_collector_arxiv_categories`、`save_collector_arxiv_categories`、`get_collector_biorxiv_categories`、`save_collector_biorxiv_categories`；运行中触发返回冲突状态，非法范围或非法分区在启动前返回安全错误。

## 测试入口

- `dailypaper-collector/tests/` 覆盖配置/状态/期刊/arXiv 与 bioRxiv 分区持久化及 version 迁移（含 v1/v2/v3/v4/v5 升级到当前 v6 时补齐 193 本期刊、ISSN 与 Frontiers/MDPI 默认来源）、规范化去重、文本转义/实体/HTML 双层清洗与各来源候选回归、HTTP 重试与本地 mock、六来源 provider（进度、并发上限、PubMed DTD、bioRxiv 分区逐区查询/本地过滤/关键词/版本、arXiv 分区查询/分页/元数据/错误响应、Frontiers/MDPI 字段映射/URL 校验/部分失败/已知论文/缺失运行时）、`CollectRange` 校验与透传、已知论文跳过/重叠范围去重、预印本升级、任务锁与 collector 事件转发；浏览器接入入口为 `tests/browser_provider.rs`，分区相关入口为 `tests/arxiv.rs`、`tests/arxiv_selection.rs`、`tests/biorxiv.rs` 与 `tests/biorxiv_selection.rs`，文本清洗入口为 `tests/text.rs`。
