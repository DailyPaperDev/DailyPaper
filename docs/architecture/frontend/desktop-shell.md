# 前端分层：桌面壳层与公共 UI

覆盖 `src/main.ts`、`src/App.vue`、`components/layout/`、`components/ui/`、全局样式与桌面壳层状态；行为约束见 [desktop-shell.md](../../features/desktop-shell.md)。

## 启动、路由壳层与全局交互

- `index.html` 在 `#app` 内联主题化启动 splash；`main.ts` 在挂载前并行加载 runtime、配置中心、bootstrap、引导状态与初始路由 chunk，再替换 splash，并执行 Tauri runtime 检查与 release 保护；在创建业务 store 前安装 `analytics-instrumentation.ts`，路由就绪后启动路由/DOM/Pinia 自动采集，挂载完成后为非 PDF 窗口发送 `app_open`，上报失败不影响启动。接入细节见 [analytics.md](analytics.md)。
- `App.vue` 全局挂载 `ToastHost` 与 `ConfirmDialog`，同步全局主题/URL 状态，捕获 HTTP(S) 外链并调用 `open_external_url`，渲染主窗口或独立 `onboarding` 窗口，提供页签壳、全局采集进度、`<router-view>` + `<keep-alive>` 页面缓存与回到顶部按钮。
- `html/body` 禁止滚动，`#app` 是页面滚动容器；滚动条位于标题栏下方，滚动恢复与 PDF 背景锁均经 `appScroller()`。
- 全局 `data-tooltip` 由 `domain/tooltip.ts` 管理：hover 延迟 1000ms，移出/按下/滚动/视口变化/Escape 取消，键盘 `:focus-visible` 即时显示。
- `.tab-view` 内文本可选中；非论文界面默认禁选；输入框、论文正文与可编辑区域保持可选。
- `stores/ui.ts` 管理全局 toast、页面大小持久化（10/20/50）、隐藏论文、当前页、PDF 覆盖层可见性与多标签、每论文当前 Library 附件（`pdfAttachmentByPaper`），以及分离窗口还原时的待恢复视图（页码/缩放/锚点/备注/标注/附件）。

## 公共 UI Kit

- `components/ui/` 提供 `AppIcon`、`IconButton`、`AppModal`、`AppSwitch`、`ToggleRow`、`AppSelect`、`PagerBar`、`CollectionProgress`、`ContextMenu`、`ConfirmDialog`、`FlowerIcon` 与 `pager.ts`。
- `AppSelect` 为全站统一自定义下拉：Teleport 到 body、fixed 定位、视口夹取/翻转、滚动/resize 重定位、键盘导航与 ARIA；不再使用原生 `<select>`。
- `AppModal` 统一 Teleport、Escape/遮罩关闭、Tab 焦点循环、busy 保护与 header/footer slot；`ConfirmDialog`、`LibraryDuplicateDialog` 复用该能力。
- `ContextMenu`/`ConfirmDialog` 通过 `Teleport` 挂载到 `body`，支持视口夹取、外部点击/Escape、焦点管理与滚动/resize 关闭。
- 样式位于 `src/styles/*.css`，由 `styles.css` 固定顺序导入；`ui-kit.css` 最后导入，统一扁平控件、暖纸张浅色/冷调深色主色板、侧栏与自定义下拉。`base.css` 定义全局 `--scrollbar-size`、半透明 thumb 与 WebKit/Firefox 滚动条。

## 标题栏、侧栏与更新

- `DesktopTitleBar.vue` 通过 `domain/dom.ts::isMacPlatform()` 读取 `navigator.platform`/`userAgent` 判断 macOS，并给标题栏添加 `is-macos`：macOS 在左侧条件渲染红/黄/绿交通灯，Windows/Linux 在右侧渲染原有窗口控制，macOS 不再渲染右侧窗口控制。平台样式位于 `src/styles/titlebar.css`，交通灯悬停/键盘聚焦时才显示操作符号；PDF 独立窗口复用同一分支并隐藏 PDF 标签/采集进度。
- Windows/Linux 窗口按钮与 macOS 交通灯复用同一组 `minimize()`/`toggleMaximize()`/`close()`：最小化始终调用 `currentWindow.minimize()` 到任务栏；关闭在 `!pdfWindow && minimizeToTray && trayAvailable` 时隐藏到托盘，否则托盘不可用降级为最小化并提示，未开启时正常关闭。采集进行中关闭先经 `ConfirmDialog` 确认；最大化状态与 label/tooltip 随窗口 resize 同步。
- `AppTabs.vue` 侧栏展开 200px、折叠 52px；移除内层 `.page-width`，导航/设置/折叠项背景铺满侧栏，展开仅高亮文字、折叠仅高亮图标，无圆形背景。初始折叠优先读取本地显式记录，否则用配置中心 `sidebarCollapsedByDefault`。
- 侧栏切换页面时先等待目标路由完成，再关闭可见的 PDF 覆盖层；点击当前导航项时直接关闭覆盖层。避免 `closePdfViewer` 触发的 URL 状态写回早于异步路由导航、将路由回退到旧页面。
- 侧栏底部展示更新提示：展开态含版本、状态、下载细进度与“重启更新/重试”操作；折叠态为图标 + 细进度/提示点与 tooltip。切换页面隐藏 PDF 覆盖层但保留标签与阅读状态。
- `stores/app.ts` 管理 updater：启动延迟约 8 秒自动检查、每 6 小时复查（开发模式不自动检查）、下载进度、安装重启与失败重试；设置页更新按钮在下载完成后变为“重启更新”，失败变“重试”。
- `stores/config.ts` 维护 `trayAvailable`：`set_minimize_to_tray` 失败时标记不可用并回滚；启动加载到失效的 `minimizeToTray: true` 时在内存中规范化关闭，不写回配置。

## 国际化、主题与发布保护

- `src/i18n/` 使用 `vue-i18n`，按功能拆分为 `paper`/`pdf`/`settings`/`onboarding`/`stores`/`domain`/`poolPages`/`collector`/`library`/`agent` 消息模块；`setAppLocale` 同步 `documentElement.lang`/`data-language`，设置页与引导页切换后即时更新并持久化 `general.language`。
- 主题由 `stores/theme.ts` 与 `stores/config.ts` 同步，支持 `system/light/dark`；样式全部使用语义色 token，PDF 纸面保持白底原色。
- `main.ts::installReleaseGuards` 仅在 `import.meta.env.PROD` 生效：拦截右键与 F12/调试快捷键，不拦截 Ctrl+Shift+C，输入/可编辑元素内不拦截；release 构建所有窗口关闭 WebView 检查器。
- 外链仅接受无凭据 HTTP(S)，左键/中键捕获后经系统浏览器打开；非法链接拒绝并提示。

## 测试入口

- `tests/css/` 覆盖公共样式与主题契约；`tests/components/` 覆盖 UI Kit；`tests/pages/app-shell.test.ts` 与 `tests/pages/layout.test.ts` 覆盖壳层、更新、导航与标题栏/侧栏；`tests/unit/stores/{config,theme,confirm}.test.ts` 覆盖配置、主题与确认状态；`data-tooltip` 输出由相关组件/页面测试覆盖。

