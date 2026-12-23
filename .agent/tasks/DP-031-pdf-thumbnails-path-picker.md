---
id: DP-031
title: PDF 缩略图侧栏、页码跳转、文件夹选择器与设置页配置中心重构
status: done
priority: P1
area: pdf-ui
created: 2026-12-22
dependencies:
  - DP-024
  - DP-028
  - DP-030
owner: dwpeng
branch: task/DP-031-pdf-thumbnails-path-picker
claimed_at: 2026-12-22
---

# DP-031 PDF 缩略图侧栏、页码跳转、文件夹选择器与设置页重构

## 目标

改进 PDF 预览、数据目录选择与设置体验：移除 PDF 工具栏的宽屏/适应宽度显示按钮；路径选择统一调用系统文件管理器文件夹选择器而非手动输入；PDF 预览左侧新增类似 Chrome 的页面缩略图侧栏，支持拖拽右边缘调宽、缩小到阈值自动隐藏及从最左侧拖出，并把只读页码改为可输入跳转；在 `dailypaper-core` 实现应用配置中心并彻底重构设置页为分类双栏布局，支持应用/外观/论文采集/AI/数据/推荐设置、开机自启与最小化到托盘。

## 范围

1. PDF 工具栏移除适应宽度（宽屏显示）按钮及关联控件事件，保留既有内部缩放/URL 兼容。
2. 接入官方 `tauri-plugin-dialog` / `@tauri-apps/plugin-dialog`：首次引导与设置页的数据目录均通过系统文件夹选择器选择，界面显示只读路径与“选择文件夹”按钮；注册插件并授予最小 `dialog:allow-open` 权限。
3. PDF 预览左侧缩略图侧栏：使用 EmbedPDF `RenderCapability.renderThumbnail` 生成页面缩略图、当前页高亮与点击跳页；右边缘拖拽调整宽度（有最小/最大宽度），低于阈值自动隐藏；隐藏后最左侧细条可向右拖出；宽度持久化；标注/备注面板与独立窗口布局兼容。
4. 页码输入跳转：主覆盖层与独立窗口标题栏页码显示改为可输入页码 + 总页数，Enter/失焦跳转并夹取有效范围，Escape 恢复原页码，保持 URL 页码同步。
5. 设置页重构与配置中心：在 `dailypaper-core` 新增配置中心（`AppConfig`/`ConfigCenter`，覆盖应用/外观/采集偏好，持久化 `config/app.json`）；设置页宽度与论文页面一致，左侧目录导航 + 右侧内容分区（应用、外观、论文采集、AI、数据、推荐），支持 URL `section` 与旧参数兼容。
6. 应用设置：检查更新/安装重试、开机自启（`tauri-plugin-autostart`）、最小化到托盘（动态 `TrayController` + `set_minimize_to_tray`）、GitHub 图标跳转、更新日志；外观设置：语言、字体、字体大小、深/浅/跟随系统主题、默认侧栏折叠；采集设置：并发数（后端配置驱动）+ 单来源篇数 + 来源开关 + 采集时间/期刊；数据设置：自动下载 PDF、文件夹选择器数据目录迁移、技术信息；推荐设置：复用推荐偏好/评分档案组件。
7. 同步更新测试/验证文档、AGENTS 文件索引与任务记录。

## 验收标准

- [x] PDF 工具栏不再显示宽屏/适应宽度按钮。
- [x] 首次引导与设置页路径选择调用系统文件管理器，无手动路径输入框。
- [x] PDF 左侧缩略图侧栏可滚动、点击跳页、高亮当前页；拖拽右边缘调宽，缩小到阈值自动隐藏，隐藏后可从左侧拖出。
- [x] 主窗口与独立 PDF 窗口页码支持输入数字跳转，非法/越界值安全处理。
- [x] 设置页宽度与论文页面一致，左侧目录可切换应用/外观/论文采集/AI/数据/推荐分区，右侧显示对应设置并同步 URL；偏好标签页移除，旧 /preferences 重定向设置页推荐分区。
- [x] 设置页全部采用输入即更新/自动保存，无单独保存按钮，各组件不超出容器宽度；数据目录迁移前二次确认。
- [x] `dailypaper-core` 配置中心实现持久化/校验，支持开机自启、最小化到托盘、主题/语言/字体/字号/默认侧栏折叠与采集并发/来源设置。
- [x] 引导页与设置页路径选择改为系统文件夹选择器，不提供手动路径输入。
- [x] 前端 typecheck/build、Rust fmt/check/clippy/test 与文档同步完成。

## 实现记录

- 新增 `dailypaper-core/src/config.rs` 配置中心（AppConfig/ConfigCenter/校验/默认值/单元测试）；`dailypaper-api/src/config.rs` 增加 `get_app_config`/`save_app_config` 与 `config/app.json` 持久化；`CollectorConfig` 新增 `concurrency` 并驱动三来源并发，新增采集偏好同步 `CollectorManager::apply_preferences`。
- Tauri 注册 `tauri-plugin-dialog`、`tauri-plugin-autostart`，启用托盘特性并实现 `TrayController`/`set_minimize_to_tray`；权限补充 `core:window:allow-hide`、`dialog:allow-open`、`autostart:default`。
- 前端新增 `stores/config.ts`、`services/system.ts`、`domain/changelog.ts`、`PdfPageInput.vue`、`components/preferences/RecommendationSettings.vue`；重构 `SettingsPage.vue` 为左侧目录 + 右侧六分区双栏布局；引导页/设置页路径改为文件夹选择器；标题栏托盘最小化与侧栏默认折叠接入配置中心；PDF 移除适应宽度按钮、增加缩略图侧栏（拖拽/自动隐藏/左边缘拖出/宽度持久化/URL 释放）与页码输入跳转。
- 迁移/旧数据导入同步复制 `config/app.json`；同步更新 README、AGENTS、架构（backend/frontend/data）、功能（paper-reading/onboarding-settings/collection/recommendations）与验证文档。
- 追加完成统一 UI 收口：`styles/ui-kit.css` + 暖纸张浅色/冷调中性深色主题、`components/ui/AppSelect.vue` 替换全部原生下拉、独立 `onboarding` 窗口（816×540、无边框/阴影、独立窗口生命周期与 WSLg/Wayland 兼容）、侧栏展开 200px/折叠 52px 全宽背景与居中圆形按钮/底部设置、设置页精简（期刊默认展开、移除技术信息、居中复选框对号与 details 箭头）、论文卡片期刊/日期聚合筛选（后端 `get_pool_page_with_published` + `published` 参数/响应与测试）、PDF 缩略图自然比例无黑边/仅框选预览图、标注点击定位备注与铅笔按需编辑、扁平页码输入、标注按钮/备注面板/关闭按钮样式细化。
- 文档最终同步：`README.md`、`AGENTS.md`、`docs/architecture/frontend.md`、`docs/architecture/backend.md`、`docs/features/paper-reading.md`、`docs/features/onboarding-settings.md` 及本任务记录。

## 验证记录

- `npm run typecheck` 通过；`npm run build` 成功；`git diff --check` 通过。
- `cargo fmt --all -- --check` 通过；`cargo check --workspace --all-targets --offline` 通过；`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过；`cargo test --workspace --offline` 全部通过（含 dailypaper-core 配置中心单测）。
- 最终追加修改后复跑 `cargo fmt --all -- --check`、`cargo check -p dailypaper-api -p dailypaper-recommend --offline` 与 `cargo test -p dailypaper-recommend --test pool_page --offline`（含新增 `filters_by_exact_published_date`）通过。
- 在临时数据目录开发实例中完成真实桌面交互与视觉检查（引导窗口、设置页、论文池/推荐/收藏、PDF 缩略图与标注备注、浅色/深色主题与自定义下拉），用户人工检查确认 UI 效果后进入提交合并流程。
