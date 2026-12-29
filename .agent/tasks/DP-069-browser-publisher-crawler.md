---
id: DP-069
title: Tauri WebView 多出版社浏览器采集引擎
status: in_progress
priority: P0
area: collection
created: 2026-12-29
owner: dwpeng
branch: task/DP-069-browser-publisher-crawler
claimed_at: 2026-12-29
---

# DP-069 Tauri WebView 多出版社浏览器采集引擎

## 目标

基于 Tauri 内置 WebView 构建可复用的浏览器采集引擎，用真实浏览器引擎完成页面渲染与脚本执行，为后续 Springer Nature、MDPI、Elsevier、Wiley、Frontiers 等出版社的公开论文采集提供统一基础设施。通过串行域名调度、自然抖动、指数退避、磁盘缓存和挑战页检测降低请求频率，而不是伪造指纹、轮换代理或绕过访问控制。

## 当前基线

- 现有采集来源为 Europe PMC、PubMed、bioRxiv、arXiv、OpenAlex，全部通过 HTTP API/RSS 获取，不覆盖依赖 JS 渲染或需要浏览器会话的出版社页面。
- GA4 已使用隐藏 `WebviewWindow`、`incognito`、导航白名单、禁止新窗口/下载与隔离页面完成上报（`dailypaper-api/src/ga.rs`），可复用其隔离与生命周期模式。
- Tauri 2.13.1 提供 `WebviewWindowBuilder`、`navigate`、`eval_with_callback`、`on_page_load`、`on_navigation`、`on_new_window`、`on_download` 与权限请求拒绝能力。
- 目前缺少发布商域名配置、页面加载等待、结构化提取、限速/退避、缓存、挑战页检测及浏览器适配层。

## 范围与验收标准

- 新增独立纯逻辑 crate（拟名 `dailypaper-browser`），不依赖 Tauri，便于单元测试：
  - 定义 Frontiers、MDPI、Springer Nature、Elsevier、Wiley 发布商配置，包含允许域名、最小请求间隔、抖动、重试与策略边界。
  - 实现按域名串行预约的限速器：最小间隔 + 抖动、失败/挑战后指数退避与冷却、成功恢复，并提供可注入时间以便测试。
  - 实现内存 + 可选磁盘缓存（按 URL/模式/发布商键、TTL、原子写入、容量控制），避免重复访问。
  - 实现通用文章元数据提取（`citation_*` meta、JSON-LD、canonical、标题/作者/摘要/DOI/期刊/日期）与列表链接提取；为 Frontiers、MDPI 提供结构化数据提取，为 Springer Nature、Elsevier、Wiley 提供元数据与列表链接策略。
  - 对挑战页（Cloudflare/CAPTCHA/登录/访问拒绝）、策略禁止、超时、空结果给出稳定错误类型；禁止自动解决 CAPTCHA、绕过登录/付费墙、伪造 UA 或指纹规避。
- 在 `dailypaper-api` 实现 Tauri WebView 适配层：
  - 单例隐藏 `WebviewWindow`，使用真实 WebView 默认 UA/JS/TLS 能力与桌面视口；独立 profile，不复用主窗口 cookie。
  - 串行导航、页面加载与资源稳定等待、`eval_with_callback` 安全提取（脚本内 try/catch）、超时恢复。
  - 禁止新窗口、下载与权限请求；仅允许 `http/https` 导航，阻止危险 scheme，并在提取前校验最终域名属于当前发布商。
  - 远程页面不授予 Tauri IPC；`on_navigation` 不误伤页面子资源/iframe。
- 暴露受校验的 Tauri 命令用于探测与后续接入：仅接受已知发布商、合法模式和允许域名，返回结构化页面结果。
- 对 ScienceDirect 等 robots 明确禁止通用抓取或强制挑战的站点，默认返回策略错误并提示使用官方 API/TDM，不进行自动规避。
- 单元测试覆盖限速、退避、缓存、挑战检测、Frontiers/MDPI 结构化解析与通用元数据提取；Rust workspace 检查、格式、clippy、测试与 `git diff --check` 通过。
- 同步更新任务文档、后端架构/索引、采集功能文档与必要说明。

## 计划修改的共享文件

- `src-tauri/Cargo.toml`、`src-tauri/Cargo.lock`
- `src-tauri/crates/dailypaper-browser/`（新 crate）
- `src-tauri/crates/dailypaper-api/`、`src-tauri/src/lib.rs`
- `docs/features/collection.md`、`docs/architecture/backend/collector.md`、`docs/backend-index.md`
- `.agent/tasks/README.md`、本任务文件

## 待确认项

- 后续将浏览器采集结果接入各出版社正式 provider 与设置页开关时，需按发布商策略逐一确认 robots/ToS 与官方 API/TDM 方案。
