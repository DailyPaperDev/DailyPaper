# 推荐、自定义偏好与评分归档

## 每日推荐快照

1. 采集将候选论文写入数据库，并记录采集日期与 `poolOnly` 状态。论文池按采集日（`collectedDate`）汇集当天全部论文（含 `poolOnly` 与 1 档论文），每日推荐候选与论文池使用同一按天口径（`paper_pool.pool_day` / `paper_pool.papers_for_day`），`recommendedIds` 始终是论文池对应日期 `poolIds` 的子集；即使某天只有 `poolOnly` 论文，也可以从该日论文池生成推荐。
2. `GET /api/data` 只返回轻量 bootstrap（元数据、计数摘要、`aiConfigured` 与状态签名）；每日推荐数据由 `GET /api/recommendations` 按日期分页返回（`records` 日期摘要、`record` 当前快照、`complete`、当前页 `sections`、`ratings`、`recommendation.scores`、`favorites`、`localPdfs`、分页与隐藏计数），不再全量返回全部 `poolIds`/论文/分数。
3. `POST /api/daily-recommendations/ensure` 仅为存在论文的日期生成一次快照；重复调用复用现有快照，空日期返回客户端错误而不是伪造快照。响应只返回 `{created, date, recommendedIds, completed}` 等摘要，不附带完整状态。
4. `POST /api/daily-recommendations/rebuild` 在快照尚未完成时，按最新评分与自定义偏好重新生成推荐 ID；若该快照内论文已全部评分（完成态），则保持冻结、返回 `rebuilt: false` 与原有 `recommendedIds`。响应同样瘦身。
5. 日期切换会确保对应日期快照存在；切换日期、重新进入页面或修改筛选条件只重新请求当前页。

### 前端展示与顺序冻结

- 每日推荐未完成时只显示“今日推荐”；当天推荐全部评分后，自动显示“今日推荐”和“其他论文 · 按感兴趣程度”，两组不重复并覆盖全部非 1 档论文。分组顺序与分页由服务端 `/api/recommendations` 计算；前端把当前页 `sections` 渲染为紧凑分组，同一页切片可跨组展示，跨页不重复。
- 评分后当前卡片原地更新，**不能因为评分而重新排序或跳动**。完成态顺序由服务端冻结（今日推荐按兴趣排序、其余论文按兴趣排序；已完成快照 rebuild 保持冻结）；前端 `preferences.submitRating` 直接更新内容缓存，只在完成态发生变化、取消完成评分或 1 档隐藏时重新请求当前页，普通评分（如在完成态更改档位）不重新请求也不重排卡片。论文池评分不重新请求当前页，保持当前页顺序且 1 档不隐藏（仅提示“已标记不感兴趣”）；收藏夹评分不重新请求当前页，1 档仍本地更新隐藏状态。
- 评分控件交互：未评分时完整显示五档（不感兴趣/较少关注/一般/感兴趣/很感兴趣）；选中后折叠为当前选中档位（仅保留该档文字与强调色）；桌面鼠标悬停或键盘聚焦时以约 160–180ms 的宽度/透明度过渡动画展开五档以便重选，移出或失焦后收回；点击其他档位更新评分并折叠回新档位，点击当前选中档取消评分并恢复五档未评分状态。触屏没有悬停，首次点击折叠档先展开，再次点击具体档位完成选择或取消；支持 `aria-pressed`/`aria-expanded`、`prefers-reduced-motion`，展开只影响评分区域，不改变卡片顺序、高度或图标工具对齐。
- 1 档论文默认隐藏；偏好页“显示”可展开，隐藏论文仍保留在数据中；展开/收起通过 `showHidden` 重新请求当前页。隐藏显示状态同步 URL `hidden=1`（`recommend`/`favorites`/`preferences` 共用 `ui.showHidden`，跨页导航保留并写回），刷新后恢复。
- 修改自定义偏好保存后，前端仅刷新未完成的当前/选中快照（保存响应只含 `profile`/`aiStatus`）；已完成快照仍保持冻结。
- 推荐页、论文池、收藏夹的论文列表支持分页：顶部每页条数选择 10/20/50（`ui.pageSize` 持久化）与 `.pagination-bar` 上一页/下一页/页码信息；切换条数或筛选回到第 1 页。保留 `#recommend-pagination`、`#recommend-page-size` 等控件 ID 和既有卡片结构。
- 推荐页与收藏夹 URL 状态：`/recommend` 同步 `date=YYYY-MM-DD`、`page`（>1）与非默认 `pageSize`，进入页面/刷新/深链/浏览器前进后退通过 `parseRecommendRouteState` 恢复日期与分页；切换日期回到第 1 页并移除 `page`，无效日期回落到当前日期。`/favorites` 同步 `page` 与 `pageSize`，越界页码收敛并清理。卡片展开/中文译文通过全局 `open`/`zh` 恢复（见 [paper-reading.md](paper-reading.md)）；完整参数与校验规则见 [frontend.md](../architecture/frontend.md#url-状态同步)。

## 多信号可解释推荐算法

`src/dailypaper/recommend.py` 是纯确定性本地逻辑（Python 标准库，无网络依赖），参考内容/社交推荐的多信号排序与重排思路：

1. **主题内容相似**：加权 TF-IDF 余弦相似度 + 标签偏好，来自正向/负向评分论文的加权贡献；负向反馈抑制相似论文。
2. **期刊偏好**：按期刊聚合评分权重并平滑，避免仅凭单篇论文判断。
3. **自定义关键词/描述匹配**：显式关键词、描述词项（以及仅在启用 AI 时得到的扩展词）与论文标题/标签/摘要等方法/贡献文本匹配。
4. **新鲜度**：基于论文发表日期相对语料最新日期计算，越新越高。
5. **探索发现与多样性重排**：提升较少阅读期刊/主题与语料中较稀缺方向的探索分；对顶部候选池按同期刊/标签重叠做有界多样性惩罚，减少重复内容造成的单一化。
6. **负向反馈**：低分评分对相似主题与期刊产生负向贡献，并下调原有正向信号。

冷启动（无评分且无有效自定义偏好）返回 `hasSignal: false`，不生成虚假推荐理由；AI 生成的 `method`/`contribution` 文本带生成时间戳时跳过特征提取与关键词匹配，仅作展示，不改变分数、特征数、提示或快照顺序。

### 可解释输出

每个候选 `recommendation.scores[paperId]` 包含：

- `score` / `match` / `tone` / `signal`：供排序与界面匹配度使用；`score` 是兴趣排序值，不是概率。
- `dimensions`：面向用户的维度列表，每项含 `key`、`label`、`percent`、`tone`、可选 `note`：
  - 主题相近 / 方向偏离（topic）
  - 关键词匹配 / AI 方向匹配 / 描述匹配（keyword、description）
  - 期刊偏好 / 期刊偏低（journal）
  - 新鲜度（freshness）
  - 探索发现（explore）
- `reasons` / `reason`：1–2 条自然语言中文依据（如“与《…》方向相近”“命中关键词：…”）。
- `topPositive` / `topNegative`：兼容字段，记录贡献最大的正/负向参考论文。

前端 `computeFit` 只为有信号、未评分且 tone 非 neutral 的卡片生成解释；`PaperCard.vue` 在既有 `entry-fit` 行下展示紧凑的 `.fit-dimensions` 标签（最多 6 个有效维度，过滤极弱维度）。不暴露内部特征权重、特征名或开发字段。不得只显示推荐关键词。

## 自定义关键词/描述与 AI 辅助

用户偏好保存在 `RecommendationProfile`（单例 default 行）：

- `keywords`: 最多 20 个去重关键词，每个最多 40 字符。
- `description`: 最多 1000 字符的自由描述。
- `aiEnabled`: 是否启用 AI 辅助；启用时必须已填写关键词或描述，且当前存在已配置 API Key 的活动 provider，否则 API 返回 400。
- `aiKeywords` / `aiSummary` / `aiModel` / `aiUpdatedAt` / `aiError`: AI 派生结果与安全错误信息。

调用逻辑：

- **未启用 AI、未配置 provider 或设置中关闭“AI 推荐偏好辅助”**：只使用本地关键词与描述词项做匹配，不发起任何 AI 网络请求；关闭全局开关时后端 `effective_profile` 忽略已保存的 AI 扩展词与摘要，偏好页隐藏 AI 开关及解析结果并显示回退说明。
- **全局开关关闭时保存 AI 偏好**：`POST /api/recommendation/profile` 在 `aiEnabled: true` 时返回 400“AI 推荐偏好辅助已在设置中关闭”，不调用模型；`aiEnabled: false` 的本地关键词/描述保存仍可用。
- **启用 AI 且已配置活动 provider**：`POST /api/recommendation/profile` 调用 `ai.analyze_recommendation_profile`，要求模型返回 JSON `{"keywords": [...], "summary": "..."}`；解析后去重、截断并保存。响应只返回 `aiStatus` 摘要，不回显 API Key。
- **AI 调用失败**：保存原始关键词/描述与 `aiError`，清除不完整的派生词，返回 HTTP 200 且 `aiStatus.fallback: true`；前端提示“AI 解析失败，当前使用关键词匹配”，推荐严格回退到本地关键词/描述匹配。
- 保存偏好时若 `aiEnabled` 为 false，会清除旧 AI 派生字段，避免过期词继续生效。
- 偏好页在 AI 功能开关开启且 provider 可用时显示 AI 开关/解析结果；不可用时禁用 AI 开关并提供“去设置 AI”链接；全局开关关闭时整行隐藏并按本地关键词/描述模式保存。`aiConfigured` 与 `aiFeatures` 包含在轻量 bootstrap/状态签名中，轮询/聚焦/返回偏好页时同步。Tauri 模式下设置页的 AI 功能开关读写经 `get_ai_features`/`save_ai_features` IPC 持久化到 storage；推荐偏好保存与 AI 扩展在 Tauri 下经 `save_recommendation_profile` IPC 调用 Rust 存储与 AI 任务（校验/派生字段清空/安全回退语义与 Python 对齐）；评分保存与评分档案（归档/恢复/删除）在 Tauri 下经 `services/feedback.ts` 切换到 `save_feedback`/`archive_feedback`/`restore_feedback_archive`/`delete_feedback_archive` IPC，存储层保持手动/重置/自动归档、启用前自动归档当前评分与安全校验语义；推荐/偏好页面数据接口仍走临时 HTTP 兼容路径，后续迁移。
- 响应与日志不得泄露 API Key；AI 提示词只包含用户填写的关键词/描述。

## 评分归档与重新启用

活动评分存于 `Feedback`，历史集合保存在 `RatingArchive`，任何路径都不得静默清空历史评分：

- **归档**：`POST /api/feedback/archives` 对当前非空评分创建快照（`label`、`source`、`count`、`ratings_json`），默认同时清空活动评分；空评分归档返回 400。偏好页按钮需二次确认，显示“再次点击确认归档”后才执行。
- **重新启用**：`POST /api/feedback/archives/{id}/restore` 将档案评分恢复为活动评分并保留该档案。如果当前存在不同的非空活动评分，先自动创建 `source: auto` 的“启用前自动归档”快照，避免丢失当前评分。
- **删除档案**：`DELETE /api/feedback/archives/{id}` 仅删除选定档案；偏好页删除需二次确认“再次点击确认删除”。
- **重置**：`/api/feedback/reset` 清空活动评分前会先自动归档当前非空评分（`source: reset`）；旧 `/api/feedback/clear` 重复别名已移除；CLI 的清空操作复用同一逻辑。
- 档案恢复只接受当前数据库中存在的论文 id 与 1–5 评分；无有效评分的档案返回 400。
- 恢复/归档后前端刷新内容、排序快照与页面状态，不触发不必要的评分卡片跳动。

## 偏好页组成

`PreferencesPage.vue` 保持既有浅色卡片风格，包含：

- 评分统计、正向/负向标签、隐藏论文数量与显示/收起按钮（`#toggle-hidden`）。
- 归档评分操作（保留 `#clear-ratings` 元素 ID，文案为“归档评分”/“再次点击确认归档”，附带“先保存为档案，之后可重新启用”提示）。
- 推荐偏好表单：关键词输入、描述文本域、AI 辅助开关/“去设置 AI”链接、保存按钮，显示当前模式、AI 摘要/扩展词与安全错误提示。
- 评分档案列表：标签、时间、来源（手动/重置/自动）、数量、正负向统计，以及“重新启用”和二次确认“删除”。

## 功能 API

| 方法 | 路径 | 用途 |
| --- | --- | --- |
| GET | `/api/data` | 轻量 bootstrap（`meta`、`journals`、`runs`、`summary`、`aiConfigured`、`aiFeatures`、`db`、`signature`），不含论文/推荐全量数据 |
| GET | `/api/recommendations` | 分页获取每日推荐：`date`、`page`、`pageSize`、`showHidden`；返回日期摘要、当前快照与分组、当前页 ratings/scores/favorites/localPdfs |
| GET | `/api/preferences` | 偏好页紧凑数据：推荐统计/标签、隐藏数量、自定义偏好、评分档案、`aiConfigured` |
| GET | `/api/collection-hints` | 只读取论文/评分/偏好，将评分与自定义偏好汇总为下一次采集提示词 |
| POST | `/api/daily-recommendations/ensure` | 为日期创建/复用每日推荐快照，返回瘦身摘要（`created`/`recommendedIds`/`completed` 等） |
| POST | `/api/daily-recommendations/rebuild` | 重建未完成快照；已完成快照保持冻结，返回瘦身摘要 |
| GET/POST | `/api/recommendation/profile` | 读取/保存推荐关键词、描述与 AI 辅助开关；AI 功能关闭时拒绝启用 AI；保存响应只含 `profile` 与 `aiStatus` |
| GET/POST | `/api/ai/features` | 读取/更新 AI 功能开关；关闭 `recommendation` 后推荐回退本地关键词/描述匹配 |
| POST | `/api/feedback` | 保存或取消（`rating: null`）单篇评分，只返回 `{paperId, rating}` |
| POST | `/api/feedback/bulk` | 批量导入评分（可选替换），只返回更新数量 |
| POST | `/api/feedback/reset` | 先自动归档再清空活动评分，只返回新建档案 |
| GET/POST | `/api/feedback/archives` | 列出/创建评分档案；创建只返回档案摘要 |
| POST | `/api/feedback/archives/{id}/restore` | 重新启用档案（必要时自动归档当前评分），只返回恢复/自动归档摘要 |
| DELETE | `/api/feedback/archives/{id}` | 删除单个评分档案，只返回 `deletedId` |

## 相关测试与验证

- `tests/test_daily_recommendations.py`：日期快照、幂等、完成态、API 与状态保留。
- Rust `crates/dailypaper-storage/tests/feedback.rs`：评分保存/更新/取消与非法输入、批量导入跳过无效、归档/列表/恢复（启用前自动归档）/过滤已删除论文/重置与删除。
- `tests/test_recommendation_v2.py`：多信号维度/理由、负向反馈、关键词/描述/AI 条件、探索多样性、冷启动、AI 回复解析与失败回退、归档/恢复/重置/删除、偏好驱动快照重建与完成态冻结、瘦身响应。
- `tests/test_page_data.py`：轻量 bootstrap/签名、推荐页分页与完成态分组、完整论文池（含 `poolOnly` 与 1 档）分页/按天/期刊/搜索/发表时间等排序、推荐候选来自论文池、收藏夹分页、偏好紧凑数据、非法分页校验、旧端点 404 与瘦身响应。
- `tests/test_ai_feature_toggles.py`：推荐偏好 AI 开关关闭时拒绝 AI 保存、推荐信号回退本地关键词匹配且偏好档案保留。
- 浏览器回归需检查：卡片多维标签、未评分五档/评分后折叠/悬停与聚焦动画展开重选/取消恢复、评分不重排、顶部每页条数选择与翻页、论文池完整性/按天按期刊筛选/发表时间排序与 1 档保留、评分档案恢复/删除确认、偏好保存、AI 功能开关关闭后偏好 AI 行隐藏与本地模式提示、AI 启用/降级提示、推荐/收藏深链刷新与前进后退恢复、无效 URL 参数规范化、隐藏显示跨页保持、移动端无溢出与 Console 无错误。
