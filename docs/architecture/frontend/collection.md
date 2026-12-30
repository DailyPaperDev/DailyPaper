# 前端分层：论文采集与调度

覆盖 `components/collector/CollectRangePicker.vue`、`components/settings/{sources,CollectorPresetPicker,JournalPicker,CollectorCategoryPicker}.vue`、`components/ui/CollectionProgress.vue`、`stores/collector.ts`、`domain/{collectRange,collectorCategories,collectorPresets,format}.ts`、`i18n/modules/collector.ts` 及其在设置页/引导页的接入。行为约束见 [collection.md](../../features/collection.md)。

## 专业预设与可读分区名

- `domain/collectorCategories.ts` 为 8 个 arXiv 学科大类、155 个 arXiv 分区与 27 个 bioRxiv 分区提供中英文直白名称，导出 `categoryLabel`、`categoryGroupLabel` 与 `categorySearchText`；持久化、查询和复选值仍使用官方 ID，界面主标签显示可读名称，原始 ID 保留在 `title` 与搜索文本中。
- `domain/collectorPresets.ts` 定义 7 个研究方向、31 组预设；每组列出期刊名、arXiv/bioRxiv 分区与本地化名称。`resolvePresetSelection` 只保留当前可用配置中的项并去重，`resolvePresetSelections` 合并多个预设并保持去重；`activePresetId` 按 `all`/`journals`/`categories` 范围判断当前选择是否完全匹配单一预设（设置页用于打开时高亮匹配预设）。任何手动修改都会清空预设选中态。预设只组合已有期刊与官方分区 ID，不引入新的后端数据模型。
- `CollectorPresetPicker.vue` 为引导页与设置页共用的扁平多选预设选择器：专业方向页签无边框、选中态为实心主色并固定在顶部，仅下方预设网格设置内部滚动（设置页 `.collection-preset-section .collector-preset-grid` 限高 `240px`，引导页由 flex 填满剩余高度）；预设项放大、文字水平垂直居中并显示名称与期刊/arXiv/bioRxiv 覆盖数量；通过 `apply` 返回并集选择与 `presetIds`，再次点击已选预设会取消并从并集移除。未选预设 hover 使用比选中更浅的边框（设置页 `--muted`、引导页 `--ob-secondary`），已选预设 hover 保持选中边框（设置页 `--accent`、引导页 `--ob-primary`）。设置页去掉外层卡片、摘要与当前预设徽标，`#collection-preset-settings` 为 `.collection-preset-section`（标题 + 选择器），打开时高亮匹配的单一预设，应用后对非空项立即调用现有保存接口，空项保留为未保存的本地选择并阻止采集，手动修改期刊/分区会清空预设选中态；引导页只更新内存状态以保持显式保存语义。
- `JournalPicker.vue` 与 `CollectorCategoryPicker.vue` 增加搜索、仅看已选、空态、分组已选/总数与折叠；两者在 `initialSelectedOnly` 下默认只展示已选项（即使选择异步加载后才到达），搜索时绕过该过滤以手动添加，选择清空后自动退出该模式。引导变体的期刊选择器将核心/扩展期刊展平为单一列表并隐藏分组与“仅核心”动作；第 5 步的期刊、arXiv 与 bioRxiv 列表统一使用三列网格，`.onboarding-journals` 不设置内部滚动，由 `.onboarding-step-collect` 提供唯一滚动条。扩展期刊超过 24 本时在设置页默认折叠，搜索/筛选时自动展开，手动折叠状态在当前组件实例内保留。分区选择器继续保留 20/27 上限、上限禁用态与恢复默认，已选项可再次点击取消。

## 采集范围选择

- `domain/collectRange.ts` 提供 `CollectRangeValue`（最近天数 `days` / 自定义起止 `custom`）、`7/30/90/180` 快捷预设、`3650` 天上限、`collectRangeError`、`collectRangePreview`（按 Asia/Shanghai 今天计算）与 `collectRangeRequest`（构造 `{ days }` 或 `{ since, until }`）。
- `CollectRangePicker.vue` 提供模式切换、快捷天数、可编辑天数、自定义起止日期、实时范围摘要与去重提示；支持 disabled、`aria-pressed`/`aria-live`、中英文文案，以及设置页 light/dark 与引导窗口 `--ob-*` 主题。
- `SettingsPage` 采集分区的“采集范围”卡片与 `OnboardingPage` 第 5 步复用同一组件；点击“立即采集”前校验范围，经 `collector.trigger(true, range)` 透传 `range`；非法范围阻止触发并显示错误。
- `components/settings/sources.ts` 的 `COLLECT_SOURCE_OPTIONS` 统一提供 Europe PMC、PubMed、bioRxiv、arXiv、OpenAlex、Frontiers、MDPI 七个来源开关，设置页与引导页共用；来源开关与期刊勾选在设置页立即保存，并发/篇数与调度时间仅在 `change`（失焦或回车）时保存，不做输入期间的定时保存；引导页仅显式点击“开始采集”才触发，不自动采集。

## 来源开关与显示

- `components/settings/sources.ts` 的 `COLLECT_SOURCE_OPTIONS` 统一列出 Europe PMC、PubMed、bioRxiv、arXiv、OpenAlex、Frontiers 与 MDPI 七个来源，设置页 `CollectorSettingsPanel.vue` 与引导页第 3 步均按该清单渲染开关并校验至少启用一个。
- `stores/config.ts` 的默认 `collector.sources` 包含 `openalex: true`、`frontiers: true`、`mdpi: true`；`save_app_config` 将开关写回后端采集偏好，后端在缺失新来源字段时从内置默认配置补齐。`domain/format.ts` 的 `sourceLabel()` 将 `openalex`/`frontiers`/`mdpi` 分别显示为 `OpenAlex`/`Frontiers`/`MDPI`。
- OpenAlex 补充期刊清单由后端配置维护，前端不提供逐刊编辑卡片；关闭 `openalex` 来源时保留配置中的期刊清单，重新开启即可继续补充采集。

## arXiv / bioRxiv 分区选择

- `CollectorCategoryPicker.vue` 通过 `source`（`arxiv`/`biorxiv`，默认 `arxiv`）复用分组多选器，接收 `groups`、`selected`、`defaults`、`maxSelected`、`variant`（`settings`/`onboarding`）与 `initialSelectedOnly`；arXiv 按 8 个学科大类展示 155 个可读分区，bioRxiv 按单个 `all` 分组展示 27 个可读分区。显示已选数量/上限与“恢复默认”，已选项再次点击即可取消（包括最后一个），取消到空时提示错误；未选项在达到 20/27 个上限时禁用勾选；分组标题缺少 i18n 文案时回退为分组 ID。
- `stores/collector.ts` 分别保存 `available{Arxiv,Biorxiv}Categories`、`selected{Arxiv,Biorxiv}Categories`、`{arxiv,biorxiv}CategoryGroups`、`{arxiv,biorxiv}CategoryDefaults` 与 `maxSelected{Arxiv,Biorxiv}Categories`，提供 `refresh*Categories`、`save*Categories(quiet?)` 与 `restoreDefault*Categories`；通过 `get_collector_arxiv_categories`/`save_collector_arxiv_categories` 与 `get_collector_biorxiv_categories`/`save_collector_biorxiv_categories` IPC 读写，空选择直接拒绝。
- 设置页进入时加载两类分区，卡分别在对应来源开启时显示（关闭来源保留已保存分区）；选择变更立即自动保存，取消到空时不会提交空选择，点击“立即采集”前仍校验期刊与启用来源的分区非空并强制保存。引导页第 5 步在对应来源开启时显示同款选择器（默认仅看已选），无分区时阻止开始，开始采集前先保存期刊与两类分区再触发采集。

## 进度与调度展示

- `stores/collector.ts` 订阅 `collector-progress` 事件并实时合并线程安全进度快照（阶段、百分比、来源进度、错误）；结束事件去抖刷新最终状态，事件监听不可用时才回退状态轮询。
- `trigger(apply, range?)` 返回是否成功启动，供引导页回滚失败状态；取消/失败保留可见错误。
- `CollectionProgress.vue` 由标题栏与推荐页复用，展示阶段/百分比/当前来源/错误；不阻塞页面操作。
- 设置页“采集时间”卡片默认折叠时展示后端 `schedule` 摘要；状态未加载时回退读取内嵌 `config/collector.json` 的默认时间。

## 测试入口

- `tests/unit/domain/{collectRange,collectorCategories,collectorPresets,format}.test.ts`、`tests/components/{collect-range-picker,journal-picker,collector-category-picker}.test.ts`、`tests/unit/stores/{collector,config}.test.ts`、`tests/pages/{settings,onboarding}.test.ts` 覆盖范围校验、七来源选项与 OpenAlex/Frontiers/MDPI 显示名称、155/27 分区可读名称与搜索、7 方向 31 预设可用性/当前预设识别、期刊与分区搜索/仅看已选/折叠、预设与分区多选及再次点击取消、上下限/恢复默认、空期刊与空分区阻止采集、设置页预设即时保存/匹配高亮/手动编辑清除、引导页显式保存；CSS 测试覆盖设置页扁平预设区与引导窗口主题。

