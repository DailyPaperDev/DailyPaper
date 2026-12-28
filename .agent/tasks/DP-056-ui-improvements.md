---
id: DP-056
title: PDF 预览导航、Agent 侧栏列宽、论文卡片标题操作、设置反馈邮箱与 macOS 自绘标题栏
status: done
priority: P1
area: ui
created: 2026-12-28
owner: dwpeng
branch: task/DP-056-ui-improvements
claimed_at: 2026-12-28
---

# DP-056 UI 交互细节修复

## 目标与基线

1. PDF 预览覆盖层打开时，点击侧栏「设置」首次会被关闭 PDF 后的 URL 写回覆盖，回退到 Library 页面，需要第二次点击才进入设置。
2. PDF 阅读 Agent 处于非全屏侧栏模式时，对话列固定为 748px 上限，侧栏变宽后正文不随侧栏扩展。
3. 论文卡片标题旁的复制与翻译按钮始终显示，视觉噪声较大。
4. 设置页缺少直接可见的反馈邮箱入口。
5. 自绘标题栏需要同时支持 Windows 与 macOS 平台样式；macOS 窗口缺少原生红绿灯，关闭/最小化/最大化入口仍是 Windows 右侧布局。

## 范围与验收标准

- 从 PDF 预览点击任意侧栏导航项，首次点击即进入目标页面并关闭覆盖层；同路由点击正常关闭覆盖层，URL `pdf*` 参数清理不与异步路由导航竞争。
- 非全屏 Agent 侧栏的对话列宽随侧栏宽度变化，用户消息气泡上限按当前列宽比例计算；全屏模式保持独立可拖拽并持久化列宽。
- 论文卡片标题复制/翻译按钮默认隐藏，卡片 hover 或键盘 focus-within 时显示；无 hover 设备保持可见，隐藏不改变标题布局。
- 设置 → 应用 → 项目显示反馈邮箱 `suncoolhotice@gmail.com`，可选中并通过按钮复制到剪贴板，成功/失败有 toast 提示；中英文文案同步。
- 自绘标题栏按平台切换：Windows/Linux 保留右侧最小化/最大化还原/关闭；macOS 在左侧显示红/黄/绿三枚交通灯（关闭/最小化/最大化还原），右侧不再渲染三枚窗口控制，同时保留主题、采集进度与 PDF 控件。
- 更新受影响的功能、架构、UI 规范、README 与任务索引文档。

## 实现与验证

- 导航：`AppTabs.go` 先等待目标路由导航完成，再关闭可见 PDF 覆盖层；同路由点击直接关闭覆盖层。新增 `tests/pages/app-shell.test.ts` 回归用例，修复前稳定复现首次点击停留在 Library，修复后首次点击进入 Settings。
- Agent 侧栏：`AgentConversation` 非全屏列宽改为 `width: 100%; max-width: none`；`AgentMessage` 用户气泡上限改为基于 `--agent-column-width`（无值时回退 `100%`）计算。全屏模式继续由 `AgentPanel` 传入独立可拖拽并持久化的 `columnWidth`。
- 论文卡片：`papers.css` 中 `.entry-title-actions` 默认 `opacity: 0` 且不响应指针，`.paper-entry:hover` / `:focus-within` 时显示，`@media (hover: none)` 下常显；保留布局槽位避免标题抖动。
- 反馈邮箱：设置 → 应用 → 项目新增 `suncoolhotice@gmail.com` 可选中文本与复制按钮；使用既有 `copyTextToClipboard`，成功/失败分别 toast，中英文文案与样式同步。
- 平台标题栏：`domain/dom.ts::isMacPlatform()` 依据 `navigator.platform`/`userAgent` 识别 macOS；`DesktopTitleBar.vue` 给标题栏加 `is-macos`，macOS 左侧渲染 `close → minimize → maximize` 红黄绿交通灯并复用现有 `close()`/`minimize()`/`toggleMaximize()`，右侧条件隐藏原窗口控制。`titlebar.css` 增加 12px 圆点、18px 热区、hover/focus 符号与平台颜色，Windows 右侧样式保持不变。
- 前端验证：`npm run typecheck` 通过；`npx vitest run --testTimeout=15000` 通过（78 文件 / 1122 项）；`npm run test:css` 通过（8 文件 / 138 项）；`npm run build` 通过；`git diff --check` 通过。
- 文档：同步 `README.md`、`docs/features/{desktop-shell,paper-reading,reading-agent,onboarding-settings}.md`、对应 `docs/architecture/frontend/*.md`、`docs/ui/design.md` 与任务索引。
- 真实桌面视觉检查未执行；建议合并前在 Windows 与 macOS 桌面窗口确认标题栏平台布局/交通灯悬停与拖拽、Agent 侧栏变宽后的正文排版、论文卡片 hover 按钮与反馈邮箱复制 toast。
