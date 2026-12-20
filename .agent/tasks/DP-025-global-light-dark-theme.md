---
id: DP-025
title: 全局 light/dark 主题适配
status: done
priority: P1
area: frontend
created: 2026-12-20
dependencies:
  - DP-024
owner: Claude
branch: task/DP-025-global-light-dark-theme
claimed_at: 2026-12-20
---

# DP-025 全局 light/dark 主题适配

## 目标

为 DailyPaper 全部页面、卡片、表单、弹层、提示、引导页与 PDF 阅读器提供统一的 light/dark 主题：跟随系统偏好，可手动切换并持久化；浅色保持现有视觉基线，深色覆盖所有语义颜色、边框、阴影、输入、链接、图标高亮、tooltip、toast 与 PDF 阅读器外壳，同时 PDF 纸面保持原色。

## 范围

1. 全局主题状态与入口：统一主题偏好（system/light/dark 或跟随系统 + 手动切换）、`document.documentElement` 主题标记、持久化与系统主题变化监听；顶部栏图标按钮切换，tooltip/aria-label 提示，不增加冗余说明文字。
2. 样式体系：把 `styles.css` 中的硬编码颜色迁移为语义 CSS 变量，补充深色主题 token；保持浅色像素级基线不变，覆盖所有页面/组件/覆盖层与浏览器的 `color-scheme`。
3. 组件与阅读器：图标高亮色、tooltip、toast、进度条、PDF 阅读器工具栏/侧栏/选区/标注徽标等同步主题；PDF 阅读器移除独立主题状态并跟随全局主题。
4. 验证与文档：后端测试、前端 typecheck/build、真实浏览器 1280px 与 390px 浅/深主题全页面验证（无溢出/Console 错误/关键内容可读），同步任务与分层文档。

## 验收标准

- [x] 顶部栏可切换浅/深主题，首次无本地偏好时跟随 `prefers-color-scheme`，手动选择后刷新保持。
- [x] 全部页面与弹层在深色模式下使用深色背景/浅色文字，所有按钮、输入、select、卡片、tooltip、toast、空状态与错误状态可读；浅色视觉保持原基线。
- [x] PDF 阅读器跟随全局主题，纸面保持白底原色，标注与备注在两种主题下可读。
- [x] 1280px 与 390px 无横向溢出、无 Console 错误；所有测试与构建通过。
- [x] 文档与任务记录同步，仅通过 PR 合并到 main。


## 实现与验证记录

### 实现摘要

- **全局主题状态与入口**：新增 `frontend/src/stores/theme.ts`，维护 `preference`（`system`/`light`/`dark`，存 `localStorage.dailypaper.theme`；旧 `dailypaper.pdfTheme` 自动迁移并移除）、监听 `prefers-color-scheme` 变化、解析 `resolved`（`light`/`dark`），写入 `document.documentElement.dataset.theme` 与 `meta[name="theme-color"]`。`App.vue` 启动时初始化以覆盖首次引导页；`AppTabs.vue` 新增顶部 `#theme-toggle`（太阳/月亮图标，仅 `data-tooltip`/`aria-label`），`index.html` 在挂载前同步已存/系统主题避免浅色闪烁，`html` 与 `:root[data-theme="dark"]` 同步 `color-scheme`。
- **样式语义变量与深色主题**：重构 `frontend/src/styles.css`：`:root` 定义浅色基线 token（原有颜色值保持；新增 input/placeholder/surface/text/shadow/tooltip/toast/badge/app-state 等语义变量），`:root[data-theme="dark"]` 提供深色覆盖；所有页面、卡片、表单、按钮、空/错误状态、进度条、资源面板、tooltip、toast、回到顶部与首次引导颜色均改用变量；`.icon-color-*` 品牌图标悬停色补充深色映射；原生 `select`/`input`/`checkbox`/`color-scheme` 与页面滚动条随之适配。
- **PDF 阅读器联动**：`PdfViewer.vue` 移除独立 `theme` ref、`data-theme` 与 `dailypaper.pdfTheme` 写入，改为使用 `useThemeStore()`；`#pdf-theme-toggle` 调用全局 `toggle()`。`styles.css` 为 `.pdf-overlay` 增加 `--pdf-swatch-border`，深色变量改由 `:root[data-theme="dark"] .pdf-overlay` 驱动，纸面 `--pdf-paper`/`--epdf-page-background` 固定 `#ffffff` 原色。
- **文档**：同步更新 `README.md`、`AGENTS.md`、`docs/README.md`、`docs/architecture/frontend.md`、`docs/features/paper-reading.md`、`docs/features/onboarding-settings.md`、`docs/workflows/verification.md`、本任务与任务索引。

### 验证记录

- 后端测试：`uv run python -m unittest discover -s tests -q` → `Ran 142 tests in 81.810s` / `OK`。
- 前端：`npm run typecheck` 与 `npm run build` 通过。
- 真实浏览器（Headless Chromium 153 + CDP，临时数据目录复制/后端 8766/8767、Vite 5174/5175、Chrome 9224；未修改仓库 `runtime/`）：
  - 系统偏好与持久化：清空本地存储并以 `prefers-color-scheme: dark` 首次加载 → `data-theme=dark`、`color-scheme=dark`、页面背景 `rgb(15,17,16)`、`meta theme-color=#0f1110`；系统偏好实时切换（不刷新）同步更新根主题；顶部 `#theme-toggle` 切换后写入 `dailypaper.theme`，刷新在系统深色下仍保持手动浅色；旧 `dailypaper.pdfTheme=light` 自动迁移为 `dailypaper.theme=light` 并移除旧键；tooltip 文本与图标同步（深色显示“浅色模式”，顶部空间不足时显示在按钮下方，深色 tooltip 反色 `rgb(230,234,230)`/`rgb(20,23,21)`）。
  - 桌面 1280×900 全页面（`/recommend`、`/favorites`、`/daily`、`/preferences`、`/settings`）浅/深主题：均无横向溢出（`scrollWidth - innerWidth = 0`）、无 Console 错误；深色页面背景 `rgb(15,17,16)`、纸面/面板/输入/select/textarea/按钮/资源面板颜色符合深色 token，无残留白底组件与深色文字；tooltip、toast、收藏笔记、关键词聚合条、AI provider 表单、采集期刊列表、采集时间输入、数据目录迁移输入与偏好表单均验证可读；深色图标悬停（PDF 图标 `rgb(58,33,30)`/`rgb(255,138,125)`，保存笔记图标 `rgb(18,48,46)`/`rgb(79,209,191)`）与浅色均使用对应色。
  - PDF 阅读器：深色下 `#pdf-viewer` 无独立 `data-theme`，舞台 `rgb(15,17,16)`、工具栏 `rgb(28,31,29)`、侧栏 `rgb(25,28,26)`、卡片 `rgb(34,38,35)`、输入 `rgb(21,24,22)`/`rgb(241,243,239)`，纸面/`--epdf-page-background` 保持 `#ffffff`；已有 3 条标注与“注”徽标正常显示，选区菜单为深色 `rgb(28,31,29)` 且可读。点击 `#pdf-theme-toggle` 同步切换全局主题并持久化，浅色阅读器工具栏/侧栏/卡片/输入回到基线且纸面仍为白色；关闭后顶部 `#theme-toggle` 状态与持久化一致。
  - 390×844 移动端全页面浅/深主题：均无横向溢出；顶部 5 个页签 + 28px 主题按钮完整落在 14..376px 内；深色无残留白底/深色文字；打开 PDF 深色时工具栏两行高 74px、纸面白色，标注抽屉深色 `rgb(25,28,26)` 宽 330 可开合。
  - 首次引导（临时空后端，通过设置页“重新运行首次引导”重放）：浅色/深色步骤 1–3（数据目录、选择期刊、AI 翻译）背景/卡片/输入/select/按钮/错误提示/进度条均适配；系统偏好由浅切深实时更新；手动浅色持久化在系统深色下保持浅色；390px 深色无溢出。
  - 全流程 `Runtime.exceptionThrown` / console error / log error 均为 0；文档与测试数据仅写入临时目录，未提交或污染仓库 `runtime/`。
