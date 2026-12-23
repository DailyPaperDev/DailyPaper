---
id: DP-032
title: 使用 vue-i18n 完成所有页面中英文适配
status: done
priority: P1
area: i18n
created: 2026-12-23
dependencies:
  - DP-031
owner: dwpeng
branch: task/DP-032-i18n-zh-en
claimed_at: 2026-12-23
---

# DP-032 使用 vue-i18n 完成所有页面中英文适配

## 目标

引入 `vue-i18n`，建立完整的中英文语言包与响应式 locale 切换机制，使桌面端所有页面、组件、弹层、tooltip、状态提示与配置项文案均随现有语言设置（中文 / English）即时切换，并保持浅/深色主题、独立引导窗口与 PDF 独立窗口一致。

## 范围

1. 安装并配置 `vue-i18n`（Composition API、非 legacy、默认 `zh-CN`，语言包覆盖 `zh-CN` / `en-US`）。
2. 建立语言包目录（如 `src/i18n/`）：按页面/功能组织中文与英文消息；接入配置中心 `general.language` 与 `applyConfig`/`chooseLanguage`，同时更新 `document.documentElement.lang` 与 i18n locale，持久化后重启恢复，实时切换无需刷新。
3. 覆盖所有页面与组件模板中的可见文案：应用壳/标题栏/侧栏、每日推荐、论文池、收藏夹、设置、独立 PDF 窗口、首次引导；统一下拉、空状态、placeholder、按钮、tooltip、aria-label、title、候选项。
4. 覆盖前端生成的状态/错误/toast/动态文案（stores、services、domain）：推荐理由/维度标签、评分标签、PDF 阅读与标注、采集进度、AI 功能、更新检查/下载、引导错误、论文卡片状态与相对/日期格式化，避免英文模式下残留中文。
5. 保持既有 URL 参数协议兼容（如 `section`/`sheet`/`sort` 等稳定标识不翻译）；后端数据/论文内容不翻译；语言切换时保留当前页面、筛选、分页、展开态与打开的面板。
6. 补充/更新测试、文档（README、AGENTS、docs/architecture/frontend.md、docs/features/onboarding-settings.md、docs/features/paper-reading.md、docs/features/recommendations.md、docs/features/collection.md 等）与任务记录。

## 验收标准

- [x] `vue-i18n` 已接入并在启动时根据配置初始化，设置页/引导页切换中文/English 即时生效并持久化。
- [x] 每个页面与所有可见组件、弹层、tooltip、placeholder、aria-label、空状态均为中英文双语。
- [x] 动态状态、toast、错误、推荐维度/理由标签、PDF 标注/备注/页码、更新提示均随语言切换。
- [x] 中文模式无英文硬编码残留（合理的专有名词/论文内容/DOI/模型名除外），英文模式无中文界面文案残留（论文原文内容除外）。
- [x] `npm run typecheck`、`npm run build`、相关测试及 `git diff --check` 通过；文档同步更新。

## 实现记录

- **国际化**：引入 `vue-i18n` 11（`src/i18n/index.ts` 与 `messages/{zh-CN,en-US}.ts`、`modules/{paper,pdf,settings,onboarding,stores,domain,poolPages}.ts`），覆盖所有页面、组件、弹层、tooltip、错误/状态/toast 与 aria 文案；`setAppLocale` 同步 `document.documentElement.lang`/`data-language`，配置中心 `general.language` 切换即时生效并持久化。
- **启动与资源加载**：`index.html` 增加主题化内联 splash；`main.ts` 在挂载前并行加载 runtime info、配置中心、bootstrap/引导状态、初始路由 chunk 与根组件，挂载后替换 splash；页面首屏空态防闪烁。
- **PDF 多标签保活**：`App.vue` 按 `ui.pdfTabIds` 常驻渲染独立 `PdfViewer` 实例并以 `active` 控制可见性；`PdfViewer` 隔离隐藏实例的快捷键/全屏/URL/DOM ID/全局样式；`stores/pdf.ts` 改为按论文隔离的 `annotationCache`；`PdfToolbarControls`/`PdfPageInput` 支持活动实例隔离。
- **PDF 元信息与缩放 UI**：后端新增 `dailypaper-pdf/src/metadata.rs`（`pdfium-render` 读取文档元信息并串行化 PDFium 调用）、`PdfService::pdf_file_metadata`、IPC `get_pdf_metadata` 与集成测试；前端工具栏最右新增 info 按钮与元信息弹窗（loading/失败重试/空态/Escape/遮罩关闭）；移除工具栏上一页/下一页和缩放组，新增左下角半透明缩放胶囊，支持 hover/focus 不透明与点击百分比恢复 100%；移除缩略图边界 tooltip、默认不打开标注面板、移除工具栏数字角标。
- **卡片与 tooltip**：英文卡片标签使用 `Abs.`/`Meth.`/`Contrib.` 简写并收窄标签列，hover 经 `data-tooltip` 显示完整英文；全局 tooltip 增加 hover 延迟（初始 2000ms，用户后续手动调整为 1000ms），移出/按下/滚动/Escape 取消，键盘 focus-visible 保持即时。
- **文档**：同步更新 `README.md`、`AGENTS.md`、`docs/architecture/{frontend,backend}.md`、`docs/features/{paper-reading,onboarding-settings}.md`、`docs/workflows/verification.md`、本任务记录与任务索引。

## 验证记录

- `npm run typecheck`、`npm run build` 通过；`git diff --check` 通过。
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过；`env -u ALL_PROXY -u HTTP_PROXY -u HTTPS_PROXY -u http_proxy -u https_proxy -u all_proxy cargo test --workspace --offline` 全部通过（`dailypaper-pdf --test metadata` 2 passed；`ALL_PROXY` 存在时本地 mock HTTP 测试会被代理劫持，已在验证命令中清除）。
- 真实桌面窗口（临时数据目录开发实例）验证：中英文切换与标签简写/2 秒 tooltip（1 秒不显示、3 秒显示 `Abstract`）；打开 PDF 点击 info 显示后端提取的 PDF metadata 弹窗；点击缩放 + 到 125% 后点击中间百分比恢复 100%；多 PDF 标签与状态切换正常；临时数据目录与后台开发实例在收尾时恢复/停止。
