# 论文采集与定时调度

现有七类采集来源（Europe PMC、PubMed、bioRxiv、arXiv、OpenAlex、Frontiers、MDPI）的主采集能力位于 `src-tauri/crates/dailypaper-collector/`，配置/状态/暂存经 `dailypaper-storage` 私有文件持久化，采集结果在事务中写入 SQLite。多出版社 WebView 浏览器引擎位于 `src-tauri/crates/dailypaper-browser/` 与 `src-tauri/crates/dailypaper-api/src/browser.rs`，Frontiers 与 MDPI 已通过 `BrowserPageFetcher` 接入 Collector 的手动/定时采集管线、设置页/引导页来源开关与论文池。

## 来源与配置

- 支持 Europe PMC、PubMed、bioRxiv、arXiv、OpenAlex、Frontiers 与 MDPI 七类来源；默认配置内嵌 `config/collector.json`（workspace 下方路径由 collector crate 编译期内嵌），启动时确保复制到数据目录 `config/collector.json` 供本地修改（`version` 当前为 7，含 `concurrency: 16`、7 个来源开关与 193 本追踪期刊：core 12 / extended 181）。迁移保留用户 keywords、已有来源/期刊设置、显式选择与未知字段：`version < 2` 补齐 `sources.biorxiv`；`version < 3` 合并 2026-12-28 追加的 20 本 `journals.extended` 与 `journalIssns`；`version < 4` 补齐 `arxiv`/`biorxiv` 来源与各自 5 个默认分区（已有来源只补缺失分区）；`version < 5` 合并新增的 96 本扩展期刊及其 ISSN；`version < 7` 补齐/合并 `openalex`（32 本补充期刊）、`frontiers` 与 `mdpi`（`baseUrl`/`journalUrls`/`maxPages`），并修复 11 本期刊的错误或缺失 ISSN，兼容来自 DP-068 与 DP-069 的任一并行 v6 配置。`DAILYPAPER_COLLECTOR_CONFIG` 可指定自定义配置，`DAILYPAPER_COLLECTOR_EMAIL` 可选联系邮箱。
- 配置解析校验来源、期刊分组（`core`/`extended`/`flagship`）、调度时间（Asia/Shanghai，多时间点）与抓取参数；提供 `CollectorConfig::all_journals()`、各来源 base URL 读取（含 `biorxiv_base_url()`/`arxiv_base_url()`/`openalex_base_url()`）与期刊选择校验（最多 200 本、拒绝未知期刊、去空白/去重）。bioRxiv 与 arXiv 无期刊筛选语义：论文 `journal` 分别固定为 `bioRxiv`/`arXiv`、`journal_group` 为 `extended`，不依赖配置期刊列表。OpenAlex 仅查询 `sources.openalex.journals` 中仍处于追踪列表的期刊，论文按 ISSN 或期刊名映射回 `core`/`extended` 分组。Frontiers/MDPI 的 `journalUrls` 为“期刊名 → 列表页 URL”显式映射：仅处理当前被选中的已追踪期刊，支持相对 URL 按 `baseUrl` 解析，并在发起请求前按发布商允许域名校验；`maxPages` 规范化为 1–20（默认 2，内置 Frontiers 3 / MDPI 2），避免无界翻页。
- arXiv 分区来自内置官方目录：8 个大类分组共 155 个学科分区；默认选择 `q-bio.GN`、`q-bio.QM`、`q-bio.BM`、`cs.LG`、`stat.ML`，用户可保存 1–20 个合法分区，规范化大小写/空白并去重，未知分区或超出上限会被拒绝。
- bioRxiv 分区来自内置官方目录：27 个学科分区（单个 `all` 分组）；默认选择 `Bioinformatics`、`Genomics`、`Genetics`、`Molecular Biology`、`Cell Biology`，用户可保存 1–27 个合法分区，规范化大小写/空白并去重，未知分区会被拒绝。
- 状态/历史/去重键、arXiv/bioRxiv 分区选择与暂存写入数据目录私有文件（`collector-state.json`、`collector-journals.json`、`collector-arxiv-categories.json`、`collector-biorxiv-categories.json` 等），通过 storage 受控相对路径 API 原子写入。
- 论文池来源隔离：`Storage::list_pool_papers()` 仅返回存在 `europepmc`/`pubmed`/`biorxiv`/`arxiv`/`openalex`/`frontiers`/`mdpi` 来源的论文，或无 `paper_sources` 记录的兼容旧数据；仅由 Library 入库（如 `pdf`/`crossref` 来源）的论文不进入论文池/每日推荐。

## 采集管线

1. **HTTP**：`dailypaper-net::SharedClient` 保持的 `reqwest` 异步客户端自动跟随系统/环境代理开关实时重建，设置合理超时、限速、重试（408/429/5xx 等瞬时失败）；限速器在互斥锁内仅计算并预留下一请求时间槽，锁外等待，避免并发请求持锁休眠造成串行阻塞。Europe PMC 长查询按期刊/批次拆分，PubMed 使用 POST 表单并支持 GET 回退；bioRxiv 使用 `https://api.biorxiv.org/details/biorxiv/{since}/{until}/{cursor}`（每页 30 条，按 `messages[0].total` 分页，最多取最近 80 页，`no posts found` 视为空）；选部分分区时逐个分区请求并只传一个 `category` 参数（空白转下划线并小写），全选 27 个时不传 `category` 请求全量，部分分区结果再按规范化 category 在本地过滤；随后按配置 `keywords` 对标题/摘要做不区分大小写匹配（匹配记录计入 `rawHits`），按规范化 DOI 保留最高 `version`，`journal` 固定 `bioRxiv`、`journal_group=extended`，`source_id` 为 DOI，`source_url` 带版本号，`extra` 保留 category/version/type/license/publishedDoi/jatsxml/server。arXiv 调用 Atom API，按所选分区构造 `(cat:a OR cat:b) AND submittedDate:[since0000 TO until2359]`，每页 100 条、最多 10 页并按提交时间倒序；标题/摘要经关键词过滤后按去版本 ID 去重并跳过已入库论文，`journal=arXiv`/`journal_group=extended`，canonical DOI 为 `10.48550/arXiv.{base_id}`，`extra` 保留 category/categories/version/pdfUrl/publishedDoi/comment/journalRef。OpenAlex 使用 `https://api.openalex.org/works`，按补充期刊 ISSN、日期窗口、`type:article` 与全局关键词构造过滤条件，每批最多 100 个 ISSN、`per-page=200` 并按发表日期倒序；合并结果被截断时对首页未出现的补充期刊按其 ISSN 单独补查，避免高产期刊挤占低产期刊；解析 `abstract_inverted_index` 还原摘要，按规范化 DOI/标题去重并跳过已入库论文，再按期刊轮询取样以在单来源上限内兼顾各刊；缺失摘要时不伪造文本，仍保留标题、DOI、日期、作者、期刊与来源链接。每个启用来源各自使用独立 HTTP 客户端/限流器，避免不同上游互相阻塞。
2. **浏览器来源（Frontiers / MDPI）**：`BrowserProvider` 只通过不依赖 Tauri 的 `BrowserPageFetcher` 获取页面；Tauri 侧 `BrowserPageBridge` 复用同一个 `BrowserRuntimeState` 调用隐藏 WebView。Provider 仅遍历 `journalUrls` 中当前已选中的追踪期刊，按目标顺序请求列表页并按 `maxPages` 自动翻页；每页继续执行发布商/URL 校验、缓存、域名最小间隔与抖动、挑战冷却及 `totalItems`/循环/上限停止条件。结果映射为候选元数据（标题、DOI、期刊、ISSN、日期、作者、摘要、关键词，以及 `extra` 中的 publisher/journal/volume/issue/pages/articleType/language/pdfUrl），再按日期窗口、关键词、已知论文与候选上限过滤；单目标失败保留其他成功结果，缺浏览器运行时仅报告该来源失败。虽然各来源任务并发启动，但浏览器运行时全局异步互斥锁保证 WebView 页面加载与提取始终串行，不会突发并发抓取。
3. **规范化**：标题、摘要、作者、期刊、关键词与来源可读元信息统一解码反斜杠/Unicode/HTML 实体并保守剥离 HTML/JATS 标签，再折叠空白；保留数学比较符与常见 LaTeX 命令。随后生成 DOI/标题规范化去重键、解析日期、执行摘要最小长度、稳定 `pool-*` ID 与标签规则匹配。
4. **多线程并发编排**：`service.rs` 解析窗口（显式参数、`latestRun`、北京时间今日与 `windowDays` 回溯），在 Tokio 多线程 runtime 上经 `JoinSet` 为每个已启用来源创建独立 provider（HTTP 来源使用独立 `HttpFetcher`，浏览器来源共享 `BrowserPageFetcher`）并发调用（按 `KNOWN_SOURCE_IDS` 顺序收集报告）；provider 共用配置中心驱动的并发上限 `CollectorConfig.concurrency`（默认 16，校验/规范化为 1–32，旧配置缺省回退 16）：Europe PMC 长查询使用 `JoinSet` + `Semaphore` 最多 `concurrency` 个分批 worker（每批 20 个 ISSN），PubMed EFetch 使用最多 `concurrency` 个分批 worker（每批 150 个 PMID），XML 解析通过 `tokio::task::spawn_blocking` 交给阻塞线程池并启用 DTD 解析以兼容真实 PubMed `<!DOCTYPE PubmedArticleSet ...>` 响应，月份解析按字符前缀安全处理；bioRxiv 多页抓取使用最多 `concurrency` 个并发 worker；arXiv 在所选分区内顺序翻页直至凑满候选、耗尽结果或达到 10 页上限；OpenAlex 按 ISSN 批次顺序查询（当前 32 本补充期刊合并为一次请求；若被截断则仅对首页未覆盖期刊补查），按配置限速并在本地轮询取样；Frontiers/MDPI 的单 WebView 导航由运行时互斥锁串行化且受 `maxPages` 上限约束。单个来源失败包装进来源报告，不阻断其他来源；合并本地已存在键与本次 `seen_keys` 跨来源/既有数据去重；已知去重键同时传入各 provider 用于分页/筛选阶段跳过已入库论文（见 DP-033）。上游限速仍按配置 `rateLimitSeconds` 与发布商策略执行。
5. **dry-run / 事务写入**：`apply=false` 只返回报告不写库；`apply=true` 组装检查期刊计数与 `CollectionBatch` 调用 `Storage::apply_collection_batch` 在单事务写入 run/期刊/论文/关键词关联/来源元信息/meta，并返回新候选与来源状态。`paper_sources` 保存每篇论文公开来源元信息。
6. **实时进度**：`CollectionProgress` 维护线程安全进度快照（阶段 `starting`→`collecting`→`deduplicating`→`saving`→`done`/`failed`、百分比、消息与各来源 `pending`/`running`/`done`/`failed` 状态）。provider 通过共享 `SourceProgressReporter` 上报来源进度：Europe PMC 按页报告检索页/候选数，分批并发时按完成批次累计；PubMed 报告 esearch 命中、单批/多批摘要获取进度与候选数；bioRxiv 报告分页获取进度与筛选候选数；arXiv 报告检索分区数、页数与筛选候选数；OpenAlex 报告补充期刊批次数、低产期刊补查进度与筛选候选数；Frontiers/MDPI 报告目标期刊与筛选进度；`update_source` 对百分比、命中数与候选数取单调最大值，避免并发来源回退。每次变更通过 `ProgressListener` 回调通知；`CollectorManager` 在手动/定时触发时绑定监听器，由 Tauri 壳层向 WebView 发送 `collector-progress` 事件（含初始快照；运行结束、`running=false` 与报告/状态落盘后发送最终快照）；`get_collector_status` 仍返回最新快照作为状态查询/轮询后备。

## 定时调度与手动触发

- `scheduler.rs` 按配置的多时间点（Asia/Shanghai）计算下一个运行时刻；`CollectorManager` 维护单任务锁，防止手动与定时并发采集，记录上次运行时间、下一运行时间、最近报告/错误。
- Tauri 启动后注册后台调度轮询；IPC 命令：`get_collector_status`、`update_collector_schedule`、`trigger_collect`、`get_collector_journals`、`save_collector_journals`、`get_collector_arxiv_categories`、`save_collector_arxiv_categories`、`get_collector_biorxiv_categories`、`save_collector_biorxiv_categories`。`trigger_collect(apply, source, range)` 支持指定来源（七类来源均可）与时间范围，运行中返回冲突/运行状态；设置页/引导显示实时进度与失败来源错误。`CollectorManager` 启动时注入 `BrowserPageBridge`，浏览器来源与 IPC 探测共享运行时状态。每次手动或定时采集开始前都会读取已保存的 arXiv/bioRxiv 分区选择并注入对应来源；关闭来源时保留已保存分区。
- 采集状态与前端 stores 以 `collector-progress` 事件驱动实时更新：`collector` store 在触发/刷新前确保已注册 `listen` 监听；收到运行中快照立即更新 `running`/`progress`，收到结束快照后去抖调用 `get_collector_status` 刷新最终报告并检查更新。仅当事件监听注册失败或运行状态无法从事件恢复时才回退到 800ms 状态轮询。`trigger` 返回是否成功启动（运行中/启动失败返回 `false`），引导页在启动失败时回滚“已开始采集”状态，避免停留错误的完成态。采集运行中若执行路径迁移会被拒绝（由 API 状态检查）。

## DP-031：采集配置中心联动

- `CollectorConfig` 新增 `concurrency`（默认 16，clamp 1–32）与 `maxPerSource`（clamp 1–200）；各来源 provider 改用 `self.config.concurrency` 与来源级 `maxPerSource`。
- `app.json` 中 `collector` 偏好包含来源开关、并发、来源篇数与调度时间；`CollectorManager` 在启动时应用到采集配置；`save_app_config` 调用 `CollectorManager::apply_preferences` 同步内存配置并持久化写回 `config/collector.json`（保留来源 baseUrl 及其他配置字段）。`CollectorManager::apply_preferences` 失败时 IPC 返回错误且配置中心不提交。

## DP-033：指定时间范围采集与去重

- **时间范围输入**：`CollectRange` 支持 `days`（最近 N 天，含 Asia/Shanghai 今日，1–3650）或 `since`/`until`（有效 `YYYY-MM-DD`，开始不晚于结束，最多 3650 天）；`CollectorManager::trigger_with_range` 同步校验并解析后通过 `CollectOptions.since/until` 传给全部来源，非法输入在启动任务前返回错误。定时调度仍沿用配置 `windowDays`/`latestRun` 默认窗口。
- **避免重复获取**：采集前统一汇总数据库已有论文与 `collector-state.json`/`seen_keys` 的规范化 DOI 与标题键并传入 provider。Europe PMC 在普通分页（最多 50 页）与分批查询中跳过已知论文继续检索；PubMed 跳过已知候选，当首页命中数达到 limit 且候选仍不足时通过 `retstart` 继续翻页（最多 20 页）；bioRxiv 在按日期排序截断 limit 之前跳过已知版本；arXiv 每页 100 条、最多 10 页并跳过已入库论文；OpenAlex 每批最多 100 个 ISSN、固定 `per-page=200`，截断后按缺失期刊补查并本地轮询取样；Frontiers/MDPI 逐目标按 `maxPages` 翻页并跳过已知论文。服务层仍执行跨来源 `deduplicate`，`RunReport.deduplicated` 同时计入 provider 跳过的已知数量与同批/跨来源重复，存储事务内 `paper_exists` 最终兜底，因此重叠范围、重复范围、跨来源与重新执行都不会重复入库。
- **IPC 与前端**：`trigger_collect` 新增可选 `range`（`{ days }` 或 `{ since, until }`）；设置页“论文采集”新增“采集范围”卡片与共享 `CollectRangePicker`，首次引导第 5 步同样提供范围选择（默认最近 30 天）。支持快捷 7/30/90/180 天、自定义最近天数、自定义起止日期、实时范围与天数预览、错误提示及“已入库论文会自动跳过”说明；中英文与浅/深色/引导窗口样式一致。

## DP-060：arXiv 来源与学科分区选择

- 新增 `arxiv` 公开来源与 Atom API provider；默认启用并带 5 个分区，查询限定在用户选择的学科分区与采集时间窗口内，避免对 arXiv 全量抓取。
- 后端提供 8 组 155 个官方分区目录、默认值、1–20 个选择边界与校验；选择持久化到 `collector-arxiv-categories.json`，每次手动/定时采集触发前读取并注入 `CollectOptions.arxiv_categories`。
- arXiv 结果仍经过全局关键词过滤、版本归一化、已知论文跳过、10 页上限与候选数量限制；规范 DOI 为 `10.48550/arXiv.{base_id}`，来源元信息与预印本升级沿用现有流程。
- 设置页与首次引导在启用 arXiv 时显示分组分区选择器；设置页选择变更立即保存，引导页在开始采集前保存，未选择任何分区时阻止采集并提示；关闭 arXiv 来源后保留已保存分区。

## DP-061：bioRxiv 来源与学科分区选择

- 复用 `CollectorCategoryPicker` 为 bioRxiv 提供 27 个官方学科分区（单个 `all` 分组）选择；默认选择 `Bioinformatics`、`Genomics`、`Genetics`、`Molecular Biology`、`Cell Biology`，支持多选且最多 27 个，已选项可再次点击取消（含最后一个），取消到空时提示错误并阻止采集，支持恢复默认。
- 选择持久化到 `collector-biorxiv-categories.json`，读取优先保存值、其次配置 `sources.biorxiv.categories`、最后内置默认值；每次手动/定时采集开始前注入 `CollectOptions.biorxiv_categories`，不意外启用未配置来源。
- 采集时部分分区逐区请求（单个 `category` 参数）并在本地按规范化分区名过滤，全选 27 个时不传 `category` 请求全量；结果继续经过关键词过滤、版本去重、已知论文跳过、分页上限与候选数量限制。
- 设置页与首次引导在启用 bioRxiv 时显示同款分区选择器；设置页选择变更立即保存，引导页在开始采集前保存，未选择分区时阻止采集并提示；关闭 bioRxiv 来源后保留已保存分区。

## DP-062：采集论文文本转义清洗

- `text.rs` 统一有界解码反斜杠转义（`\n`/`\r`/`\t`/引号/斜杠/`\uXXXX`/`\u{...}`/`\xXX`）、Unicode 代理对、常见 HTML/XML 命名与数字实体以及多层实体嵌套；`html_to_text` 在解码后保守剥离 HTML/JATS 标签并支持 `jats:` 等命名空间块级边界，保留 `x < y`、`p < 0.05` 与常见 LaTeX 命令。
- 各来源共用的 `build_candidate_inner` 统一清洗标题、摘要、作者、期刊、关键词/标签、来源 ID/ISSN 以及 `extra` 中可读字符串；来源解析、关键词过滤和去重均使用同一清洗结果，最终候选不再残留 `\n`、`&amp;`、`&#39;`、双重编码标签或 HTML 标签。

## DP-063：专业预设、可读分区名与期刊库扩展

- 内置专业预设覆盖生命科学、物理学、数学、计算机与人工智能、化学、工程、经济与金融 7 个方向，共 31 组；包含植物科学、动物与生态、力学、电磁与光学、凝聚态、天体物理、机器学习、计算机视觉、自然语言处理、机器人等细分方向。预设只组合当前可用的已追踪期刊与官方 arXiv/bioRxiv 分区 ID，应用后仍可逐项勾选或取消；后续手动修改期刊或分区会清空预设选中态。
- 设置页与首次引导第 4 步共用同一扁平多选预设选择：外层不套背景卡片、页签无边框且固定在顶部，仅下方预设网格在内容超出时滚动，预设项放大并居中显示期刊/arXiv/bioRxiv 数量；支持跨方向多选与再次点击取消，按所选预设并集去重更新期刊与分区选择。设置页对非空项立即保存，打开时若当前选择完全匹配单一预设会高亮该项，手动调整后清空预设选中态；引导页只改内存选择，第 5 步展示按预设选中的期刊与分区并允许手动搜索添加/取消，继续沿用显式保存/开始采集流程。
- 首次引导确认采集范围时期刊不再区分核心/扩展，期刊、arXiv 与 bioRxiv 列表使用相同三列网格列宽并共用一个外层滚动条，不保留各列表内部滚动容器。
- arXiv 的 8 个学科大类与 155 个分区、bioRxiv 的 27 个分区均提供中英文直白名称；界面主文本显示可读名称，原始官方 ID 保留在 `title` 与查询/持久化数据中。期刊与分区选择器均支持搜索、仅看已选、分组计数、折叠与空态提示；arXiv/bioRxiv 保留 20/27 上限与恢复默认，已选项再次点击可取消（含最后一个），为空时提示并阻止采集，保存接口仍要求至少 1 个分区。设置页期刊卡片显式展示当前期刊总数（193 本）。

## DP-068：未收录期刊复核与 OpenAlex 补充采集

- **复核范围与结论**：对 193 本追踪期刊核验 2025-12-29 至 2026-12-29 的 PubMed、Europe PMC、OpenAlex、Crossref 与 NLM Catalog 收录情况。发现 11 本期刊 ISSN 配错或缺失，修复后 PubMed/Europe PMC 可正常检索；修正后仍有 32 本期刊在 PubMed/Europe PMC 无收录，改由 OpenAlex 补充采集。`Biosystems Engineering` 与 `Precision Agriculture` 已由 Europe PMC 覆盖，不纳入补充名单。
- **ISSN 修复**（`config/collector.json` 与 `version < 7` 迁移同步执行）：

| 期刊 | 修复后 ISSN |
| --- | --- |
| Nature Neuroscience | 1097-6256, 1546-1726 |
| Nature Immunology | 1529-2908, 1529-2916 |
| Nature Plants | 2055-026X, 2055-0278 |
| Nature Protocols | 1750-2799, 1754-2189 |
| Immunity | 1074-7613, 1097-4180 |
| Neuron | 0896-6273, 1097-4199 |
| Plant Cell | 1040-4651, 1532-298X |
| Annual Review of Genetics | 0066-4197, 1545-2948 |
| Annual Review of Genomics and Human Genetics | 1527-8204, 1545-293X |
| Nature Structural & Molecular Biology | 1545-9993, 1545-9985 |
| Science Signaling | 1937-9145, 1945-0877 |

- **32 本 OpenAlex 补充期刊**（`sources.openalex.journals`，后端同时按追踪列表过滤）：
  - 农业、机器人与遥感：Artificial Intelligence in Agriculture、Information Processing in Agriculture、The Plant Phenome Journal、Journal of Field Robotics、Robotics and Autonomous Systems、Robotics、ISPRS Journal of Photogrammetry and Remote Sensing。
  - 物理与天文：Physical Review D、Reviews of Modern Physics、New Journal of Physics、Classical and Quantum Gravity、The Astrophysical Journal、Physics Reports、Plasma Physics and Controlled Fusion、Physics of Plasmas。
  - 数学：Annals of Mathematics、Journal of the American Mathematical Society、Inventiones Mathematicae、Duke Mathematical Journal、Journal of Differential Geometry、Journal of Algebra、Journal of Number Theory、SIAM Journal on Numerical Analysis、Annals of Probability。
  - 计算机与人工智能：Journal of Artificial Intelligence Research、ACM Transactions on Graphics、ACM Computing Surveys、IEEE Transactions on Software Engineering。
  - 经济与金融：The Journal of Finance、Review of Financial Studies、Journal of Financial Economics、Management Science。
- **实现方式**：OpenAlex 通过 ISSN 批量过滤覆盖多本补充期刊，避免维护 32 套 RSS 或爬虫；合并查询被单页上限截断时，对首页未出现的补充期刊按 ISSN 单独补查，再按期刊轮询取样，避免高产期刊挤占低产期刊名额。查询遵守日期窗口、全局关键词、限速与单来源篇数上限，跳过已入库论文并生成规范化 DOI/标题去重键。摘要由 `abstract_inverted_index` 还原；缺失摘要时保留元信息（不伪造摘要），短摘要也原样保留。新来源已接入配置迁移、服务调度、API 来源校验、论文池过滤、设置页/引导页开关与显示名称。

## DP-069：Tauri WebView 多出版社浏览器采集与 Collector 接入

- 新增 `dailypaper-browser` 领域 crate 与 `dailypaper-api` 隐藏 WebView 适配层，为 Springer Nature、MDPI、Wiley、Frontiers 等需要真实页面渲染的出版社提供统一采集基础；Frontiers 与 MDPI 已接入 Collector，Springer Nature、Wiley 等后续扩展；Elsevier/ScienceDirect 因 `robots.txt` 对通用 User-agent 设置 `Disallow: /`，默认明确返回策略拒绝并提示改用官方 API/TDM，不自动访问。
- 页面在独立隐藏 `WebviewWindow` 中使用真实 WebView 默认引擎、User-Agent、JavaScript/TLS 能力与 1280×900 桌面视口加载；窗口使用临时 profile、禁止新窗口/下载/权限请求、仅允许当前发布商域名导航，且未授予 Tauri IPC 权限。实现不伪造指纹、不轮换代理、不自动求解 CAPTCHA，也不绕过登录或付费墙。
- 同一进程内请求通过异步互斥锁串行化；按域名合并 `www.`/主域计数，使用发布商最小间隔 + 随机抖动、瞬时失败指数退避、挑战冷却和 TTL/容量受限缓存（`browser/cache.json`，私有权限与原子写入）。命中缓存不发起页面请求；处于冷却期直接返回等待秒数，单次 IPC 不做隐式重试。
- 支持 `article`/`list`/`journal` 三种模式提取通用 `citation_*`/JSON-LD/canonical 元数据与文章链接；Frontiers 与 MDPI 额外解析 Nuxt 载荷，其中 Frontiers 列表页支持深层 `articles` 数组与 `homeComponents[*].$props.items` 中的文章项，并过滤 research-topic 等非文章条目，同时提取 `articleId`、规范化发布日期（回退 `acceptedDate`/`recentDate`）、作者、摘要、期刊/ISSN、`articleType`、卷号、语言、PDF URL 与 `currentJournal` 信息；MDPI 解析 `__NUXT_DATA__` 的期刊首页 `latest`/`highlyAccessed`/`featured` 分区、搜索页 `articles`+`count`、`id`、规范化 `pubdate`、字符串/对象作者、`keywords`/`taxonomyConcepts`、语言、`contentType`、`pdfExists`（为否则不生成 PDF 链接）、`journal.totalArticles` 总数回退与 `journal-base-*`/`journal-header-simple-*` 期刊信息，按 DOI/URL/标题去重并返回 `totalItems`；Springer Nature 与 Wiley 支持通用元数据及文章链接/DOI 提取。Cloudflare、CAPTCHA、登录和要求限流的页面会被识别为受保护/不可自动访问页面并进入冷却。
- 提取结果已覆盖 collector 候选输入所需的 `title`/`doi`/`journal`/`published`/`abstract`/`sourceId`/`authors`/`issn`/`keywords`，并提供可映射到 `sourceUrl` 与 `extra` 的 `url`/`volume`/`issue`/`pages`/`articleType`/`language`/`pdfUrl`；领域 crate 不直接依赖 `dailypaper-collector`，已由 Collector 的 `BrowserProvider` 完成字段映射、日期/关键词过滤与已知论文跳过。
- 列表模式支持标准 `<link rel="next">` 自动翻页：`browser_extract_page` 新增可选 `maxPages`（默认 1，允许 1–20），显式设置大于 1 时顺序跟随经过域名/授权校验且未访问过的下一页；无标准链接时，对 MDPI `/search` 的 `More Articles`、`/most-recent` 的 `See All Most Recent Articles` 与 Frontiers `/articles` 的 `See All`/`Next` 做受控续页回退，所有回退链接仍校验域名/授权与当前页。检测循环、域外下一页、达到上限或聚合文章数达到正数 `totalItems` 即停止，达到上限时保留 `nextPageUrl`。每页独立走缓存、最小间隔+抖动、冷却、挑战检测与策略校验，不并发、不绕过限速；成功抓取的页先写入单页缓存，后续页失败会更新冷却并返回错误。
- 浏览器访问默认强制执行发布商静态策略；仅当启动前显式设置 `DAILYPAPER_BROWSER_ROBOTS=off` 且目标 URL 精确主机名在逗号分隔的 `DAILYPAPER_BROWSER_AUTHORIZED_HOSTS` 白名单内时，才允许对 `PolicyDenied` 条目做受控覆盖。覆盖同样作用于导航重定向、最终 URL、缓存复验与链接提取，仍保留全部限速、抖动、退避、缓存、挑战冷却与超时；非法配置按 fail closed 回退到强制模式。
- Collector 接入：`dailypaper-collector` 新增 `BrowserPageFetcher` 与 `BrowserProvider`，Tauri 侧 `BrowserPageBridge` 复用同一个 `BrowserRuntimeState`；Frontiers/MDPI 已进入 `KNOWN_SOURCES`、手动/定时采集、进度报告、设置页/引导页来源开关与论文池来源白名单。配置升级到 `version = 7`，`SourceConfig` 新增 `journalUrls`（当前选中追踪期刊的列表页映射，支持相对 URL）与 `maxPages`（1–20）；配置中心同步或保存缺失来源时从内置默认补齐，不会丢失期刊 URL 或翻页上限。
- 运行保护：Provider 只遍历已选追踪期刊，逐目标顺序调用浏览器运行时；WebView 操作由全局异步互斥锁串行化，单目标失败保留其他成功结果并记录错误；每页继续受 `maxPages`、`totalItems`、已访问 URL 循环检测、发布商域名/授权校验、最小间隔+抖动、挑战冷却和磁盘缓存约束，不会并发加载多个页面或无限翻页。`get_browser_publishers` 与 `browser_extract_page` 保留用于探测；当前没有独立探测页面 UI，其他发布商按策略复核后再接入。
