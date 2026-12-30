# 推荐、自定义偏好与评分归档

推荐算法位于 `src-tauri/crates/dailypaper-recommend/`，数据由 `dailypaper-storage` 管理，前端经 `dailypaper-api` 的页面命令读取。

## 每日推荐快照

1. 采集将候选论文写入数据库，记录采集日与 `poolOnly` 状态。论文池按采集日（`collectedDate`）汇集当天 Collector 来源论文（Europe PMC/PubMed/bioRxiv/arXiv/OpenAlex/Frontiers/MDPI，兼容无 `paper_sources` 的旧数据；含 `poolOnly` 与 1 档论文），Library 手动 PDF/DOI 入库论文不参与；`paper_pool::pool_day`/`papers_for_day` 是每日推荐候选与论文池共用的口径，`recommendedIds` 始终是对应日期 `poolIds` 的子集。
2. `get_bootstrap`（轻量）只返回元数据、计数摘要、AI 配置/开关与状态签名；`get_recommendations_page` 按日期分页返回 `records` 日期摘要、当前 `record`（含 `poolIds`/`recommendedIds`/`completed`）、`complete`、`sections`、当前页 `ratings`/`recommendation`/`favorites`/`localPdfs` 与分页/隐藏计数，不返回全量论文与全部日期数据。
3. `ensure_daily_recommendation(date, size?)`：日期必须为 `YYYY-MM-DD`，数量默认 20、范围 1–100；该日期无论文返回错误；未完成快照在当日论文池数量变化（例如采集新增 bioRxiv 等来源）时自动按最新池重建并返回 `created: false, rebuilt: true`，池未变化时复用原快照。已评分完成态快照始终冻结。有评分/意图信号时按全库推荐分数降序、原论文顺序升序截取候选；无评分且无意图（所有分数相同）时按期刊分布比例（D'Hondt）分配名额并在各期刊内按发表日期新→旧选取，避免按插入顺序排除新来源/新论文。目标大小取实际选中数量。
4. `rebuild_daily_recommendation(date, size?)`：快照内论文全部已评分（完成态）时冻结，返回 `created: false, rebuilt: false, completed: true` 与原 `recommendedIds`；未完成或不存在时按最新评分/偏好重建并返回 `rebuilt: true`。
5. 前端切换日期、进入推荐页与检查更新时，对缺失快照或仍存在未评分论文的快照调用 `ensure`，使采集新增论文进入未完成推荐；后端池数量未变化时快速复用。只加载当前页与当前日期。完成态与未完成态在页面缓存中保持冻结顺序，不因普通评分重排。

## 推荐算法与解释

`RecommendationModel::recommend(ratings, IntentProfile)`：

- **内容/标签相似**：对标题、标签、摘要、未由 AI 生成的方法/贡献及期刊建立 TF-IDF 向量（中文字符 bigram、英文词干/连字符词，停用词过滤）；正/负评分按权重和余弦相似度聚合，标签权重单独归一化。
- **期刊偏好与探索**：评分过的期刊权重驱动期刊偏好；未读期刊/标签的稀有度与覆盖率驱动探索分，前 60 候选进行期刊/标签多样性重排以降低重复。
- **自定义意图**：`IntentProfile` 由 storage 推荐偏好与 AI 功能开关构建。关键词/描述按规范化全文子串匹配；推荐 AI 功能关闭时忽略 AI 扩展词，仅保留本地关键词/描述匹配。`signals` 返回 `ratings/intent/ai`。
- **新鲜度**：按发表日期（回退采集日/运行日）相对最新论文衰减。
- **无信号**：无评分且无意图时所有论文 `score: 0, match: 50, tone: "neutral", signal: false`，维度与理由为空；每日推荐候选由上述期刊比例 + 新鲜度公平选择，而非依赖入库顺序。

每篇分数包含 `score/match/tone/signal`、面向用户的维度百分比（关键词/描述/主题/期刊/新鲜度/探索）、理由文本与列表、正/负评分来源论文 ID。来源论文在页面读模型中被裁剪为当前页所需的最小集合并补齐标题/短标题。

## 前端展示与顺序冻结

- 未完成时只显示“今日推荐”（`incomplete` 分组，无标题）；当天推荐全部评分后自动显示“今日推荐”和“其他论文 · 按感兴趣程度”，两组不重复，覆盖所有非 1 档论文（`showHidden` 时可包含 1 档）。分组顺序与分页由服务端计算，同一页可跨组展示。
- 评分后当前卡片原地更新，不因评分跳动：完成态变化、取消完成评分或 1 档隐藏时才重新加载当前页；论文池评分不重新请求且 1 档仍留在原位；收藏夹评分不重新请求，1 档本地隐藏。
- 评分控件：位于论文卡片顶部最左侧，使用 1–5 朵小红花图形化评分（无文字档位按钮）；默认折叠，未评分显示单朵仅红色描边无填充的小花，点击展开五朵可选花朵，悬停/聚焦可预览对应数量高亮，点击选择后按评分数量红色填充高亮（中心花蕊黄色）并折叠；再次点击当前档取消评分；支持 `aria-pressed`、键盘 Escape 折叠回焦、点击外部收起与 `prefers-reduced-motion`。
- 1 档论文默认隐藏；设置页“推荐”分区可展开；`hidden=1` 同步 URL，推荐/收藏/设置页共用 `ui.showHidden` 并在跨页保留。
- 修改偏好保存后，仅刷新未完成快照；已完成快照保持冻结。

## 自定义推荐偏好与 AI 辅助

- 偏好读取复用页面读模型（`get_preferences` 等）、`save_recommendation_profile` 保存关键词/描述/`aiEnabled`；关键词去空白/NFKC 小写去重，单关键词 ≤40 字符、最多 20 个，描述 ≤1000 字符；启用 AI 时必须填写关键词或描述、推荐 AI 功能开启且存在已配置默认 provider；错误以安全消息返回。
- AI 扩展由 `dailypaper-ai` 基于 `rig` 调用，生成扩展关键词/摘要/模型/时间并保存为派生字段；调用失败回退本地关键词/描述匹配并保存安全错误信息（`aiStatus.fallback`）。
- `get_preferences` 返回评分统计/正负标签、隐藏计数、原始偏好、评分档案、AI 配置状态与 AI 功能开关；页面据开关隐藏/启用 AI 行。

## 评分与归档

- 评分值 1–5，0/null 表示取消；`save_feedback` 保存单篇评分，旧评分历史通过评分档案保留，避免静默丢失。
- `archive_feedback(label?, clear?)`：当前评分快照归档（空评分报错，标签 ≤80 字符，空标签自动生成含本地时间的名称）；评分档案列表随偏好/档案读模型返回（含统计与评分）；`restore_feedback_archive` 重新启用档案（当前不同评分先自动归档）；`delete_feedback_archive` 删除档案（显式确认）。


## DP-031：设置页推荐分区

- 推荐相关设置（评分统计、推荐偏好关键词/描述、AI 辅助开关与评分档案）抽取为 `components/preferences/RecommendationSettings.vue`，在设置页“推荐”分区（`/settings?section=recommend`）内嵌复用；AI 不可用时“去配置 AI”切回设置页 AI 分区。原 `/preferences` 路由重定向到设置页推荐分区（含旧的设置页 AI 参数兼容）；推荐偏好无需保存按钮，关键词/描述在用户离开字段（失焦/`change`）时提交，AI 辅助开关立即保存，输入期间不启动定时保存。

## DP-036：推荐页内切换推荐 / 论文池

- 原独立论文池页面合并进推荐页（`/recommend`），顶部提供“推荐 / 论文池”分段开关（`view=pool` 切换）；推荐视图保持原每日推荐快照、分组、隐藏与采集空态逻辑，论文池视图复用 `PoolControls`/`pool` store/分页与空态。切换视图通过 URL writer 写入 `view` 并清除共享 `page`，两个视图的筛选状态保留在各自 query 参数中；后台缓存页面不互相请求或写回 URL。
- 论文池日期由路径参数改为 query `poolDate`，与推荐视图 `date` 隔离；旧 `/daily/:date?`、`/pool/:date?` 与 `/:date(YYYY-MM-DD)` 路由重定向到 `/recommend?view=pool&poolDate=...`。`PaperCard` 的关键词/期刊/发表日期聚合跳转改为 `{ name: "recommend", query: { view: "pool", ... } }`。
- 导航移除独立论文池页签；`ui.currentPage` 在论文池视图下记为 `"pool"`，评分提示与页面不重载语义与旧论文池一致；`useDocumentTitle` 根据视图切换论文池/每日推荐标题。

## DP-051 追加

- `RecommendationRecordSummary` 新增 `visibleCount`：按当前 `showHidden` 口径、选择该日期时列表中会显示的篇数（未完成=可见推荐；完成=全库可见论文；未生成=0），前端日期下拉使用它而非原始 `poolCount`，与底部“共 N 篇”一致；`poolCount` 仍用于“当日收集”meta 文案。
