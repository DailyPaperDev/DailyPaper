# 前端架构与 UI 基线

前端位于 `frontend/`，使用 Vue 3 + TypeScript + Pinia + Vue Router + Vite。前端通过 `/api` 与只读/操作 API 交互，不直接访问 SQLite。

## 目录分层

| 目录 | 放什么 |
| --- | --- |
| `src/pages/` | 路由页面：页面级组合、页面专属标题/空状态/统计/表单、路由生命周期；`OnboardingPage.vue` 是应用级引导页 |
| `src/components/` | 可复用且有独立职责的较大 UI 单元 |
| `src/stores/` | Pinia 状态与跨页面业务操作 |
| `src/services/` | `fetch` 与后端 API 操作函数 |
| `src/domain/` | 类型化纯逻辑：排序、搜索、高亮、提示词、签名、provider 预设、解读要点解析 |
| `src/types/` | API 数据模型 TypeScript 类型 |
| `src/router/` | 路由表与导航 |
| `src/composables/` | 可复用组合式函数 |

当前 `components/` 只保留六个组件，不要扩成大量微组件：

- `layout/AppTabs.vue`
- `layout/ToastHost.vue`
- `paper/PaperCard.vue`
- `paper/FavoriteTools.vue`
- `paper/PdfViewer.vue`
- `archive/ArchiveControls.vue`

页面专属的标题、空状态、统计块、按钮、设置表单直接写在对应 `pages` 中；只有跨页面复用或自身构成完整 UI 单元时才新增组件。也不要把完整页面做成一个巨大的 `view` 文件。

## Vue/TypeScript 约定

- 使用 `lang="ts"`，不要新增 `.js` 前端源码；每次改动运行 `npm run typecheck` 保证严格类型检查通过。
- Vue 文件只做逻辑组织、模板组合和展示；关键操作放在 Pinia store 或 `services/*.ts`，长逻辑放在 `domain/*.ts` 或独立 TS 文件，不要在一个 `.vue` 中堆出大段实现。
- 新 API 操作先加到 `src/services/`，再在 Pinia store 中调用；组件不直接拼 API URL。
- 页面级生命周期、标题、空状态留在页面；跨页面状态/操作留在 store。
- 现有组件、页面、store、service 或路径调整后，同步更新本文件、对应 `docs/features/*.md`、`README.md` 与 `AGENTS.md` 文件索引。

## 路由与页签

当前页签和路由是 UI 基线的一部分，必须保留：

| 路由 | 页面 | 说明 |
| --- | --- | --- |
| `/recommend` | `RecommendPage.vue` | 每日推荐、分组与评分 |
| `/favorites` | `FavoritesPage.vue` | 收藏夹、笔记、PDF/工具 |
| `/daily/:date?` | `DailyArchivePage.vue` | 日报归档与按日期浏览 |
| `/preferences` | `PreferencesPage.vue` | 评分统计、推荐偏好、评分档案 |
| `/settings` | `SettingsPage.vue` | 论文采集、AI 翻译、本地数据设置 |
| `/YYYY-MM-DD/` | 重定向 | 旧链接重定向到 `/daily/YYYY-MM-DD` |
| 应用级 | `OnboardingPage.vue` | 首次引导不新增路由，由 `App.vue` 按状态渲染 |
| 覆盖层 | `PdfViewer.vue` | 本地 PDF 查看器由 `ui.pdfViewerId` 控制，不新增路由、不改变页签 |

## UI 视觉基线

当前 UI 是已确认的基线，**除非用户明确要求视觉改版，否则不要改变外观**：

- 保持浅色、内容优先、单列居中卡片、绿色强调色、sticky 顶部页签的现有视觉语言。
- 不要引入新的设计系统、Tailwind、组件库或全局样式框架。
- `frontend/src/styles.css` 是样式的唯一来源；不要重写颜色、字体、间距、边框、圆角、阴影、响应式断点或布局结构。
- 保留现有模板类名、ID、`data-*` 属性和用户可见文案，例如 `recommend-view`、`recommend-title`、`daily-date-select`、`paper-list`、`paper-entry`、`rate-btn`、`fav-btn`、`toast`、`recommend-empty`。自动化检查和其他页面可能依赖它们。
- 改 UI 相关代码后，必须用真实浏览器核对桌面宽度（约 1280px）与约 390px 移动宽度，确认视觉和交互没有回归；不能只凭 `vite build` 判断 UI 正常。

## 功能行为与不变量

具体交互不变量按功能记录，不在本文件重复：

- 推荐排序冻结、评分不重排、归档、偏好与 AI 推荐：见 [recommendations.md](../features/recommendations.md)。
- 统一论文卡片、翻译、AI 方法与贡献解读、补充材料、收藏/PDF 查看器：见 [paper-reading.md](../features/paper-reading.md)。
- 首次启动引导、精简设置、AI provider 与数据目录迁移界面：见 [onboarding-settings.md](../features/onboarding-settings.md)。
- 采集进度、来源状态与多时间点调度 UI：见 [collection.md](../features/collection.md)。
