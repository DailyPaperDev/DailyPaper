# 前端分层：论文采集与调度

覆盖 `components/collector/CollectRangePicker.vue`、`components/ui/CollectionProgress.vue`、`stores/collector.ts`、`domain/collectRange.ts`、`i18n/modules/collector.ts` 及其在设置页/引导页的接入。行为约束见 [collection.md](../../features/collection.md)。

## 采集范围选择

- `domain/collectRange.ts` 提供 `CollectRangeValue`（最近天数 `days` / 自定义起止 `custom`）、`7/30/90/180` 快捷预设、`3650` 天上限、`collectRangeError`、`collectRangePreview`（按 Asia/Shanghai 今天计算）与 `collectRangeRequest`（构造 `{ days }` 或 `{ since, until }`）。
- `CollectRangePicker.vue` 提供模式切换、快捷天数、可编辑天数、自定义起止日期、实时范围摘要与去重提示；支持 disabled、`aria-pressed`/`aria-live`、中英文文案，以及设置页 light/dark 与引导窗口 `--ob-*` 主题。
- `SettingsPage` 采集分区的“采集范围”卡片与 `OnboardingPage` 第 4 步复用同一组件；点击“立即采集”前校验范围，经 `collector.trigger(true, range)` 透传 `range`；非法范围阻止触发并显示错误。
- 来源开关与期刊勾选在设置页立即保存；并发/篇数与调度时间仅在 `change`（失焦或回车）时保存，不做输入期间的定时保存；引导页仅显式点击“开始采集”才触发，不自动采集。

## 进度与调度展示

- `stores/collector.ts` 订阅 `collector-progress` 事件并实时合并线程安全进度快照（阶段、百分比、来源进度、错误）；结束事件去抖刷新最终状态，事件监听不可用时才回退状态轮询。
- `trigger(apply, range?)` 返回是否成功启动，供引导页回滚失败状态；取消/失败保留可见错误。
- `CollectionProgress.vue` 由标题栏与推荐页复用，展示阶段/百分比/当前来源/错误；不阻塞页面操作。
- 设置页“采集时间”卡片默认折叠时展示后端 `schedule` 摘要；状态未加载时回退读取内嵌 `config/collector.json` 的默认时间。

## 测试入口

- `tests/unit/domain/collectRange.test.ts`、`tests/components/collect-range-picker.test.ts`、`tests/unit/stores/collector.test.ts`、`tests/pages/settings.test.ts` 与 `tests/pages/onboarding.test.ts` 覆盖范围校验、触发透传、实时进度与事件回退；CSS 测试覆盖引导窗口主题。

