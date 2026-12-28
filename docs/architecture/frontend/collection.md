# 前端分层：论文采集与调度

覆盖 `components/collector/CollectRangePicker.vue`、`components/settings/{CollectorPresetPicker,JournalPicker,CollectorCategoryPicker}.vue`、`components/ui/CollectionProgress.vue`、`stores/collector.ts`、`domain/{collectRange,collectorCategories,collectorPresets}.ts`、`i18n/modules/collector.ts` 及其在设置页/引导页的接入。行为约束见 [collection.md](../../features/collection.md)。

## 专业预设与可读分区名

- `domain/collectorCategories.ts` 为 8 个 arXiv 学科大类、155 个 arXiv 分区与 27 个 bioRxiv 分区提供中英文直白名称，导出 `categoryLabel`、`categoryGroupLabel` 与 `categorySearchText`；持久化、查询和复选值仍使用官方 ID，界面主标签显示可读名称，原始 ID 保留在 `title` 与搜索文本中。
- `domain/collectorPresets.ts` 定义 7 个研究方向、31 组预设；每组列出期刊名、arXiv/bioRxiv 分区与本地化名称。`resolvePresetSelection` 只保留当前可用配置中的项并去重，`activePresetId` 按 `all`/`journals`/`categories` 范围判断当前选择是否完全匹配某一预设；任何手动修改都会转为自定义状态。预设只组合已有期刊与官方分区 ID，不引入新的后端数据模型。
- `CollectorPresetPicker.vue` 用专业方向 tab、当前预设/“已自定义”徽标、已选摘要与每项覆盖数量展示预设，并通过 `apply` 事件返回解析后的期刊、arXiv 与 bioRxiv 选择；设置页应用后立即调用三个现有保存接口，引导页只更新内存状态以保持显式保存语义。
- `JournalPicker.vue` 与 `CollectorCategoryPicker.vue` 增加搜索、仅看已选、空态、分组已选/总数与折叠；扩展期刊超过 24 本时默认折叠，搜索/筛选时自动展开，手动折叠状态在当前组件实例内保留。分区选择器继续保留 1–20 / 1–27 的上下限、禁用态与恢复默认。

## 采集范围选择

- `domain/collectRange.ts` 提供 `CollectRangeValue`（最近天数 `days` / 自定义起止 `custom`）、`7/30/90/180` 快捷预设、`3650` 天上限、`collectRangeError`、`collectRangePreview`（按 Asia/Shanghai 今天计算）与 `collectRangeRequest`（构造 `{ days }` 或 `{ since, until }`）。
- `CollectRangePicker.vue` 提供模式切换、快捷天数、可编辑天数、自定义起止日期、实时范围摘要与去重提示；支持 disabled、`aria-pressed`/`aria-live`、中英文文案，以及设置页 light/dark 与引导窗口 `--ob-*` 主题。
- `SettingsPage` 采集分区的“采集范围”卡片与 `OnboardingPage` 第 4 步复用同一组件；点击“立即采集”前校验范围，经 `collector.trigger(true, range)` 透传 `range`；非法范围阻止触发并显示错误。
- 来源开关与期刊勾选在设置页立即保存；并发/篇数与调度时间仅在 `change`（失焦或回车）时保存，不做输入期间的定时保存；引导页仅显式点击“开始采集”才触发，不自动采集。

## arXiv / bioRxiv 分区选择

- `CollectorCategoryPicker.vue` 通过 `source`（`arxiv`/`biorxiv`，默认 `arxiv`）复用分组多选器，接收 `groups`、`selected`、`defaults`、`maxSelected` 与 `variant`（`settings`/`onboarding`）；arXiv 按 8 个学科大类展示 155 个可读分区，bioRxiv 按单个 `all` 分组展示 27 个可读分区。显示已选数量/上限与“恢复默认”，已选项在只剩 1 个时禁用取消，未选项在达到 20/27 个上限时禁用勾选；分组标题缺少 i18n 文案时回退为分组 ID。
- `stores/collector.ts` 分别保存 `available{Arxiv,Biorxiv}Categories`、`selected{Arxiv,Biorxiv}Categories`、`{arxiv,biorxiv}CategoryGroups`、`{arxiv,biorxiv}CategoryDefaults` 与 `maxSelected{Arxiv,Biorxiv}Categories`，提供 `refresh*Categories`、`save*Categories(quiet?)` 与 `restoreDefault*Categories`；通过 `get_collector_arxiv_categories`/`save_collector_arxiv_categories` 与 `get_collector_biorxiv_categories`/`save_collector_biorxiv_categories` IPC 读写，空选择直接拒绝。
- 设置页进入时加载两类分区，卡分别在对应来源开启时显示（关闭来源保留已保存分区）；选择变更立即自动保存，点击“立即采集”前仍校验启用来源的分区非空并强制保存。引导页第 4 步在对应来源开启时显示同款选择器，无分区时阻止开始，开始采集前先保存两类分区再触发采集。

## 进度与调度展示

- `stores/collector.ts` 订阅 `collector-progress` 事件并实时合并线程安全进度快照（阶段、百分比、来源进度、错误）；结束事件去抖刷新最终状态，事件监听不可用时才回退状态轮询。
- `trigger(apply, range?)` 返回是否成功启动，供引导页回滚失败状态；取消/失败保留可见错误。
- `CollectionProgress.vue` 由标题栏与推荐页复用，展示阶段/百分比/当前来源/错误；不阻塞页面操作。
- 设置页“采集时间”卡片默认折叠时展示后端 `schedule` 摘要；状态未加载时回退读取内嵌 `config/collector.json` 的默认时间。

## 测试入口

- `tests/unit/domain/{collectRange,collectorCategories,collectorPresets}.test.ts`、`tests/components/{collect-range-picker,journal-picker,collector-category-picker}.test.ts`、`tests/unit/stores/collector.test.ts`、`tests/pages/{settings,onboarding}.test.ts` 覆盖范围校验、155/27 分区可读名称与搜索、7 方向 31 预设可用性/当前预设识别、期刊与分区搜索/已选筛选/折叠、上下限/恢复默认、预设即时保存、引导页显式保存与无分区阻止；CSS 测试覆盖设置页与引导窗口主题。

