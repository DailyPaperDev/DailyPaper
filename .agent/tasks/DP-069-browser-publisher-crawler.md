---
id: DP-069
title: Tauri WebView 多出版社浏览器采集引擎
status: done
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

- 已加入默认强制与精确授权白名单覆盖；后续将浏览器采集结果接入各出版社正式 provider 与设置页开关时，仍需按发布商策略逐一确认 robots/ToS 与官方 API/TDM 方案。

## 实现结果

- 新增 `src-tauri/crates/dailypaper-browser/` 纯逻辑 crate：发布商策略/域名校验、按域名串行限速与抖动、指数退避/冷却、TTL/容量/原子私有缓存、挑战页检测、通用 meta/JSON-LD 提取、Frontiers/MDPI Nuxt 解析及 Springer Nature/Wiley 链接与 DOI 提取；ScienceDirect 明确返回 `PolicyDenied` 并提示官方 API/TDM。
- 新增 `src-tauri/crates/dailypaper-api/src/browser.rs`：单例隐藏 `publisher-collector` WebView，使用真实默认浏览器引擎；限制导航域名并拒绝新窗口/下载/权限请求；页面加载事件 + 探测兜底、超时重建、空白页复位、串行操作锁、域名限速、磁盘缓存与挑战冷却；远程页面未授予 Tauri IPC。
- 新增 `RobotsMode`/`BrowserAccessConfig` 与 `BrowserRuntimeState::from_env()`：默认 `enforce`，仅 `DAILYPAPER_BROWSER_ROBOTS=off` 且目标精确主机在 `DAILYPAPER_BROWSER_AUTHORIZED_HOSTS` 白名单内时允许覆盖 `PolicyDenied`；覆盖贯彻请求、`on_navigation`、页面加载、最终 URL、缓存复验与提取链接，非法模式或主机名按 fail closed 回退强制模式。限速、抖动、退避、缓存、挑战冷却、超时与窗口隔离保持不变，不绕过 CAPTCHA、登录、付费墙、403/429，不伪造 UA/指纹或轮换代理。
- 注册 `get_browser_publishers` 与 `browser_extract_page` 命令，在 `src-tauri/src/lib.rs` 管理 `BrowserRuntimeState`；未接入 `dailypaper-collector` 定时 provider 或前端界面。
- 优化 Frontiers 列表提取：在 Nuxt 返回对象中定向扫描深层 `articles` 与 `homeComponents[*].$props.items` 文章数组，支持压缩参数与 Unicode 转义 URL，过滤 research-topic 等非文章条目；真实期刊首页提取 4 篇/4 条链接，文章列表页提取 24 篇/24 条链接。
- 当前包含 47 项离线集成测试与 12 项 API 单元测试（含 11 项浏览器适配层测试），全部使用合成数据或临时目录，不访问真实网站。
- 同步更新后端架构、workspace IPC、采集架构/功能、文档索引、验证记录与任务索引。

## 验证结果

- `cargo fmt --all -- --check`：通过。
- `cargo check --workspace --all-targets --offline --locked`：通过。
- `cargo clippy --workspace --all-targets --offline --locked -- -D warnings`：通过。
- `cargo test -p dailypaper-browser --offline --locked`：47 项通过。
- `cargo test -p dailypaper-api --offline --locked -- --test-threads=1`：12 项单元 + 32 项集成通过。
- `cargo test --workspace --offline --locked -- --test-threads=1`：完整运行通过。
- 前端：`npm run typecheck`、`npm run build`、`npm run test:css -- --testTimeout=15000`（8 文件 / 140 项）、`npm test -- --testTimeout=15000`（83 文件 / 1201 项）通过。
- `git diff --check`：通过。
- 未执行真实桌面 `npm run tauri:dev` 手工验收；正式接入出版社定时采集前仍需复核各站 `robots.txt`/ToS 并优先确认官方 API/TDM 渠道。

## MDPI 重构与自动翻页（2026-12-30）

- 重构 `dailypaper-browser` 的 MDPI Nuxt 解析：支持期刊首页 `latest`/`highlyAccessed`/`featured` 分区合并与去重、搜索页/最新文章页 `articles`+`count`、`reference.doi`、字符串/对象作者、嵌套 `journal.name`/`issn`、`journal-base-*` 与 `journal-header-simple-*`；列表结果新增 `totalItems` 与 `nextPageUrl`。
- 列表提取解析标准 `<link rel="next">`：相对 `base` 解析、去 fragment、校验发布商域名与有效授权规则，忽略域外或与当前页相同的下一页链接。
- `BrowserExtractOptions` 重构单页抓取流程，`browser_extract_page` 新增可选 `maxPages`（默认 1，允许 1–20）；列表模式顺序跟随 `nextPageUrl`，逐页执行相同的缓存/冷却/限速/挑战处理，记录已访问请求与最终 URL 防止循环，达到上限保留下一页链接；缓存复验同时检查 `final_url` 与 `nextPageUrl`，任意后续页失败更新冷却并返回错误，已抓取页保留在单页缓存中。
- 验证：新增 MDPI 首页/搜索/期刊头/合并去重/下一页过滤测试及 API `maxPages`、下一页循环/域外/授权和缓存复验测试；`dailypaper-browser` 41 项测试、`dailypaper-api` 11 项单元 + 32 项集成测试通过；`cargo fmt --all -- --check`、`cargo check --workspace --all-targets --offline --locked`、`cargo clippy --workspace --all-targets --offline --locked -- -D warnings` 与 `git diff --check` 通过。真实本地 MDPI 样本（Genes 期刊首页/最新文章/搜索第 1-2 页）分别验证 14 篇与 50 篇、`totalItems = 15637` 及第 2/3 页 `nextPageUrl`。
- 未完成项：未运行真实桌面 `npm run tauri:dev` 验证隐藏 WebView 连续导航；下一次发布或接入正式 provider 前需手工验收自动翻页。

## Frontiers/MDPI 自动解析与翻页补全（2026-12-30）

- 数据模型：`ArticleMetadata` 新增 `source_id` 与 `keywords`，`merge_list_page` 在按 DOI/URL/标题去重时补齐后续页的缺失字段，并合并 `JournalMetadata` 与保留 `totalItems`/末页 `nextPageUrl`。
- Frontiers 解析：列表页支持 `articles`/`homeComponents[*].$props.items`，提取 `articleId`、`publishedDate`（缺失回退 `acceptedDate`/`recentDate`）并规范化为 ISO 日期、作者、摘要、期刊/ISSN、`articleType`、卷号、语言、`pdfUrl`/`pdfURL`，以及 `currentJournal` 的期刊名、slug/URL、电子/印刷 ISSN；同时支持标准 `rel=next` 与 `/articles` 的 `See All` 受控续页回退。
- MDPI 解析：支持 `id`、`reference.doi`、规范化 `pubdate`、关键词（`keywords`、`taxonomyConcepts`、关键词标签）、语言、`contentType`、`pdfExists=false` 时禁用 PDF 链接、`journal.totalArticles` 总数回退；续页覆盖标准 `rel=next`、`/most-recent` 的 `See All Most Recent Articles` 与 `/search` 的 `More Articles`，均经过域名/授权/去 fragment/非当前页校验。
- 自动翻页终止：API 在循环、域外/未授权下一页、达到 `maxPages` 或聚合文章数达到正数 `totalItems` 时停止，避免持续请求；每页仍复用缓存、域名最小间隔+抖动、挑战检测与冷却。
- 验证：`dailypaper-browser` 47 项、`dailypaper-api` 12 项单元 + 32 项集成测试通过；清除代理后 `cargo fmt --all -- --check`、`cargo check --workspace --all-targets --offline --locked`、`cargo clippy --workspace --all-targets --offline --locked -- -D warnings`、`cargo test --workspace --offline --locked -- --test-threads=1` 与 `git diff --check` 通过。真实样本验证 Frontiers 首页/列表页 4/24 篇及 `totalItems=37307`、MDPI Genes 首页/最新页/搜索页 14/50/50 篇与完整续页链。
- 未完成项：未在真实桌面运行 `npm run tauri:dev` 手工验收隐藏 WebView 连续导航；浏览器结果尚未接入 `dailypaper-collector` 定时 provider。

## 接入 dailypaper-collector（2026-12-30）

- `dailypaper-collector` 新增 `BrowserPageFetcher`、`BrowserPageRequest`、`BrowserPageResult` 与 `BrowserProvider`，支持 `frontiers` 和 `mdpi` 两个浏览器来源；`collect_with_progress_and_browser` 与 `CollectorManager::set_browser_fetcher` 将浏览器抓取接入手动 `trigger` 和定时 `tick`，与 OpenAlex 合并后 `KNOWN_SOURCES` 为七来源。
- Tauri 侧新增 `BrowserPageBridge`，复用共享 `BrowserRuntimeState`，与探测命令共享串行互斥锁、限速、抖动、缓存与冷却；浏览器来源在同一个隐藏 WebView 中串行抓取，翻页受 `maxPages`、`totalItems`、循环 URL 检测和授权域名校验约束。
- `config/collector.json` 升级到 `version = 7`，`SourceConfig` 新增 `journalUrls` 与 `maxPages`（1–20）；`version < 7` 迁移合并补齐 OpenAlex/Frontiers/MDPI 默认来源、保留用户覆盖，并覆盖两个并行 v6 配置的升级路径；保存缺失来源时从内置默认配置补齐。
- `dailypaper-storage` 论文池来源白名单新增 `frontiers`、`mdpi`，浏览器来源论文可进入论文池与每日推荐；核心来源常量、设置页与首次启动引导同步为七来源。
- 新增 `browser_provider.rs` 6 项测试，覆盖 provider 抓取、翻页/错误传播以及 `CollectorManager` 定时触发使用已注册浏览器 fetcher 的端到端路径；配置、配置迁移与存储论文池回归测试同步更新。
- 验证：`cargo fmt --all -- --check`、`cargo check --workspace --all-targets --offline --locked`、`cargo clippy --workspace --all-targets --offline --locked -- -D warnings`、`cargo test --workspace --offline --locked -- --test-threads=1` 全部通过；`npm run typecheck`、`npm test -- --testTimeout=15000`（83 文件 / 1201 项）、`npm run build` 通过；`git diff --check` 通过。
- 未完成项：尚未在真实桌面运行 `npm run tauri:dev` 手工联网验收隐藏 WebView 的连续导航与出版社定时采集。
