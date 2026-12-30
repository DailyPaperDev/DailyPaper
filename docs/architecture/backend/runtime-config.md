# 后端分层：运行时、路径与配置中心

本层覆盖 `dailypaper-core`、`dailypaper-runtime`、`dailypaper-paths` 与 Tauri 壳的配置/窗口集成。数据目录解析优先级与运行时目录布局见 [data/directories.md](../data/directories.md)，迁移见 [data/migration.md](../data/migration.md)。

## `dailypaper-core`：共享类型与配置中心

- `AppConfig` 分为 `general`、`appearance`、`collector` 三组，均由 `normalized()` 校验并拒绝非法值：
  - `general`：`language`（`zh-CN`/`en-US`）、`minimizeToTray`、`launchAtStartup`。
  - `appearance`：`theme`（`system`/`light`/`dark`）、`fontFamily`（`system`/`sans`/`serif`/`mono`）、`fontSize`（12–20，默认 15）、`sidebarCollapsedByDefault`。
  - `collector`：`concurrency`（1–32，默认 16）、`maxPerSource`（1–200，默认 25）、`sources`（`europepmc`/`pubmed`/`biorxiv`/`arxiv`/`openalex`/`frontiers`/`mdpi` 至少启用一个）。
- `ConfigCenter` 以 `RwLock<AppConfig>` 提供线程安全快照/更新；校验失败不覆盖旧快照。
- 配置中心持久化在数据目录私有文件 `config/app.json`，经 `dailypaper-api::config` 的 `get_app_config`/`save_app_config` 读写；保存时同步采集偏好到 `CollectorManager::apply_preferences` 并写入 `config/collector.json`，同步失败则不提交配置中心。
- 启动时先加载配置中心并应用到采集配置，再创建前端窗口；独立 PDF 窗口同样应用 `appearance`/`general` 配置。

## `dailypaper-runtime` 与 `dailypaper-paths`

- `dailypaper-runtime`：`RuntimeService` 创建并校验数据/日志目录、初始化 tracing 与 `RuntimeInfo`；`ExternalUrl::parse` 仅接受无凭据的 HTTP(S) URL（拒绝控制字符、超长与凭据）；`open_external_url` 使用 `open` detached 启动系统默认浏览器。
- `dailypaper-paths`：`RuntimePaths` 按资源级优先级解析数据/数据库/PDF/配置路径；`DataDirectoryStore` 在 OS app-data 写入私有 `data-location.json`；`PathConfig`/`PathsDescription` 读写 `paths.json`；显式切换后刷新当前路径。
- 路径优先级为资源级 CLI/API 覆盖 > 资源环境变量（`DAILYPAPER_DB_PATH` / `DAILYPAPER_PDF_DIR`）> `paths.json`/`DAILYPAPER_PATHS_CONFIG` > 数据目录默认值（`radar.db` / `pdfs/`）；`DAILYPAPER_DATA_DIR` 指定数据目录；无显式覆盖时沿用位置指针。完整列表见 [data/directories.md](../data/directories.md)。
- Windows 规范化路径可能带 `\\?\` 前缀，位置指针、`paths.json` 与运行时路径保留原格式；仅在界面显示时简化常见盘符与 UNC 路径。存在 `DAILYPAPER_DB_PATH`/`DAILYPAPER_PDF_DIR` 或已解析资源覆盖时拒绝空库切换与显式迁移。
- 文件/目录权限 helper 统一放在 `dailypaper-paths`（`set_private_file_permissions`/`set_private_directory_permissions`），由 runtime、storage、API 与 PDF 复用。

## Tauri 壳的运行时集成

- `src-tauri/src/lib.rs` 初始化 runtime、paths、storage 与配置中心，执行数据库 migrations/健康检查；根据引导元数据与空库状态决定创建 `onboarding` 或 `main` 窗口。
- 独立引导窗口由 `open_onboarding_window`（设置页重放，隐藏主窗口）与 `finish_onboarding_window`（重载并显示主窗口、关闭引导窗口）管理；引导窗口销毁事件恢复主窗口。Linux Wayland 下为无边框引导窗口补偿 GTK CSD 边距（52px），WSLg 默认 `GDK_BACKEND=x11`。
- `TrayController` 动态创建/销毁托盘并提供显示主窗口/退出菜单与左键显示；Linux 先检查会话 DBus 再通过 `NameHasOwner` 检测 `org.kde.StatusNotifierWatcher`/`org.freedesktop.StatusNotifierWatcher`，无宿主时 `set_minimize_to_tray(true)` 返回错误且不创建托盘；只有 `TrayIconBuilder::build` 成功后才把 `enabled` 置真，失败/禁用回滚为 false。
- `on_window_event` 在主窗口 `CloseRequested` 且托盘启用时 `prevent_close()` 并 `hide()`，与前端“关闭时最小化到托盘”一致；最小化按钮始终调用 `window.minimize()` 到任务栏。
- 注册 `tauri-plugin-dialog`（目录/文件选择、消息/确认）与 `tauri-plugin-autostart`（LaunchAgent），并与配置中心的 `general.launchAtStartup`/`general.minimizeToTray` 同步；前端在托盘不可用时回滚开关并提示。

## 测试入口

- `dailypaper-core` 单元测试覆盖默认配置、非法值/未知来源清理与校验失败不覆盖旧快照。
- `dailypaper-runtime`/`dailypaper-paths` 覆盖 URL 安全校验、路径优先级、环境变量覆盖、Windows 路径保留与私有权限；数据迁移路径由 `dailypaper-storage` 测试覆盖。
