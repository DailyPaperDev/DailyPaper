---
id: DP-047
title: PDF 预览滚动条、Library 自动下载与论文池边界修复
status: done
priority: P1
area: ui
created: 2026-12-26
dependencies:
  - DP-036
  - DP-045
owner: dwpeng
branch: task/DP-047-pdf-library-ui-fixes
claimed_at: 2026-12-26
---

# DP-047 PDF 预览滚动条、Library 自动下载与论文池边界修复

## 目标

修复一组 PDF、Library 与论文池相关的用户反馈：统一全局滚动条并弱化 PDF 缩略图滚动条；Library 入库与发送论文时自动刷新元信息并重试下载 PDF，并支持无 PDF 论文经行右键菜单手动尝试下载；论文池只保留 Collector 来源论文；PaperCard 已加入 Library 后禁用重复发送；Library 行右键与详情面板展示已有标签建议；修复 PDF 标记不生效问题。

## 范围与实现

1. **滚动条统一**：`src/styles/base.css` 定义全局窄滚动条变量与 WebKit/Firefox 样式；`onboarding.css`/`ui-kit.css` 移除重复滚动条声明；PDF 缩略图列表默认透明隐藏，hover/focus-within 显示 6px 半透明 thumb；EmbedPDF 自定义滚动条按 `data-axis` 分别定位纵向 `left/right` 与横向 `top/bottom`。
2. **Library 自动元信息刷新与 PDF 重试**：DOI 添加、发送到 Library 与既有 PDF 入库路径继续自动 CrossRef 刷新；Library 自动下载最多 3 轮尝试候选 URL（共享动态代理与 URL 安全策略），发送论文无附件时也自动尝试下载并返回 `attachmentError`。
3. **论文池来源隔离**：`Storage::list_pool_papers()` 仅返回 Collector 来源（`europepmc`/`pubmed`/`biorxiv`）或无 `paper_sources` 的兼容旧论文；论文池、每日推荐与推荐上下文改用该读模型；`PaperRecord.library_member` 以 SQL `EXISTS` 计算并序列化为 `libraryMember`。
4. **PaperCard 发送状态**：已加入 Library 时发送按钮显示 check、`aria-disabled="true"`、不可重复触发且 hover/aria-label 提示“已添加到 Library”；无分组/单分组直接发送，多分组弹出选择菜单；发送成功立即更新 content store，合并论文时保留 `libraryMember=true`。
5. **已有标签建议**：`domain/library.ts` 新增 `libraryAvailableTags`（大小写不敏感排除当前已分配标签并去重）；Library 行右键“添加标签”表单与详情面板标签区展示已有可添加标签，点击直接添加。
6. **PDF 标记修复**：Library 附件创建标注前验证附件文件存在且具有 `%PDF-` 头；选区浮动工具条阻止 `pointerdown` 冒泡，避免选区被清空；`quadNumbers` 对非有限值归零并将负坐标夹取到 0。
7. **Library 无 PDF 手动下载**：后端新增 `library_download_pdf`（可注入查询辅助 `library_download_pdf_with_service_and_lookup`）：仅活跃库成员且无附件时复用开放获取/来源固定 URL/缓存 URL 候选链与最多 3 轮重试，空 DOI 或 `local:` 合成 DOI 跳过 OA 查询，已有附件拒绝重复下载并返回 `LibraryPdfDownloadResponse`；前端新增类型、service、store `pdfDownloadingIds`/`downloadPdf` 防重入与成功重载，行右键仅在无附件时显示“下载 PDF”，请求中禁用并显示旋转加载图标，成功/失败 toast，Tauri 命令注册到 `src-tauri/src/lib.rs`。

## 验证

- 前端：`npm run typecheck`、`npx vitest run --testTimeout=15000`（62 文件 / 861 项）、`npm run test:css`（8 文件 / 135 项）、`npm run build`、`git diff --check` 通过；包含 Library 无附件右键下载/有附件隐藏、store 防重入与失败提示测试。
- Rust：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings`、`cargo test --workspace --offline` 通过；`dailypaper-api` Library 集成测试 17 项通过，覆盖手动下载 3 轮重试、已有附件拒绝与 `local:` 缓存 PDF 跳过 OA 查询。
- 文档：同步更新 `README.md`、`AGENTS.md`、`docs/README.md`、`docs/features/*.md`、`docs/architecture/*.md`、`docs/workflows/verification.md` 与本任务索引。
