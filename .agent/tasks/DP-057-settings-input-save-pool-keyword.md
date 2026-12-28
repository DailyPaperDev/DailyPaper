---
id: DP-057
title: 修复设置页输入保存焦点丢失与论文池自定义关键词交互
status: done
priority: P1
area: ui
created: 2026-12-28
owner: dwpeng
branch: task/DP-057-settings-input-save-pool-keyword
claimed_at: 2026-12-28
---

# DP-057 设置页输入保存与论文池自定义关键词交互

## 目标与基线

1. 设置页推荐偏好的关键词、描述在输入过程中触发 900ms 防抖保存；保存期间输入框被禁用，导致用户正在输入时丢失焦点。采集并发数、单源上限、采集时间与期刊勾选也存在输入期间定时保存。
2. 论文池自定义聚合关键词使用常驻文本框与“添加”按钮，与 Library 的 chip `+` 就地编辑模式不一致。

## 范围与验收标准

- 设置页文本、数字、时间输入仅在用户主动离开字段（失焦或 `change`）时保存；输入过程中不启动定时/防抖保存。
- 推荐偏好保存期间不禁用输入框；连续失焦提交不会丢失后一次编辑，并按顺序保存。
- 开关、下拉与期刊勾选等明确选择保持立即保存。
- 论文池聚合关键词的 `+` 默认隐藏，鼠标悬停或键盘聚焦时显示；点击后就地变为单个输入框，回车提交为 chip 并收起，Escape 取消，不保留常驻输入区。
- 同步更新 README、功能文档、前端架构文档、UI 规范与测试。

## 实现与验证

- `RecommendationSettings.vue` 移除文本输入 watcher 与 900ms 定时器，改为 `change` 提交；保存队列串行处理连续失焦提交；移除保存期间对关键词、描述与 AI 开关的禁用绑定。
- `SettingsPage.vue` 移除采集并发数、单源上限、采集时间与期刊勾选的定时器：数字与时间输入只在 `change` 提交，期刊勾选立即保存。
- `PoolControls.vue` 将常驻输入框替换为默认隐藏的 `+`：点击后渲染单个输入框并自动聚焦，回车提交为关键词 chip，Escape 收起并恢复焦点；`ui-kit.css` 增加 hover/focus-within 显示与无 hover 设备常显规则。
- 测试：`tests/components/recommendation-settings.test.ts` 覆盖无定时保存、连续失焦排队与保存中不禁用输入；`tests/pages/settings.test.ts` 覆盖数字/时间输入仅 `change` 保存与期刊勾选即时保存；`tests/pages/recommend.test.ts` 与 `tests/css/settings-papers.test.ts` 覆盖 `+` 就地编辑交互及悬停显示契约。
- 验证：`npm run typecheck`、`npm run build`、`npx vitest run --testTimeout=15000`（78 文件 / 1123 项）、`npm run test:css`（8 文件 / 138 项）、`cargo fmt --all -- --check`、`cargo check --workspace --all-targets`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 与 `git diff --check` 均通过。
- 未完成项：未执行真实桌面 UI 手工验收；组件、页面、CSS 契约与 Rust 工作区自动验证已覆盖。
