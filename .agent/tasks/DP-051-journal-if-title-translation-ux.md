---
id: DP-051
title: 期刊 2026 IF、标题翻译、论文池多关键词与桌面交互修复
status: done
priority: P1
area: features-and-fixes
created: 2026-12-28
dependencies: []
owner: dsh-agent
branch: task/DP-051-journal-if-title-translation-ux
claimed_at: 2026-12-28
---

# DP-051 期刊 2026 IF、标题翻译、论文池多关键词与桌面交互修复

## 目标

基于 DailyPaper v0.5.2，为全部 97 本追踪期刊（原 77 本 + 2026-12-28 追加用户 `journal(1).txt` 的 20 本）补充 2026 年发布的最新 JCR 影响因子（2025 JIF），增加论文标题的按需 AI 中译并本地缓存，修复标题无法复制、双 Ctrl 等外部翻译快捷键/取词不生效、推荐日期下拉篇数与当前页总篇数不一致，并让论文池聚合关键词支持多个与自定义词。

## 范围

1. 为 `config/collector.json` 的全部追踪期刊（97 本：core 12 + extended 85）附上 2025 JIF（JCR 2026 release，界面标注 2026 IF）与来源/年份元数据；在论文卡片和期刊选择/筛选中显示，未知期刊（如 bioRxiv）不显示。eLife 在数据源中无核验的 2025 JIF，保留 `null` 显示 `IF N/A`，不得使用旧 2023 数值；配置升级为 v3 并把后续追加的 20 本及 ISSN 迁移到已有用户配置。
2. 扩展 Tauri `translate_paper` 命令支持 `field=title`，独立缓存 `title_zh`、生成时间与模型；前端增加标题翻译按钮、加载/已缓存切换、未配置 AI 的跳转恢复，以及卡片标题中文显示。
3. 修复论文标题无法复制：标题文本可拖选/复制，并增加可靠的“复制标题”按钮。
4. 修复应用在运行中吞掉双 Ctrl 等外部翻译软件快捷键/取词输入的问题；保证不影响原有调试快捷键保护。
5. 修复推荐页日期下拉的篇数与分页 `total` 不一致（例如 2026-12-28 · 3 篇 vs 第 1/1 页 · 共 2 篇；其中 1 篇为 1 星隐藏），统一展示口径。
6. 补充 Rust/前端测试、文档、AGENTS 索引与验证记录；完成验证后提交 PR。
7. 论文池聚合关键词筛选支持多个（AND，同时满足）和用户自定义词：关键词 chips 可逐个移除；输入回车/“添加”自定义关键词；卡片上的聚合关键词点击在论文池内追加到现有筛选；URL 单关键词兼容 `keyword`，多关键词使用重复 `keywords`，自定义词回退规范化论文文本匹配。

## 验收标准

- 97 本追踪期刊全部被数据覆盖（96 本数值 + eLife 的 `null`/`IF N/A`，并注明原因）；每项保留数据年份/JCR 发布年/来源说明；同源数据交叉核验无冲突。
- 标题翻译可用且只翻译一次：缓存命中不调用模型；与摘要翻译互不覆盖；翻译失败安全提示；中英文显示切换正常。
- 可一键复制完整英文标题，亦可拖选后 Ctrl+C 复制；标题点击仍能打开 DOI。
- 外部翻译软件的双 Ctrl/组合键在应用窗口获得焦点时可正常触发，不被应用拦截。
- 日期下拉显示的篇数与当前筛选/隐藏口径下的列表总篇数一致（或明确显示隐藏拆分），无 3 vs 2 矛盾。
- 论文池可同时筛选多个聚合/自定义关键词并逐个移除；旧单关键词 URL 仍可用，多关键词往返 URL/刷新后保持；多个条件同时满足。
- 前后端测试、typecheck/build、Rust fmt/check/clippy、真实桌面验证通过，文档同步。

## 实现与验证记录（2026-12-28）

- 2026 JCR release / 2025 JIF 数据覆盖 97 本；用户追加 20 本并入 `journals.extended` 与 `journalIssns`；eLife 保持 `null`/`IF N/A`；`config/collector.json` 与用户配置迁移为 v3。
- `translate_paper(field=title)` 独立缓存与 UI（PaperCard + LibraryDetailsPanel）、标题复制按钮、draggable=false、`.tab-view` 可用选区/文本、release guard 兼容外部翻译快捷键。
- 推荐日期摘要 `visibleCount` 与分页 total 口径一致；论文池支持多个/自定义关键词（AND，最多 20，每词 200 字符），旧单 `keyword` 兼容。
- 验证：typecheck/build 通过；focused 66 前端项、全量 Vitest 已执行 1046 项通过（4 个 page suites 为基线 Vite favicon 环境问题）；CSS 135 项通过；Rust fmt/check/clippy 通过，受影响 crate 28 项测试通过；全量 Rust 的部分环境限制记于 `docs/workflows/verification.md` 的 DP-051 段。
- 本机 release exe 构建并替换启动，单实例运行；已应用迁移 0013、用户配置 v3、97 本已选；真实界面验证标题按钮、IF 徽标、多自定义关键词筛选。
- 首次本地验证后按用户要求保持 Draft；用户人工复查后于 2026-12-28 指示合并并发布。本轮完成 v0.5.3 发布准备：版本号统一为 0.5.3，changelog 顶部新增 v0.5.3 中英文条目，PR #46 合并后推送 `v0.5.3` 标签触发 Release 工作流。
