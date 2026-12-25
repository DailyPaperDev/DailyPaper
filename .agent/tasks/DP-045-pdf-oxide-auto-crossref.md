---
id: DP-045
title: PDF 解析切换 pdf_oxide 与 Library 入库自动 CrossRef 刷新
status: done
priority: P1
area: backend
created: 2026-12-25
dependencies:
  - DP-036
  - DP-039
  - DP-044
owner: dwpeng
branch: task/DP-045-pdf-oxide-auto-crossref
claimed_at: 2026-12-25
---

# DP-045 PDF 解析切换 pdf_oxide 与 Library 入库自动 CrossRef 刷新

## 目标

1. 使用 `pdf_oxide` 作为后端 PDF 解析引擎，替换 `pdf4rag`/`pdfium-render`，修复 `runtime/pdfs/s41586-026-11434-2.pdf` 等 PDF 的元信息解析与全文解析。
2. 所有进入 Library 的论文（PDF 导入、DOI 添加、从推荐/收藏发送到 Library 等）在入库后自动通过 CrossRef 查询并用返回元信息更新对应数据库字段（标题、作者、期刊、发表日期、摘要、DOI、链接、关键词、卷期页码等）；查询失败时保留已导入信息且不阻断入库。

## 范围

- `src-tauri/Cargo.toml`、`src-tauri/Cargo.lock`、`crates/dailypaper-pdf/Cargo.toml`：引入 `pdf_oxide`，移除 `pdf4rag`/`pdfium-render`。
- `crates/dailypaper-pdf/src/{metadata,fulltext,fulltext_service,lib}.rs`：使用 `pdf_oxide` 提取文档元信息（含 XMP/Info 自定义 DOI）与 Markdown 全文，更新全文缓存解析器标识。
- `crates/dailypaper-api/src/library.rs`：PDF 导入、DOI 添加、发送论文到 Library 后自动 CrossRef 刷新并更新数据库字段。
- 后端测试、文档与任务记录。

## 验收标准

- `extract_pdf_metadata` 可解析目标 Nature PDF 的标题、作者、DOI、日期、页数等元信息；`parse_pdf_to_markdown` 可提取完整正文 Markdown。
- 所有 Library 入库路径成功后自动执行 CrossRef 刷新并用返回元信息更新数据库；查询失败不影响入库。
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings`、`cargo test --workspace --offline`（清代理）与 `git diff --check` 通过；文档已同步。

## 实现

- **PDF 解析后端**：`src-tauri/Cargo.toml`/`dailypaper-pdf/Cargo.toml` 移除 `pdf4rag`、`pdfium-render`，新增 `pdf_oxide 0.3.80`（`default-features = false`，开启 `legacy-crypto`）；`metadata.rs` 使用 `PdfDocument::open`/`effective_metadata()` 读取合并后的 Info/XMP 元信息并新增 `doi` 字段（扫描 Info 自定义项、`prism:doi`/`pdfx:doi`/`crossmark:DOI`/`dc:identifier` 等 XMP 属性及自定义属性）；`fulltext.rs` 使用 `to_markdown_all` 输出 Markdown 并将图片写入 `extracted_assets/`；移除进程级 PDFIUM 锁；`fulltext_service.rs` 解析器标识更新为 `pdf_oxide`/`0.3.80`。
- **入库自动 CrossRef**：`library.rs` 新增 `import_library_pdf_with_service_and_lookup`、`library_add_by_doi_with_service_and_lookup`、`library_send_paper_with_service_and_lookup` 与 `resolve_pdf_metadata_with_lookup`；PDF 导入（新增/追加/替换/直接挂附件）、DOI 添加（对已有非 Library 采集论文强制刷新全部字段）、发送到 Library 成功后自动按 DOI/标题查 CrossRef 并用 `refresh_library_paper_metadata` 更新论文与来源字段；查询失败忽略刷新不阻断入库；`resolve_pdf_metadata` 优先采用 PDF 提取的 DOI。
- **元信息字段扩展**：依据 CrossRef/OpenAlex 实际响应，新增 `issn`（写入 `paper_sources.issn`）、`publisher`、`article_type`、`language`、`published_online`、`published_print`、`author_links`（作者名 + ORCID 链接）与 `references`（DOI/题目/题录/期刊/年份/卷期页/URL）；`reference.title` 优先取 CrossRef `article-title`，缺失时从 `unstructured` 引文解析题目；保存于 `paper_sources.extra_json` 并通过 `LibraryPaperItem` 返回；CrossRef `select` 扩展可查询字段、`page` 缺失回退 `article-number`、OpenAlex 回退映射对应字段与 `referenced_works`。
- **详情面板与菜单**：`LibraryDetailsPanel.vue` 作者行按个人主页/ORCID 渲染可点击链接；详细信息展开卷/期/页码/ISSN/出版商/文献类型/语言/在线与印刷发表日期/关键词/添加日期；参考文献始终默认显示（不依赖详细信息开关），默认前三篇并可展开全部/收起，每条前显示从 `1.` 开始的顺序编号并仅展示题目与期刊，有链接时题目本身点击跳转（不单独显示 DOI 链接文本），旧记录缺 `title` 时前端同样从 `unstructured` 解析题目并过滤无题目的裸链接引用；右键菜单文案改为“更新元信息”/“Update metadata”。
- **详情面板拖拽调宽**：详情面板左侧边界 resizer（`role="separator"`）在 260–640px 间拖动调整宽度，持久化 `dailypaper.libraryDetailsWidth`，拖拽时添加 `html.library-details-resizing`，双击恢复响应式默认宽度；侧栏折叠与详情宽度互不影响；`i18n/modules/library.ts` 增加 `detailsResizeAria`。
- **右键菜单与取消嵌套/拖拽分组**：最终需求不支持分组嵌套与拖拽分组；曾尝试的 `0008_nested_library_collections.sql`（`library_collections.parent_id` 外键与索引、嵌套创建/移动命令、前端嵌套树与拖拽）已全部移除，并新增 `0009_revert_nested_library_collections.sql` 删除 `parent_id` 索引与列（保留 `0008` 以兼容已应用迁移的本地数据库）。前端侧栏分组/标签移除悬停三点按钮与内联菜单，改用右键 `ContextMenu`：分组仅重命名/删除、标签重命名/删除，分组保持单层。
- **分组彩色图标**：新增迁移 `0010_library_collection_icons.sql`（`library_collections.icon` 默认 `folder`）；后端 `set_library_collection_icon`/`library_set_collection_icon` 按 20 种白名单校验图标，创建默认 `folder`、重命名保留图标；前端 `domain/libraryIcons.ts` 增加含原子/DNA/望远镜/试管等科研图标的彩色调色板与 `CollectionIconPicker` 紧凑弹窗（无说明文字、5 列 38px 小图标），侧栏分组与行右键分组列表渲染对应彩色图标，分组右键菜单“更换图标”打开网格点击保存；更新存储/页面/单元/CSS 测试与文档。
- **Library 分页阈值**：Library 固定每页 50 篇（`LIBRARY_PAGE_SIZE = 50`，`usePagedRequest` 支持固定 `pageSize`）；列表总数不超过 50 时隐藏分页栏，仅超过 50 篇时显示简洁分页栏（无每页数量选择器）；Library URL 不再读写 `pageSize`，旧链接中的 `pageSize` 被忽略并清理。
- **测试**：`dailypaper-pdf` 更新全文缓存解析器断言，新增 XMP 标题/作者/主题/`prism:doi` 与 Info `/doi` 元信息解析测试；`dailypaper-pdf/tests/paper_metadata.rs` 覆盖 CrossRef/OpenAlex 新字段、作者 ORCID 与参考文献题目解析（含 `article-title`、`et al.`、单个/多个/机构作者与期刊缩写格式）；`dailypaper-api/tests/library.rs` 新增 PDF 提取 DOI 优先查询、PDF 导入/DOI 添加/发送到 Library 自动刷新全部字段（标题/作者与链接/期刊/ISSN/出版商/文献类型/语言/日期/摘要/DOI/链接/关键词/卷期页码/参考文献）以及查询失败不阻断发送的离线测试；前端组件测试覆盖作者外链、详细信息字段、参考文献默认显示题目与期刊及前三篇展开/收起，页面测试覆盖菜单“更新元信息”、详情面板边界拖拽调宽、分组/标签右键菜单，以及 `≤50` 隐藏分页/`>50` 显示分页，CSS 测试覆盖详情 resizer 与右键菜单项样式。

## 验证

- 后端：`cargo fmt --all -- --check`、清除代理后的 `cargo clippy --workspace --all-targets --offline -- -D warnings`、`cargo test --workspace --offline`、`git diff --check` 通过。
- 目标 PDF 实测：`pdf_oxide` 解析 `runtime/pdfs/s41586-026-11434-2.pdf` 得到标题、15 位作者、`doi=10.1038/s41586-026-11434-2`、43 页与 206,057 字符 Markdown；实测 CrossRef 目标 DOI 返回 ISSN `0028-0836/1476-4687`、出版商、`journal-article`、语言、作者 ORCID、108 条参考文献及 `published-online`（无卷期），扩展 `select` 查询返回 HTTP 200。
- 前端：`npm run typecheck`、`npx vitest run --testTimeout=15000`（62 文件 / 846 项）、`npm run build` 通过（含分组图标存储白名单/弹窗选择/彩色图标 CSS 契约测试）。
- **侧栏折叠交互与外观**：折叠态改为与左侧应用侧栏右边框重合的透明细线（`position: fixed` 对齐 `--desktop-sidebar-width`），悬停/聚焦时高亮 `::after` 描边，不显示白色竖向把手/空白条；侧栏拖拽改为连续跟随指针（可见约 33–360px），仅拖到 ≤32px 才完全折叠，折叠后向右拖拽从边界逐步展开而非越过 140px 才突然出现，并更新页面测试覆盖连续展开/折叠阈值。
- **Library 标题与侧栏头部**：侧栏顶部 `Library` 移除右侧总数字；主区域 `heading` 默认显示“全部文献”，选择分组显示分组名，同时选择标签时追加 `#标签名`（如 `Group Name #Tag`），标签与分组名之间保留间距并以蓝色区别于分组名，回收站仍显示“回收站”；右侧标题区移除篇数统计行与搜索筛选条结果计数；分组标题行 `+` 改为仅在悬停整个分组区块/键盘聚焦时显示并与分组数字右对齐；回收站入口去掉顶部横线、移到侧栏底部并令上下留白一致；更新页面/CSS 测试与文档。
- **侧栏折叠布局修复**：`.library-sidebar`/`.library-main`/`.library-details` 显式指定 `grid-column`/`grid-row`，避免 `is-sidebar-hidden` 下侧栏经 `v-show` 移除后主列自动落入宽度为 0 的第一列导致右侧内容消失/文字竖排；CSS 测试新增网格列位断言。
- 文档：已同步 `README.md`、`AGENTS.md`、`docs/README.md`、`docs/features/{library,paper-reading}.md`、`docs/architecture/{backend,data,frontend,overview}.md`、`docs/workflows/verification.md` 与本任务索引。
