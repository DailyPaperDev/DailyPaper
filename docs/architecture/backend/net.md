# 后端分层：共享网络与动态代理

`dailypaper-net` 为所有对外网络访问提供统一代理检测与共享 `reqwest` 客户端；采集、PDF 查找/下载/全文、AI provider 与元信息查询均通过它跟随系统/环境代理变化，避免各自解析代理或缓存过期连接。

## 代理检测与归一化

- `ProxySettings` 优先级为环境变量（`HTTP_PROXY`/`HTTPS_PROXY`/`ALL_PROXY`/`NO_PROXY`，大小写均可）高于平台系统设置；`HTTP_PROXY`/`HTTPS_PROXY` 缺省或无效时回退 `ALL_PROXY`。
- 代理 URL 仅接受 `http`/`https`/`socks4`/`socks4a`/`socks5`/`socks5h`；`socks://` 归一化为 `socks5://`，无 scheme 地址补齐 `http://`，要求存在有效 host，IPv6 自动加方括号。无效规则会被忽略并允许回退，代理规则初始化失败时只记录脱敏错误。
- 平台检测按当前操作系统自动选择，无需用户配置平台类型：
  - Windows 注册表 `ProxyEnable`/`ProxyServer`/`ProxyOverride`：`ProxyEnable` 接受任意非零 `REG_DWORD`，`ProxyServer`/`ProxyOverride` 支持 `REG_SZ` 与 `REG_EXPAND_SZ`。`ProxyServer` 为单地址时同时用于 HTTP/HTTPS；为 `http=`/`https=`/`socks=` 分协议格式时各协议独立生效，不把 `http=` 隐式扩展到 HTTPS；无 scheme 的 `socks=` 归一化为 `socks5://`。
  - macOS `scutil --proxy`：分别遵循 `HTTPEnable`/`HTTPSEnable`/`SOCKSEnable` 与对应 host/port；显式 `HTTPSEnable=0` 时 HTTPS 不套用 HTTP 代理（仅在该字段缺失时兼容回退到 HTTP 代理），SOCKS 启用时作为全协议代理；解析 `ExceptionsList` 与 IPv6 host。
  - Linux GNOME `gsettings` 的 `manual` 模式。
- `NO_PROXY`/`ProxyOverride` 支持 `,` 与 `;` 分隔、过滤 `<local>`/`<-loopback>`、`*` 全绕过、`*.example.org` 转 `.example.org`、去除 host 端口与 IPv6 方括号，并把 Windows IPv4 通配（如 `192.168.*`、`10.*`）转换为 CIDR。采用系统代理时与环境 `NO_PROXY` 合并去重，且始终合并 `localhost`、`127.0.0.1`、`::1` 回环绕过。
- 客户端构造使用显式 `Proxy::all`/`Proxy::http`/`Proxy::https` 并附 `NoProxy`，不使用 `Proxy::custom`（reqwest 的 custom 匹配器不会执行 `no_proxy` 过滤）；HTTP 与 HTTPS 代理相同时使用 `Proxy::all`，不同时按协议分别路由。未配置有效代理或 `NO_PROXY=*` 时显式调用 `no_proxy()`，同时禁用 reqwest 进程级系统代理缓存，避免陈旧检测结果粘滞。
- 日志与错误输出不得包含代理 URL 中的用户名/密码；错误消息使用 `without_url()` 脱敏，凭据只在内部构造请求客户端时使用。

## `SharedClient` 与刷新生命周期

- `SharedClient` 按当前 `ProxySettings` 缓存 `reqwest::Client`；代理设置变化时原子重建客户端，正在使用旧客户端的请求在完成后自然释放。
- 使用当前代理构建客户端失败时记录脱敏错误，重新应用原有 `configure` 后回退到无代理客户端，避免单条坏代理配置阻断全部网络请求；回退结果仍绑定当前设置缓存，代理继续变化时会再次重建。
- `current_proxy_settings` 带约 2 秒 TTL；应用启动时刷新代理并后台启动 2 秒 watcher，使代理开关/切换无需重启即可生效。
- 需要动态代理的客户端通过 `SharedClient` 取得客户端或在请求前调用 `ProxySettings::apply`；Tauri updater 插件自身读取系统代理。

## 测试入口

- 单元测试覆盖环境变量解析与 `ALL_PROXY` 回退、代理 URL scheme 校验/归一化、Windows 注册表（非零 DWORD、`REG_EXPAND_SZ`、单地址/分协议独立、SOCKS、通配 override 转 CIDR）与 macOS `scutil`（独立 HTTP/HTTPS/SOCKS 开关、IPv6、缺失 HTTPS 字段兼容回退、`ExceptionsList`）解析、`NO_PROXY` 分隔符/端口/通配/loopback 合并、凭据脱敏及 `SharedClient` 代理切换重建。
- 集成测试使用本地伪代理验证动态路由切换、loopback 绕过、通配 `NO_PROXY` 绕过与 HTTP/HTTPS 分协议代理路由；网络测试均离线使用本地 mock HTTP，不访问外网。
