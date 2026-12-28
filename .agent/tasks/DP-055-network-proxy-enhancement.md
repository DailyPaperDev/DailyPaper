---
id: DP-055
title: 修复并增强动态代理与网络客户端
status: done
priority: P0
area: network
created: 2026-12-28
dependencies:
  - DP-030
owner: dwpeng
branch: task/DP-055-network-proxy-enhancement
claimed_at: 2026-12-28
---

# DP-055 修复并增强动态代理与网络客户端

## 目标

修复本机开启代理后应用无法可靠通过代理发送请求的问题，确保环境变量代理与 Windows/macOS/Linux 系统代理都能被正确解析、应用到共享 HTTP 客户端，并且 `localhost`、`NO_PROXY` 与系统例外规则被可靠绕过。

## 当前基线

- `dailypaper-net` 通过 `SharedClient` 为采集、PDF 与 AI 请求提供动态代理客户端，但 `ProxySettings::apply` 使用 `Proxy::custom`；reqwest 0.13.5 的 custom 匹配器不会执行 `no_proxy` 过滤。
- Windows 注册表解析只接受字面量 `0x1` 和 `REG_SZ`，且 IPv4 通配与非零 `REG_DWORD` 未归一化。
- 代理 URL scheme 校验不足，无效的 `HTTP_PROXY`/`HTTPS_PROXY` 不会回退到有效 `ALL_PROXY`；客户端构建失败时错误路径也需避免泄露代理凭据。

## 范围

1. 将客户端代理配置改为显式 `Proxy::all`/`Proxy::http`/`Proxy::https` 与 `NoProxy`，支持 HTTP/HTTPS 分协议代理和 `NO_PROXY=*`。
2. 校验并归一化代理 URL：支持 `http`/`https`/`socks4`/`socks4a`/`socks5`/`socks5h`，`socks://` 归一化为 `socks5://`，无 scheme 补齐 `http://`，IPv6 自动加方括号，无效协议变量回退 `ALL_PROXY`。
3. 增强 `NO_PROXY`/Windows `ProxyOverride`：支持逗号/分号、`<local>`/`<-loopback>`、`*`、`*.domain`、端口与 IPv6 括号，将 Windows IPv4 通配转换为 CIDR，并合并系统例外、环境 `NO_PROXY` 与 loopback。
4. 增强 Windows 注册表 `ProxyEnable`（任意非零 DWORD）、`ProxyServer`/`ProxyOverride`（`REG_SZ`/`REG_EXPAND_SZ`）解析。
5. 按平台语义自动处理代理差异：Windows 单地址同时应用于 HTTP/HTTPS，分协议 `http=`/`https=`/`socks=` 独立生效；macOS 遵循独立 `HTTPEnable`/`HTTPSEnable`/`SOCKSEnable`，显式关闭 HTTPS 时不套用 HTTP 代理。
6. `SharedClient` 构建失败时记录脱敏错误并回退无代理客户端；刷新日志仅记录布尔值和绕过条目数量，不输出代理地址或凭据。
7. 补充离线集成测试与文档，覆盖 loopback 绕过、通配 `NO_PROXY` 绕过、HTTP/HTTPS 分协议代理、平台差异解析与代理切换。

## 验收标准

- 开启本地代理时，外部 HTTP/HTTPS 请求按协议通过对应代理发送；代理切换后无需重启即可生效。
- `localhost`、`127.0.0.1`、`::1` 及 `NO_PROXY`/Windows `ProxyOverride` 匹配目标绕过代理。
- 无效代理地址不会使应用崩溃或泄露凭据，并能在存在有效 `ALL_PROXY` 时回退。
- `dailypaper-net` 单元/集成测试、workspace 格式检查、`cargo check`、`cargo clippy` 与相关文档校验通过。

## 待确认项

无。Tauri updater 插件启用自带 `system-proxy` 能力，不新增自定义 updater IPC。

## 实现记录

- `src-tauri/crates/dailypaper-net/src/lib.rs`：`ProxySettings::apply` 改为显式 `Proxy::all`/`Proxy::http`/`Proxy::https` + `NoProxy`，修复 reqwest custom 匹配器忽略 `no_proxy` 的问题；补充代理 URL scheme 校验/归一化、`ALL_PROXY` 回退、Windows 注册表 `REG_DWORD`/`REG_EXPAND_SZ` 解析、`NO_PROXY`/`ProxyOverride` 多分隔符与 IPv4 通配转 CIDR、系统/环境绕过列表合并及日志脱敏。
- `src-tauri/crates/dailypaper-net/src/lib.rs`：按平台差异统一归一化，Windows 单 `ProxyServer` 同时用于 HTTP/HTTPS、分协议条目互不串用，macOS `scutil` 独立遵循 HTTP/HTTPS/SOCKS 开关并在缺失 `HTTPSEnable` 时才兼容回退 HTTP 代理。
- `src-tauri/crates/dailypaper-net/src/lib.rs`：`SharedClient` 构建失败时记录脱敏错误，并按原有配置回退到无代理客户端；`refresh_proxy` 仅记录代理布尔状态和绕过条目数量。
- `src-tauri/crates/dailypaper-net/tests/proxy.rs`：新增 loopback 绕过、通配 `NO_PROXY`、`NO_PROXY=*` 全绕过与 HTTP/HTTPS 分协议代理路由集成测试，保留动态代理切换测试。
- 同步更新 `README.md`、`docs/architecture/backend/net.md`、`docs/features/onboarding-settings.md`、`docs/workflows/verification.md` 与任务索引。

## 验证结果

- 静态检查：`cargo fmt --all -- --check`；清除代理环境变量后 `cargo check --workspace --all-targets --offline` 与 `cargo clippy --workspace --all-targets --offline -- -D warnings` 通过。
- 网络 crate：`cargo test -p dailypaper-net --offline` 通过（14 个单元测试 + 5 个集成测试），覆盖代理 URL 校验/回退、Windows 单地址/分协议独立与 macOS 独立 HTTP/HTTPS/SOCKS 开关、凭据脱敏、`NO_PROXY` 归一化、动态切换、loopback/通配绕过与 HTTP/HTTPS 分协议路由。
- 受影响消费者：`cargo test -p dailypaper-collector -p dailypaper-pdf -p dailypaper-ai --offline` 全部通过（collector 69、pdf 69、ai 13，共 151 项）。
- 真实代理探针：在 WSL 中通过本机代理 `http://172.25.32.1:7897` 访问 `https://api.biorxiv.org/details/biorxiv/2026-12-20/2026-12-28/0` 与 GitHub release `latest.json` 均返回 `200 OK`；Windows 注册表 `ProxyEnable`、`ProxyServer` 与 `ProxyOverride` 规则可正确解析并归一化。
- `git diff --check` 通过。
