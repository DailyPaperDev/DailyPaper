---
id: DP-032
title: 使用 vue-i18n 完成所有页面中英文适配
status: in_progress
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

- [ ] `vue-i18n` 已接入并在启动时根据配置初始化，设置页/引导页切换中文/English 即时生效并持久化。
- [ ] 每个页面与所有可见组件、弹层、tooltip、placeholder、aria-label、空状态均为中英文双语。
- [ ] 动态状态、toast、错误、推荐维度/理由标签、PDF 标注/备注/页码、更新提示均随语言切换。
- [ ] 中文模式无英文硬编码残留（合理的专有名词/论文内容/DOI/模型名除外），英文模式无中文界面文案残留（论文原文内容除外）。
- [ ] `npm run typecheck`、`npm run build`、相关测试及 `git diff --check` 通过；文档同步更新。

## 实现记录

（待实现后补充）

## 验证记录

（待实现后补充）
