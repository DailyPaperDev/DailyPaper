---
id: DP-037
title: 前端组件库化与前后端死代码清理
status: done
priority: P0
area: refactor
created: 2026-12-24
dependencies:
  - DP-036
owner: dwpeng
branch: task/DP-037-code-slimming
claimed_at: 2026-12-24
---

# DP-037 前端组件库化与前后端死代码清理

## 目标

1. 以组件库视角重构前端：抽取可复用 UI 基础组件与组合式 API，收敛重复的模板、交互与样式逻辑，避免过度拆分。
2. 移除前后端不再使用的代码、接口、类型、样式与逻辑。
3. 在保持现有功能与视觉/交互行为的前提下，显著降低代码量（初始目标至少净减少 30%，实际见“代码量统计”；本轮先完成组件库化与可安全删除的死代码/重复实现清理）。

## 范围

- 前端：公共 UI 组件（Icon/IconButton/Modal/Switch/ToggleRow/PagerBar/CollectionProgress 等）、设置/引导共享 ProviderForm/JournalPicker、Library/Paper/PDF 拆分、组件复用、逻辑层死代码与未使用文案清理、CSS 去重精简。
- 后端：遗留导入与无入口备份模块、无调用 IPC 命令及专属存储逻辑、重复辅助/权限实现收拢、依赖清理。
- 文档：按 `docs/README.md` 更新矩阵同步架构/功能/验证文档。

## 实现

### 前端组件库与组合式 API

- 新增 `components/ui/AppIcon.vue`（统一 `iconSvg` 渲染、旋转/展开状态与装饰性 aria），替换各组件内联 `v-html` span；`IconButton.vue`（图标按钮统一 active/disabled/tooltip/label 与 attrs 透传）、`AppModal.vue`（Teleport、Escape/遮罩关闭、Tab 焦点循环、busy 保护与插槽）、`AppSwitch.vue`（统一开关控件）、`ToggleRow.vue`（基于 AppSwitch 的设置开关行）、`PagerBar.vue` + `pager.ts`（统一分页栏/每页数量）、`CollectionProgress.vue`（标题栏/推荐页共享采集进度）。
- `ConfirmDialog.vue`、`LibraryDuplicateDialog.vue` 复用 `AppModal`；`PaperCard`/`FavoriteTools`/`LibraryDetailsPanel`/`LibraryPage` 的重复图标按钮改用 `IconButton`，设置页迁移进度块复用 `CollectionProgress`。
- 新增 `composables/useProviderForm.ts` + `components/settings/{ProviderForm,JournalPicker,sources.ts}` 统一设置页/引导页 provider 与期刊选择；新增 `useLibraryColumns.ts` 管理 Library 列可见性、宽度持久化、拖拽调宽/双击自适应与排序；新增 `useLibraryImport.ts` 管理 Library PDF 导入、重复确认弹窗与拖拽批量导入；`domain/library.ts` 抽取作者/期刊/DOI/日期规范化；`PdfMetadataDialog.vue` 从 `PdfViewer.vue` 拆出元信息弹窗。
- 删除已无路由/引用的 `pages/PreferencesPage.vue` 与重复的 `components/paper/IconGlyph.vue`。
- 清理 `services/desktop.ts`、功能 service、`types/api.ts`、stores、domain 与 i18n 中未使用类型/字段/导出/文案键；删除前端未消费的 IPC 封装（legacy 导入、collector schedule/history、ai settings、library lookup metadata、local PDFs 列表等）。

### 样式

- 全量清理重构后失效的原生 `select`/`contenteditable` 规则、无引用 CSS 变量与重复规则块，合并 light/dark 相同的 PDF 主题变量；CSS 由 11,280 行减至 8,106 行（-28.1%）。

### 后端

- 删除 `dailypaper-storage/src/backup.rs`、`legacy_import/`、`dailypaper-api/src/import.rs` 及对应测试；删除无调用 IPC 命令（`get_keywords`、`get_recommendation_profile`、`list_favorites`、`list_feedback_archives`、`reset_feedback`、`save_feedback_bulk`、`get_collector_schedule`、`get_collector_history`、`get_ai_settings`、`library_lookup_metadata`、`list_local_pdfs`）与响应中前端未消费字段；精简 `SetupStatusResponse`/`PathsResponse`/`PdfMetadataResponse`/`RecommendationAiStatus`。
- 删除死存储逻辑（反馈批量/重置、`existing_preprint_paper_keys`、未用来源查询、`write_private_text`、collector 历史快照等）；新增 `paper_aliases.rs` 共享别名/去重辅助；合并重复 `PaperLink` 类型、推荐偏好规范化与文件权限 helper（统一到 `dailypaper-paths`）；PDF 改用 storage DOI 规范化；storage 重复存在性/时间 SQL 收敛到 `sql.rs`。
- 清理依赖：移除未使用 `unicode-normalization`、storage `sha2`/`zip`；`tempfile` 与 recommend `serde_json` 移入 dev-dependencies；更新 `Cargo.lock`。

### 文档

- 已同步：`docs/README.md`、`docs/architecture/frontend.md`、`docs/architecture/backend.md`、`docs/architecture/data.md`、`docs/architecture/overview.md`、`docs/features/{data-management,recommendations,collection,library,paper-reading}.md`、`docs/workflows/verification.md`、`README.md`、`AGENTS.md`、`.agent/tasks/README.md`。

## 代码量统计（相对 main 基线 `3775020`）

| 分组 | 基线 | 当前 | 净变化 | 比例 |
| --- | ---: | ---: | ---: | ---: |
| 前端 `src/**` | 31,810 | 27,938 | -3,872 | -12.17% |
| 其中 CSS | 11,280 | 8,240 | -3,040 | -26.95% |
| 其中 Vue | 10,227 | 9,131 | -1,096 | -10.72% |
| 其中 TS | 10,303 | 10,567 | +264 | +2.56%（拆分出 composables/domain 共享模块） |
| Rust 非测试源码 | 27,316 | 24,968 | -2,348 | -8.60% |
| Rust 测试 | 13,550 | 12,778 | -772 | -5.70% |
| **合计** | **72,676** | **65,684** | **-6,992** | **-9.62%** |

说明：初始“仅删代码至少 30%”目标未达成；本轮实际净减少 9.62%，减少全部来自删除死代码/重复实现/无效 CSS 与抽取共享模块，没有做多行合并成一行的格式压缩。若需达到 30% 需进一步做结构性重写或删减功能/测试，另行评估。

## 验证

- 前端：`npm run typecheck`（含 tests 与 vitest.config.ts）通过、`npm run build` 通过、`npm test` 通过（60 个文件 / 815 项：CSS 128、组件 151、页面 75、逻辑/stores 461）、`npm run test:css` 通过、`npx vue-tsc --noEmit --noUnusedLocals --noUnusedParameters` 仅剩 6 个模板字符串 ref 的已知 TS6133 误报；`git diff --check` 通过。
- CSS 回归审计：修复误删的侧栏折叠 52px 宽度变量与更新胶囊 `position: relative`、引导窗口 `html.onboarding-window-mode` 根尺寸/`body` 重置、偏好输入宽度与错误/危险状态、清空评分 armed 状态、评分档案删除 armed/hover 状态、Library 详情新建分组/添加 PDF/关闭/展开/附件删除/空态按钮样式、PDF 错误提示与删除按钮危险样式、分页标签颜色与引导表单细节。
- 后端：清除代理后 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings`、`cargo test --workspace --offline`、`cargo check --workspace --all-targets --offline --locked` 全部通过。
- 前端测试新增（`tests/css`、`tests/components`、`tests/pages`、`tests/unit`，Vitest + @vue/test-utils + happy-dom + PostCSS/Vite CSS 管线；依赖 `vitest`、`@vue/test-utils`、`happy-dom`、`postcss` 记录在 `package.json`/lockfile）。
- 测试驱动发现并修复：`PdfPageInput` Enter 后紧随 blur 导致重复 emit；`domain/insights` bullet 正则误吞 Markdown 双星加粗；`stores/config` 初始化加载/自启同步后未更新回滚基准；Library 附件悬停、详情信息按钮激活、分页、空态与 archive 首项边线级联被 `ui-kit` 覆盖。
- 未执行真实桌面 GUI 手工冒烟（Tauri 开发窗口已启动供手动检查；EmbedPDF/真实 Tauri 事件桥在测试中使用 stub/mock）。

## 验收标准

- [x] 公共组件/组合式 API 被实际复用，行为保持不变。
- [x] 移除不可达/无用前后端代码与外设接口。
- [x] `npm run typecheck`、`npm run build`、`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings`、清除代理后的 `cargo test --workspace --offline`、`git diff --check` 通过。
- [x] 统计并记录代码量净减少（实际 -9.85%，未达到 30% 初始目标）。
