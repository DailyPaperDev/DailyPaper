# 后端分层：共享网络与动态代理

`dailypaper-net` 为所有对外网络访问提供统一代理检测与共享 `reqwest` 客户端；采集、PDF 查找/下载/全文、AI provider 与元信息查询均通过它跟随系统/环境代理变化，避免各自解析代理或缓存过期连接。

## 代理检测与归一化

- `ProxySettings` 优先级为环境变量（`HTTP_PROXY`/`HTTPS_PROXY`/`ALL_PROXY`/`NO_PROXY`，大小写均可）高于平台系统设置。
- 平台检测覆盖：
  - Windows 注册表 `ProxyEnable`/`ProxyServer`/`ProxyOverride`。
  - macOS `scutil --proxy`（含 `ExceptionsList`）。
  - Linux GNOME `gsettings` 的 `manual` 模式。
- 自动识别 HTTP/HTTPS/ALL 代理与 `NO_PROXY` 绕过列表，始终合并 `localhost,127.0.0.1,::1` 回环绕过；支持带凭据代理与 SOCKS（`reqwest` 的 `socks` 特性已启用）。
- 日志与错误输出不得包含代理 URL 中的用户名/密码；凭据只在内部构造请求客户端时使用。

## `SharedClient` 与刷新生命周期

- `SharedClient` 按当前 `ProxySettings` 缓存 `reqwest::Client`；代理设置变化时原子重建客户端，正在使用旧客户端的请求在完成后自然释放。
- `current_proxy_settings` 带约 2 秒 TTL；应用启动时刷新代理并后台启动 2 秒 watcher，使代理开关/切换无需重启即可生效。
- 需要动态代理的客户端通过 `SharedClient` 取得客户端或在请求前调用 `ProxySettings::apply`；Tauri updater 插件自身读取系统代理。

## 测试入口

- 单元测试覆盖环境变量解析/归一化、Windows 注册表与 macOS `scutil` 解析、凭据脱敏、`SharedClient` 在代理切换时的重建。
- 集成测试使用伪代理验证动态路由切换与 loopback 绕过；网络测试均离线使用本地 mock HTTP，不访问外网。
