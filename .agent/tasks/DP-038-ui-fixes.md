---
id: DP-038
title: UI 交互修复、Library 回收站与 Crossref 元信息更新
status: done
priority: P1
area: ui
created: 2026-12-24
dependencies:
  - DP-037
owner: dwpeng
branch: task/DP-038-ui-fixes
claimed_at: 2026-12-24
---

# DP-038 UI 交互修复、Library 回收站与 Crossref 元信息更新

## 目标

修复用户反馈的一组 UI 交互问题，并为 Library 增加删除记录回收站、标签悬停三点菜单与右键 CrossRef 元信息更新能力。

## 范围与实现

1. **侧栏折叠按钮颜色与折叠图标背景**：`.sidebar-collapse-btn` 增加 `background: transparent` 与图标继承颜色；折叠态导航/收起/更新图标选中与悬停仅高亮图标（`var(--ink)`），移除 40px 圆形背景；展开态保持原选中文字高亮。
2. **设置页 AI 功能开关交互**：`stores/settings.ts` 的 `setFeature` 乐观更新开关并由响应式状态在失败时回滚，移除页面手动翻转 DOM checked；修复 `.settings-panel input:hover` 误带 `display:block; width:100%` 导致 AI 复选框 hover 出现白条的问题。
3. **Library 行详情交互**：仅左键单击行打开详情（右键/中键不打开），点击详情与交互控件外的空白区域自动收起详情。
4. **Library 右键菜单**：新增“从 CrossRef 更新元信息”（`library_refresh_metadata`，DOI 优先、标题回退，刷新元数据与来源作者/卷期页码）与危险色“删除记录”（确认后移入回收站）。
5. **Library 回收站**：新增迁移 `0007_library_trash.sql`、存储与 IPC `library_delete_paper`/`library_restore_paper`/`library_get_trash`；Library 侧栏底部回收站入口与计数、回收站视图与一键恢复；删除保留附件/分组/标签与 PDF 文件。
6. **回收站彻底删除**：新增 `library_purge_paper`（helper `purge_library_paper_with_service`）与存储 `purge_library_paper`；回收站每条提供危险色“彻底删除”，确认后删除 Library 附件记录/PDF 文件/分组与标签关联及孤立标签并保留底层论文/评分/收藏。
7. **Library 标签菜单**：标签行与分组一致改为悬停三点菜单，支持重命名（`library_rename_tag`）与删除标签。
8. **PaperCard 发送按钮**：改为 28×28 纯图标按钮，保留 aria-label/tooltip/分组菜单/已有本地 PDF 一并发送逻辑。
9. **Library 详情链接图标**：资源链接静止态使用对应资源彩色，hover/focus 显示对应资源色背景与高亮色（与 PaperCard 一致）。
10. **小红花评分**：用户确认保留原方案（按评分数量显示对应朵数整朵填充小红花），不采用单花花瓣填充。
11. **收藏页 PaperCard**：移除笔记输入/保存与复制 AI 解读提示词，仅保留 PDF 工具行，与推荐页卡片保持一致。

## 验证

- 前端：`npm run typecheck`、`npm test`（61 files / 837 tests）、`npm run build`、`git diff --check`。
- 后端：`cargo fmt --all -- --check`、`cargo test --offline -p dailypaper-storage -p dailypaper-api -p dailypaper-pdf` 通过。
- 文档：已同步 `README.md`、`AGENTS.md`、`docs/architecture/{frontend,backend,data}.md`、`docs/features/{library,paper-reading,onboarding-settings}.md`、`docs/workflows/verification.md`、`docs/README.md` 与本任务索引。
- 补充回收站彻底删除（`library_purge_paper`/存储 `purge_library_paper`、前端确认与清理 PDF 附件/分组/标签关联），前端测试 61 文件 / 837 项、Rust storage library 17 项/API library 7 项通过；已提交并合并 PR。
