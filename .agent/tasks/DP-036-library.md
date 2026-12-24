---
id: DP-036
title: Zotero 风格文献库 Library 与推荐/论文池合并
status: done
priority: P0
area: library
created: 2026-12-24
dependencies:
  - DP-028
  - DP-030
  - DP-031
  - DP-033
owner: dwpeng
branch: task/DP-036-library
claimed_at: 2026-12-24
---

# DP-036 Zotero 风格文献库 Library 与推荐/论文池合并

## 目标

1. 将现有“每日推荐”和“论文池”合并到推荐页面，通过页面内开关在“推荐 / 论文池”之间切换，移除独立论文池导航页（兼容旧路由与 URL 参数）。
2. 新增 Zotero 风格文献管理 Library：支持添加 PDF（自动搜索/确认元信息）、按 DOI 自动添加论文并自动下载开放获取 PDF、单篇论文多个 PDF 附件、分组（collection）、标签管理、库内搜索/筛选/排序，并复用现有论文卡片、PDF 阅读器与采集/存储/网络基础设施。
3. 保持与其他页面一致的扁平控件风格、中英文文案、light/dark 与窄窗口布局；同步架构/功能/验证文档与离线 Rust 测试。

## 拆分计划

1. 数据层与 Rust 存储：schema migration、library collections/tags/attachments、library 论文/附件/分组/标签 CRUD、分页查询、DOI 元信息与 PDF 导入/自动下载服务及 IPC。
2. 前端基础设施：types/services/store、Library API 封装、PDF 读取/多附件打开适配。
3. 推荐页合并：推荐/论文池页内开关、URL 同步、导航调整与旧 `/daily` 兼容。
4. Library 页面与组件：分组/标签侧栏、搜索筛选、Library 专用双列卡片（复用 PaperCard 的元信息/交互风格与统一控件）、PDF/DOI 导入与元信息确认、多 PDF 管理。
5. 文档、测试与最终验证。

## 验收标准

- [x] 推荐页面可在“推荐 / 论文池”间即时切换，导航不再出现独立论文池项，旧链接仍可访问。
- [x] Library 页面支持添加 PDF 并自动匹配/展示元信息，支持多个 PDF 附件关联同一论文并可分别打开/删除。
- [x] 支持输入 DOI 自动抓取元信息入库并自动尝试下载开放获取 PDF。
- [x] 支持分组创建/重命名/删除与论文加入/移出分组；支持标签添加/移除与按分组/标签/搜索筛选。
- [x] 中英文、light/dark、窄窗口可用；离线 Rust 测试与前端 typecheck/build 通过；文档同步。

## 实现记录

- 提交拆分为：`2a68239`（认领与 Draft PR #30）、`db5c919`（storage `0004_library.sql`/`library.rs` 与 7 项离线测试）、`2b9f882`（PDF Crossref `paper_metadata.rs` + `dailypaper-api/library.rs` 命令与 `pdf_window` 附件路由）、`185dd62`（Library 页面/组件/store/services/i18n/样式、推荐/论文池合并与文档初稿）；后续提交补充对话框权限、桌面验证修复、架构/功能/任务文档与最终验证。
- 数据层：新增 `library_collections`/`library_collection_papers`/`library_tags`/`library_paper_tags`/`library_attachments`；`upsert_library_paper` 按 DOI 去重、无 DOI 合成 `local:`、同步作者/关键词来源；`library_page` 支持搜索/分组/标签/排序/分页。
- 元信息与附件：`paper_metadata.rs` 经 `SharedClient` 调用 Crossref；`library.rs` 实现 PDF 校验/复制到 `pdfs/library/<safe_file_name(attachment_id)>`、Crossref 查找、DOI 导入+开放获取候选链下载、附件字节/元信息读取与删除；`PdfWindowView` 增加 `attachment_id`/`pdfAttachment`。
- 前端：新增 `LibraryPage.vue`、`LibraryCard.vue`、`stores/library.ts`、`services/library.ts`、`i18n/modules/library.ts`、`styles/library.css` 与 `library` 图标；`PdfViewer`/`PdfWindowPage`/`ui` store/URL 同步支持按论文选择 Library 附件并在分离还原时保持；推荐页内嵌 `PoolView.vue`，旧 `/daily`/`/pool`/日期路由重定向，`PaperCard` 聚合筛选改为推荐页论文池视图；`capabilities/default.json` 增加 `dialog:allow-confirm`/`dialog:allow-message` 以正常显示原生确认框（后续收尾已改为应用内 `ConfirmDialog`）。
- 文档：新增 `docs/features/library.md`；同步 `README.md`、`AGENTS.md`、`docs/README.md`、`docs/architecture/{overview,backend,frontend,data}.md`、`docs/features/{recommendations,paper-reading}.md` 与 `docs/workflows/verification.md`。
- PDF 去重与重复提醒：新增 `0006_paper_aliases.sql` 与规范化函数（DOI/标题/相似度/预印本识别）；`find_library_duplicates` 仅在 Library 成员内匹配并返回候选/匹配原因/附件/分组；`upsert_library_paper` 按 DOI/别名/标题去重，预印本与期刊版本自动合并时以期刊为准并保留旧别名；`update_library_paper_metadata` 替换时更新元信息并保留别名；`library_import_pdf` 支持 `decision`（`new`/`addToPaper`/`replaceAttachment`）、复用已解析元数据与 `needsConfirmation` 响应，核心逻辑抽出为可测试的 `import_library_pdf_with_service`；新增 `LibraryDuplicateDialog` 与 `LibraryPage` 重复处理流程（打开详情跳转、替换附件并删除旧文件、追加附件、仍然新增、拖拽批量暂停/跳过统计）；采集器按可升级预印本键放行期刊版本并在 `apply_collection_batch` 中合并升级；新增 storage/collector/API 离线测试并同步文档。
- 后续演进（DP-036 收尾）：Library 改为 Zotero 风格三栏列表，新增 `0005_library_membership.sql` 库成员表使 Library 与论文池分离；`library_page` 支持 `authors/journal` 及 `_asc/_desc` 双向排序并返回 `volume/issue/pages`；`LibraryPage.vue` 支持列选择、拖拽列宽+相邻列补偿、双击自动适配/还原、选中列按比例撑满、横向滚动条、行单击详情/双击打开首个 PDF、右键 `ContextMenu`（打开 PDF/添加分组/标签/添加 PDF）、拖入与顶部添加 PDF 自动归入当前分组、事件委托与双击判定修复列变化导致的双击失效；`LibraryDetailsPanel.vue` 替代 `LibraryCard.vue`（标题/作者/摘要/链接 5 行折叠+icon 展开、摘要后彩色翻译 icon、PaperCard 风格资源链接图标与分组浮层、右上角详细信息开关显示卷期/页码/添加日期、新建分组、多标签输入）；新增全局 `ConfirmDialog`/`confirm` store 替换全站 `window.confirm`；`PaperCard` 底部新增发送到 Library 按钮（多分组下拉、复制已有本地 PDF）及后端 `library_send_paper`；`library_import_pdf` 支持 `collectionId` 归组；`src-tauri/src/lib.rs` 拦截主窗口 `CloseRequested`，配合标题栏关闭在最小化到托盘启用时隐藏而非退出；清理未引用 `LibraryCard.vue`。

## 验证记录

- `npm run typecheck`、`npm run build`、`git diff --check` 通过。
- 去重回归：`cargo test -p dailypaper-storage --test library --test collection`（12 + 4）、`cargo test -p dailypaper-collector`（含预印本升级测试）、`cargo test -p dailypaper-api --test library`（2 个导入/替换集成测试）通过；前端 `npm run typecheck`、`npm run build` 通过。
- 收尾回归：`npm run typecheck`、`npm run build`、`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings`、清除代理的 `cargo test --workspace --offline` 通过；真实桌面验证三栏列表默认列撑满/列选择/排序/双击自动适配、详情折叠与展开 icon 保留/详细信息开关、右键菜单与多标签输入、`ConfirmDialog` 取消与确认、双击行打开 PDF、拖入/顶部添加归入当前分组、PaperCard 发送按钮、开启最小化到托盘点击关闭后进程存活仅隐藏窗口。
- `cargo fmt --all -- --check`、`cargo check --workspace --all-targets --offline`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过；清除 proxy 环境变量的 `cargo test --workspace --offline` 全部通过（storage library 7、pdf paper_metadata 4、api pdf_window 6 等）。
- 真实桌面（1360×900 / 1024×768，light/dark）：导航推荐/收藏/Library、推荐↔论文池切换（旧 `/daily`/`/pool`/日期路由重定向由 `router/index.ts` 配置并经类型检查/构建验证，未在桌面内直接导航旧 hash）；Library 分组创建/加入/移除、标签添加/筛选/移除、搜索、摘要展开、多 PDF 导入/打开/元信息/独立窗口分离还原/原生确认删除、全局 PDF 导入内嵌元信息回退、重启持久化均验证；离线 DOI 添加返回安全错误提示且保留输入。联网 DOI 自动下载未在当前无外网环境实测，由 mock HTTP 元信息测试与现有开放获取下载测试覆盖协议层。测试产生的 runtime 记录与附件文件已清理，未提交私有数据。
