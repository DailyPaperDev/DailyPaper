# 后端分层：推荐、论文池与偏好

`dailypaper-recommend` 在 `dailypaper-storage` 读出的论文、评分、偏好与快照上完成推荐计算、论文池查询与页面读模型；算法行为与前端展示见 [recommendations.md](../../features/recommendations.md)。

## 模块边界

- `profile.rs`：推荐偏好关键词清理与 `IntentProfile::from_storage`；推荐 AI 功能关闭时清除 AI 扩展关键词/描述，仅保留本地关键词与描述。
- `engine/{mod,features,ranking}.rs`：`RecommendationModel` 可解释本地推荐。`features.rs` 提取中英文特征与信号（标题/标签/未生成解读的方法与贡献/摘要/期刊）；`ranking.rs` 综合评分反馈、内容与标签、期刊偏好、意图关键词/描述匹配、新鲜度、探索多样性与前 60 候选重排，输出每篇 `score`、`match`、`tone`、`signal`、维度百分比与理由、正/负评分来源、统计与标签偏好。
- `pool.rs`：`pool_day`/`papers_for_day`/`list_days`/`group_ids_by_day`、查询解析（支持引号短语）、论文全文匹配与 `published`/`published_asc`/`collected`/`interest`/`curated`/`journal` 排序；兴趣档位为 5 > 4 > 未评分（3.5）> 3 > 2 > 1，未评分仅在 `hasSignal` 时按推荐分排序。
- `pages/{mod,pool,recommendations,preferences,daily}.rs`：`get_pool_page`（`keywords` 多关键词/自定义词回退）、`get_recommendations_page`、`get_preferences`、`ensure_daily_recommendation`、`rebuild_daily_recommendation` 与输入校验（日期 `YYYY-MM-DD`、`page >= 1`、`pageSize` 1–100、查询长度上限）。

## 边界与不变量

- 论文池、每日推荐候选与推荐上下文统一使用 `Storage::list_pool_papers()`，只包含 Collector 来源论文；仅由 Library 入库的论文不进入论文池/推荐。
- 页面响应只带当前页的评分、推荐分数、收藏与本地 PDF 状态，避免整表返回；`RecommendationRecordSummary.visibleCount` 按当前 `showHidden` 计算，与分页 `total` 一致。
- 论文池支持 `keywords` 多关键词 AND 语义（自定义词回退 `paper_text` 匹配）与 `published` 精确发表日期过滤；`get_pool_page_with_published` 保留给旧调用方兼容。
- 每日推荐快照在完成态冻结；论文池增长时仅对未完成快照 ensure/rebuild；AI 功能关闭时偏好排序自动回退本地规则。

## 测试入口

- `src-tauri/crates/dailypaper-recommend/tests/` 覆盖引擎多维评分/解释/无信号与意图门控、bioRxiv 预印本评分、论文池分页/筛选/排序（含未评分档位与精确日期）、每日推荐完成态/冻结/隐藏逻辑、快照增长刷新、偏好统计/档案与输入校验。
