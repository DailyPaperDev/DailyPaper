# 桌面壳层、导航与全局交互

桌面壳层负责应用启动、窗口与标题栏、可折叠侧栏、全局更新提示、主题/语言、外链、滚动容器、公共 UI 控件与 release 保护。前端分层实现见 [frontend/desktop-shell.md](../architecture/frontend/desktop-shell.md)。

## 启动与窗口

- `index.html` 在 `#app` 内联主题化启动 splash；`main.ts` 在挂载前并行加载 runtime、配置中心、bootstrap、引导状态与初始路由 chunk，再替换 splash 并挂载 Vue。
- 应用按 Tauri 窗口 label 渲染：`onboarding` 为独立首次引导窗口，`pdf-*` 为独立 PDF 窗口，其余为主窗口（`App.vue`）；首次引导窗口与窗口生命周期见 [onboarding-settings.md](onboarding-settings.md)，独立 PDF 窗口见 [paper-reading.md](paper-reading.md)。
- `main.ts` 在 `import.meta.env.PROD` 安装 release 保护：拦截右键与 F12、Ctrl/⌘+Shift+I/J、Ctrl/⌘+U、Option+⌘+I/J 等 WebView 调试快捷键；不拦截 Ctrl+Shift+C，输入控件/可编辑元素内不拦截调试快捷键。release 构建所有 Tauri 窗口通过 `.devtools(false)` 关闭检查器，开发构建保留右键与调试工具。
- 桌面窗口最小目标宽度为 960px；`html/body` 禁止滚动，`#app` 是唯一页面滚动容器，标题栏与侧栏固定，滚动条从标题栏下方开始显示。

## 自绘标题栏与窗口控制

- `DesktopTitleBar.vue` 使用无原生边框窗口，并按运行平台切换自绘窗口控制：Windows/Linux 在右侧显示最小化、最大化/还原与关闭；macOS 在左侧显示红/黄/绿三枚交通灯（依次关闭、最小化、最大化/还原），右侧不再渲染这三枚窗口控制。两平台都保留应用图标、窗口拖动与双击最大化/还原、中间采集进度胶囊与可收缩的 Chrome 风格 PDF 多标签、light/dark 与 PDF 控件（不提供检查更新按钮）。
- PDF 多标签随标签数量自动缩短宽度；选中态仅文字高亮、无背景色块，悬停背景加深，点击切换、关闭选中标签后切到相邻标签，关闭最后一个标签隐藏覆盖层；切换页面时隐藏 PDF 覆盖层但保留标签与阅读状态。
- 最小化操作（Windows/Linux 按钮与 macOS 黄色交通灯）始终调用 `window.minimize()` 进入任务栏；关闭操作（Windows/Linux 关闭按钮与 macOS 红色交通灯）仅在非独立 PDF 窗口、开启“关闭时最小化到托盘”且托盘可用时调用隐藏；托盘不可用时关闭降级为最小化并 toast 提示，未开启时正常关闭。采集进行中关闭先经 `ConfirmDialog` 确认。
- 独立 PDF 窗口使用同一标题栏的极简模式与平台窗口控制：不显示 PDF 标签与采集进度，在应用图标后显示省略号截断的 PDF 文件名与页数胶囊；右侧仅显示精简 PDF 控件集群、light/dark，以及非 macOS 平台的窗口控制。

## 可折叠侧栏与更新提示

- `AppTabs.vue` 侧栏展开 200px、折叠 52px 图标栏并本地持久化；没有显式本地记录时采用配置中心 `appearance.sidebarCollapsedByDefault`。导航项包含推荐、收藏、Library、设置与折叠按钮；收藏项显示计数。
- 从 PDF 预览覆盖层点击侧栏导航时，首次点击即进入目标页面并关闭覆盖层；PDF URL 参数清理不会覆盖进行中的页面导航。
- 展开态选中仅高亮文字，悬停显示无边框背景；折叠态图标居中，选中/悬停仅高亮图标而不显示圆形背景；折叠按钮重置透明背景，折叠时 tooltip/aria-label 仍完整。
- 更新提示位于侧栏底部：展开态显示版本、状态、下载细进度条与“重启更新/重试”文字操作；折叠态为图标 + 细进度/提示点与 tooltip。就绪后不阻塞当前操作；安装时调用 updater `install()`，macOS/Linux 随后 `relaunch()`，Windows 安装器自动退出并重启。
- 后台 updater 启动后延迟约 8 秒自动检查、每 6 小时复查（开发模式不自动检查）；设置页更新卡片与侧栏提示保持同一状态，下载完成后动作原地变为“重启更新”，失败变为“重试”。

## 主题、语言与全局交互

- 主题支持 `system`/`light`/`dark`，由 `stores/theme.ts` 与配置中心同步并监听系统配色变化；全部界面使用 `src/styles/*.css` 的语义颜色 token，PDF 纸面保持白底原色。
- 界面语言支持 `zh-CN`/`en-US`，由 `vue-i18n` 按功能模块加载；`setAppLocale` 同步 `documentElement.lang` 与 `data-language`，切换后所有页面、组件、弹层、tooltip、aria 与动态状态立即更新并持久化到 `general.language`。
- 外链仅接受无凭据 HTTP(S)：左键/中键捕获后阻止 WebView 内导航，经 `open_external_url` IPC 由系统默认浏览器打开；非法链接拒绝并提示。
- 全局 `data-tooltip` 由 `domain/tooltip.ts` 管理：鼠标 hover 延迟 1000ms 显示，移出/按下/滚动/视口变化/Escape 取消；键盘 `:focus-visible` 即时显示，tooltip 不被指针遮挡且不越出视口。
- 论文正文、`.tab-view` 内容与输入控件允许选择复制；非论文界面默认禁用文本选择且不弹出右键菜单（release）。

## 公共 UI Kit 与样式

- `components/ui/` 提供全站统一控件：`AppIcon`、`IconButton`、`AppModal`、`AppSwitch`、`ToggleRow`、`AppSelect`、`PagerBar`、`CollectionProgress`、`ContextMenu`、`ConfirmDialog`、`FlowerIcon` 与 `pager.ts`。
- `AppSelect` 使用 Teleport 到 body 的 fixed 菜单，支持视口夹取/上下翻转、滚动/resize 重定位、键盘导航与 ARIA 语义，替代原生 `<select>`。
- `AppModal` 统一 Teleport、Escape/遮罩关闭、Tab 焦点循环、busy 保护与 header/footer slot；`ConfirmDialog`、`LibraryDuplicateDialog` 复用该能力。`ContextMenu` 支持视口夹取、外部点击/Escape、焦点管理与滚动/resize 关闭。
- `src/styles.css` 按固定顺序导入 `base/controls/papers/paper-actions/views/titlebar/pages/pdf/onboarding/settings/collect-range/insights/utilities/library/ui-kit`；`base.css` 定义全站窄滚动条变量与半透明 thumb，`ui-kit.css` 最后导入统一扁平控件、暖纸张浅色/冷调深色主色板与下拉样式。

## 托盘与系统集成

- 设置页“关闭时最小化到托盘”仅在系统托盘创建成功时可用；Linux 通过会话 DBus 检测 `StatusNotifierWatcher`，无宿主时开关失败并回滚，托盘可用性由 `stores/config.ts` 的 `trayAvailable` 驱动。
- 开机自启通过 `@tauri-apps/plugin-autostart` 查询/切换；配置保存失败时回滚 OS 设置。系统文件夹/文件选择使用 `@tauri-apps/plugin-dialog`，不提供浏览器伪选择器。
- 系统托盘菜单提供显示主窗口/退出，左键显示主窗口；具体后端实现见 [backend/runtime-config.md](../architecture/backend/runtime-config.md)。

## 验证点

- `tests/pages/app-shell.test.ts`、`tests/pages/layout.test.ts`、`tests/components/{app-icon,app-modal,app-select,app-switch,confirm-dialog,context-menu,pager-bar,collection-progress}.test.ts` 与 `tests/css/{global-theme-sidebar,cascade,ui-components}.test.ts` 覆盖 Windows/macOS 窗口控制、路由壳层、侧栏折叠、更新提示、公共控件及主题/布局契约。
- `tests/unit/stores/{config,theme,confirm}.test.ts` 覆盖配置、主题与全局确认状态；`data-tooltip` 输出由相关组件与页面测试覆盖。
