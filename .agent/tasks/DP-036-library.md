---
id: DP-036
title: Zotero 风格文献库 Library 与推荐/论文池合并
status: in_progress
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
4. Library 页面与组件：分组/标签侧栏、搜索筛选、论文列表（复用 PaperCard）、PDF/DOI 导入与元信息确认、多 PDF 管理。
5. 文档、测试与最终验证。

## 验收标准

- [ ] 推荐页面可在“推荐 / 论文池”间即时切换，导航不再出现独立论文池项，旧链接仍可访问。
- [ ] Library 页面支持添加 PDF 并自动匹配/展示元信息，支持多个 PDF 附件关联同一论文并可分别打开/删除。
- [ ] 支持输入 DOI 自动抓取元信息入库并自动尝试下载开放获取 PDF。
- [ ] 支持分组创建/重命名/删除与论文加入/移出分组；支持标签添加/移除与按分组/标签/搜索筛选。
- [ ] 中英文、light/dark、窄窗口可用；离线 Rust 测试与前端 typecheck/build 通过；文档同步。

## 实现记录

（待实现后补充）

## 验证记录

（待实现后补充）
