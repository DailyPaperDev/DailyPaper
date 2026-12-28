# 论文采集与定时调度

采集能力全部位于 `src-tauri/crates/dailypaper-collector/`，配置/状态/暂存经 `dailypaper-storage` 私有文件持久化，采集结果在事务中写入 SQLite。

## 来源与配置

- 支持 Europe PMC、PubMed 与 bioRxiv 公开来源；默认配置内嵌 `config/collector.json`（workspace 下方路径由 collector crate 编译期内嵌），启动时确保复制到数据目录 `config/collector.json` 供本地修改（`version` 当前为 3，含 `concurrency: 16` 与 97 本追踪期刊：core 12 / extended 85）；旧 `version < 2` 配置在启动/加载时补齐默认 `sources.biorxiv`；旧 `version < 3` 配置还会从内嵌默认合并缺失的 `journals.extended` 新刊名和 `journalIssns`（2026-12-28 追加的 20 本），保留用户 keywords、已有来源/期刊设置与未知字段。`DAILYPAPER_COLLECTOR_CONFIG` 可指定自定义配置，`DAILYPAPER_COLLECTOR_EMAIL` 可选联系邮箱。
- 配置解析校验来源、期刊分组（`core`/`extended`/`flagship`）、调度时间（Asia/Shanghai，多时间点）与抓取参数；提供 `CollectorConfig::all_journals()`、各来源 base URL 读取（含 `biorxiv_base_url()`）与期刊选择校验（最多 200 本、拒绝未知期刊、去空白/去重）。bioRxiv 无期刊筛选语义：其论文 `journal` 固定为 `bioRxiv`、`journal_group` 为 `extended`，不依赖配置期刊列表。
- 状态/历史/去重键与暂存写入数据目录私有文件（`collector-state.json`、`collector-journals.json` 等），通过 storage 受控相对路径 API 原子写入。
- 论文池来源隔离：`Storage::list_pool_papers()` 仅返回存在 `europepmc`/`pubmed`/`biorxiv` 来源的论文，或无 `paper_sources` 记录的兼容旧数据；仅由 Library 入库（如 `pdf`/`crossref` 来源）的论文不进入论文池/每日推荐。

## 采集管线

1. **HTTP**：`dailypaper-net::SharedClient` 保持的 `reqwest` 异步客户端自动跟随系统/环境代理开关实时重建，设置合理超时、限速、重试（408/429/5xx 等瞬时失败）；限速器在互斥锁内仅计算并预留下一请求时间槽，锁外等待，避免并发请求持锁休眠造成串行阻塞。Europe PMC 长查询按期刊/批次拆分，PubMed 使用 POST 表单并支持 GET 回退；bioRxiv 使用 `https://api.biorxiv.org/details/biorxiv/{since}/{until}/{cursor}`（每页 30 条，按 `messages[0].total` 分页，最多取最近 80 页，`no posts found` 视为空），在本地按配置 `keywords` 对标题/摘要做不区分大小写匹配（匹配记录计入 `rawHits`），按规范化 DOI 保留最高 `version`，`journal` 固定 `bioRxiv`、`journal_group=extended`，`source_id` 为 DOI，`source_url` 带版本号，`extra` 保留 category/version/type/license/publishedDoi/jatsxml/server。每个启用来源各自使用独立 HTTP 客户端/限流器，避免不同上游互相阻塞。
2. **规范化**：标题空白折叠、HTML/JATS 标记清理与实体解码、DOI/标题规范化去重键、日期解析、摘要最小长度、稳定 `pool-*` ID 与标签规则匹配。
3. **多线程并发编排**：`service.rs` 解析窗口（显式参数、`latestRun`、北京时间今日与 `windowDays` 回溯），在 Tokio 多线程 runtime 上经 `JoinSet` 为每个已启用来源创建独立 `HttpFetcher`/provider 并发调用（按 `KNOWN_SOURCES` 顺序收集报告）；provider 共用配置中心驱动的并发上限 `CollectorConfig.concurrency`（默认 16，校验/规范化为 1–32，旧配置缺省回退 16）：Europe PMC 长查询使用 `JoinSet` + `Semaphore` 最多 `concurrency` 个分批 worker（每批 20 个 ISSN），PubMed EFetch 使用最多 `concurrency` 个分批 worker（每批 150 个 PMID），XML 解析通过 `tokio::task::spawn_blocking` 交给阻塞线程池并启用 DTD 解析以兼容真实 PubMed `<!DOCTYPE PubmedArticleSet ...>` 响应，月份解析按字符前缀安全处理；bioRxiv 多页抓取使用最多 `concurrency` 个并发 worker；单个来源失败包装进来源报告，不阻断其他来源；合并本地已存在键与本次 `seen_keys` 跨来源/既有数据去重；已知去重键同时传入各 provider 用于分页/筛选阶段跳过已入库论文（见 DP-033）。上游限速仍按配置 `rateLimitSeconds` 执行。
4. **dry-run / 事务写入**：`apply=false` 只返回报告不写库；`apply=true` 组装检查期刊计数与 `CollectionBatch` 调用 `Storage::apply_collection_batch` 在单事务写入 run/期刊/论文/关键词关联/来源元信息/meta，并返回新候选与来源状态。`paper_sources` 保存每篇论文公开来源元信息。
5. **实时进度**：`CollectionProgress` 维护线程安全进度快照（阶段 `starting`→`collecting`→`deduplicating`→`saving`→`done`/`failed`、百分比、消息与各来源 `pending`/`running`/`done`/`failed` 状态）。provider 通过共享 `SourceProgressReporter` 上报来源进度：Europe PMC 按页报告检索页/候选数，分批并发时按完成批次累计；PubMed 报告 esearch 命中、单批/多批摘要获取进度与候选数；bioRxiv 报告分页获取进度与筛选候选数；`update_source` 对百分比、命中数与候选数取单调最大值，避免并发来源回退。每次变更通过 `ProgressListener` 回调通知；`CollectorManager` 在手动/定时触发时绑定监听器，由 Tauri 壳层向 WebView 发送 `collector-progress` 事件（含初始快照；运行结束、`running=false` 与报告/状态落盘后发送最终快照）；`get_collector_status` 仍返回最新快照作为状态查询/轮询后备。

## 定时调度与手动触发

- `scheduler.rs` 按配置的多时间点（Asia/Shanghai）计算下一个运行时刻；`CollectorManager` 维护单任务锁，防止手动与定时并发采集，记录上次运行时间、下一运行时间、最近报告/错误。
- Tauri 启动后注册后台调度轮询；IPC 命令：`get_collector_status`、`update_collector_schedule`、`trigger_collect`、`get_collector_journals`、`save_collector_journals`。`trigger_collect(apply, source)` 支持指定来源，运行中返回冲突/运行状态；设置页/引导显示实时进度与失败来源错误。
- 采集状态与前端 stores 以 `collector-progress` 事件驱动实时更新：`collector` store 在触发/刷新前确保已注册 `listen` 监听；收到运行中快照立即更新 `running`/`progress`，收到结束快照后去抖调用 `get_collector_status` 刷新最终报告并检查更新。仅当事件监听注册失败或运行状态无法从事件恢复时才回退到 800ms 状态轮询。`trigger` 返回是否成功启动（运行中/启动失败返回 `false`），引导页在启动失败时回滚“已开始采集”状态，避免停留错误的完成态。采集运行中若执行路径迁移会被拒绝（由 API 状态检查）。


## DP-031：采集配置中心联动

- `CollectorConfig` 新增 `concurrency`（默认 16，clamp 1–32）与 `maxPerSource`（clamp 1–200）；三个来源 provider 改用 `self.config.concurrency` 限制并发。
- `app.json` 配置中心的 `collector`（并发数/单来源篇数/来源开关）在启动时应用到采集配置；`save_app_config` 调用 `CollectorManager::apply_preferences` 同步内存配置并持久化写回 `config/collector.json`（保留来源 baseUrl 及其他配置字段）。`CollectorManager::apply_preferences` 失败时 IPC 返回错误且配置中心不提交。

## DP-033：指定时间范围采集与去重

- **时间范围输入**：`CollectRange` 支持 `days`（最近 N 天，含 Asia/Shanghai 今日，1–3650）或 `since`/`until`（有效 `YYYY-MM-DD`，开始不晚于结束，最多 3650 天）；`CollectorManager::trigger_with_range` 同步校验并解析后通过 `CollectOptions.since/until` 传给全部来源，非法输入在启动任务前返回错误。定时调度仍沿用配置 `windowDays`/`latestRun` 默认窗口。
- **避免重复获取**：采集前统一汇总数据库已有论文与 `collector-state.json`/`seen_keys` 的规范化 DOI 与标题键并传入 provider。Europe PMC 在普通分页（最多 50 页）与分批查询中跳过已知论文继续检索；PubMed 跳过已知候选，当首页命中数达到 limit 且候选仍不足时通过 `retstart` 继续翻页（最多 20 页）；bioRxiv 在按日期排序截断 limit 之前跳过已知版本。服务层仍执行跨来源 `deduplicate`，`RunReport.deduplicated` 同时计入 provider 跳过的已知数量与同批/跨来源重复，存储事务内 `paper_exists` 最终兜底，因此重叠范围、重复范围、跨来源与重新执行都不会重复入库。
- **IPC 与前端**：`trigger_collect` 新增可选 `range`（`{ days }` 或 `{ since, until }`）；设置页“论文采集”新增“采集范围”卡片与共享 `CollectRangePicker`，首次引导第 4 步同样提供范围选择（默认最近 30 天）。支持快捷 7/30/90/180 天、自定义最近天数、自定义起止日期、实时范围与天数预览、错误提示及“已入库论文会自动跳过”说明；中英文与浅/深色/引导窗口样式一致。
