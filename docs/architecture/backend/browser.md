# 后端分层：Tauri WebView 多出版社浏览器采集

`dailypaper-browser` 是不依赖 Tauri 的策略、限速、缓存、文献检索与页面提取领域 crate；`dailypaper-api/src/browser.rs` 是隐藏 WebView 采集适配层。Frontiers 与 MDPI 已通过 `BrowserPageFetcher`/`BrowserPageBridge` 接入 `dailypaper-collector` 的手动与定时采集，阅读 Agent 则通过 `BrowserLiteratureSearch` 复用同一套隐藏 WebView 与限速管线；前端不直接调用浏览器探测命令，来源开关由 Collector 设置统一保存。

## 发布商策略与合规边界

- 内置 Frontiers、MDPI、Springer Nature、Elsevier/ScienceDirect、Wiley 五家发布商策略，包含允许域名、最小请求间隔、抖动、瞬时失败退避、访问挑战退避与授权状态。
- 使用 Tauri WebView 的真实浏览器引擎、默认 User-Agent、JavaScript/TLS 能力与 1280×900 桌面视口完成渲染；不伪造 User-Agent 或浏览器指纹、不轮换代理、不自动求解 CAPTCHA，也不尝试绕过登录、付费墙或访问拒绝。
- `validate_publisher_url` 仅允许 `http`/`https`、无用户名/密码、标准端口且主机在发布商允许列表内的 URL；HTTP 仅用于兼容跳转，发布商页面默认使用 HTTPS。
- ScienceDirect 的 `robots.txt` 对通用 `User-agent: *` 设置 `Disallow: /`，因此 Elsevier 策略为 `AutomatedAccess::PolicyDenied`；默认返回策略错误并提示使用 Elsevier API/TDM 官方授权渠道，不发起页面导航。只有显式配置并精确授权目标主机时才允许覆盖该静态策略门槛。
- 发布商策略是代码内静态快照。新增出版社 provider 或扩大自动采集范围前，必须逐家复核最新 `robots.txt` 与使用条款，并优先采用官方 API/TDM 或 RSS 渠道。

| 发布商 | 允许主机 | 最小间隔 | 抖动 | 访问状态 |
| --- | --- | --- | --- | --- |
| Frontiers | `www.frontiersin.org`、`frontiersin.org` | 2s | 0–500ms | allowed |
| MDPI | `www.mdpi.com`、`mdpi.com` | 3s | 0–750ms | allowed |
| Springer Nature | `link.springer.com`、`springer.com`、`nature.com` 及其 `www` 主机 | 4s | 0–900ms | allowed |
| Elsevier / ScienceDirect | `www.sciencedirect.com`、`sciencedirect.com` | 5s | 0–1s | policy_denied（使用 API/TDM） |
| Wiley Online Library | `onlinelibrary.wiley.com`、`wiley.com` | 5s | 0–1s | allowed |

## 授权白名单与覆盖边界（默认强制）

- `DAILYPAPER_BROWSER_ROBOTS`：默认及未设置时为 `enforce`；只有显式设置为 `off` 时才允许按白名单覆盖当前策略的 `PolicyDenied`/robots 门槛。其它值视为非法配置。
- `DAILYPAPER_BROWSER_AUTHORIZED_HOSTS`：逗号分隔的精确主机名白名单；规范化忽略大小写与单个末尾点，不支持通配符、端口、scheme 或路径。空白条目忽略，任一非法主机名使整份配置失败。
- 仅当模式为 `off` 且目标 URL 主机精确命中白名单时，`BrowserAccessConfig::ensure_url_access` 才允许覆盖当前策略；未命中白名单仍返回 `PolicyDenied`，不在发布商允许域名内仍返回 `HostNotAllowed`。非 `PolicyDenied` 发布商保持原有允许策略。
- 覆盖范围贯穿初始请求校验、`on_navigation` 重定向、页面加载事件/探测、最终 URL 校验、`browser/cache.json` 缓存复验与文章链接提取；跳转到未授权主机或非允许主机会被拒绝。
- 覆盖不改变限速、抖动、指数退避、冷却、缓存、超时与窗口隔离，也不绕过 CAPTCHA、登录、付费墙、403/429 或访问挑战；不伪造 User-Agent/指纹、不轮换代理。
- 环境变量在应用启动时读取一次；非法模式、非 Unicode 或非法主机名按 fail closed 回退到 `enforce` 并输出错误日志，不保留部分白名单覆盖。

## 领域 crate（`dailypaper-browser`）

- `model.rs`：`PageMode`（`article`/`list`/`journal`）、`ArticleMetadata`、`JournalMetadata`、`ArticleLink`、`PageExtraction` 及按模式判断内容是否有效的 `has_content_for`；文章模型含 `sourceId`、`keywords` 等采集字段，列表提取额外携带 `nextPageUrl`/`totalItems`。`merge_list_page` 按 DOI/URL/标题定位并去重文章、补齐后续页缺失的 `sourceId`/关键词/摘要/期刊/ISSN 等元数据，按 URL 去重链接，同时合并期刊信息并保留首页标题/总数与末页下一页链接。
- `publishers.rs`：五家发布商策略表、别名解析、`ensure_automated_access` 与 URL 校验；新增 `RobotsMode`/`BrowserAccessConfig`，负责环境变量解析、精确主机白名单规范化、fail-closed 回退与按 URL 生效的访问判定。策略错误通过 `BrowserError::PolicyDenied`/`HostNotAllowed`/`InvalidConfig` 等稳定错误类型返回。
- `rate_limit.rs`：按域名串行预约请求时间槽，间隔为策略最小间隔加有上限的随机抖动；域名规范化忽略大小写、末尾点与 `www.` 前缀。`reserve` 只返回等待时长，调用方在锁外等待；瞬时失败按 `base_backoff` 指数退避到 `max_backoff`，访问挑战按挑战退避到 `max_challenge_backoff`，成功请求重置失败计数与冷却。
- `search.rs`：定义 `SearchSource::{PubMed, CrossRef, Nature}`、`SearchResultItem`/`SearchExtraction`、`SearchPolicy`、`build_search_url`、`validate_search_url` 与 `search_source_for_url`；PubMed/Crossref 按官方主机归类，Nature 仅 `/search` 搜索页归类为搜索，`/articles/...` 等页面落到 Springer Nature 发布商策略。每源配置 2s/3s/5s 最小间隔、抖动、瞬时退避与挑战冷却，并解析 PubMed/Crossref/Nature 合成 HTML 为无几何的文献条目。
- `cache.rs`：内存与磁盘 JSON 缓存，键为 `publisher|mode|无 fragment URL`；按模式提供 TTL（文章 12h、列表 15min、期刊 6h），默认最多 200 条、总量 32 MiB、单条 2 MiB，超限时淘汰最早抓取条目。自动翻页时每一页按自身 URL 独立缓存。磁盘写入先写同目录临时文件、设置私有权限后原子重命名，读取拒绝符号链接/非普通文件，损坏或版本不匹配文件回退为空缓存。
- `challenge.rs`：识别 Cloudflare、CAPTCHA、登录要求、403 访问拒绝与 429 限流；仅在未提取到有效内容时根据页面标记判定，避免正常论文包含 “access denied” 等字样时误报。挑战不会自动重试或求解，而是返回带等待秒数的 `BrowserError::Challenge`。
- `extract.rs`/`html.rs`/`js_value.rs`/`nuxt.rs`：`extract_page` 保持默认强制策略，`extract_page_with_access` 使用与 WebView 适配层相同的有效访问策略；解析 `citation_*` meta、Dublin Core、Open Graph、JSON-LD（`ScholarlyArticle`/`Periodical`）、canonical、文章列表链接并规范化 DOI、日期与关键词。Frontiers 在 Nuxt 返回对象中定向扫描深层 `articles` 数组与 `$props.items` 文章数组，不再依赖固定的 4 KiB 扫描窗口，并通过 DOI 或 Frontiers 文章 URL 过滤 research-topic 等非文章条目；文章字段提取 `articleId`、规范化日期（`publishedDate`，缺失时回退 `acceptedDate`/`recentDate`）、作者、摘要、期刊/ISSN、`articleType`、`articleVolume`、语言与 `pdfUrl`/`pdfURL`，并从 `currentJournal` 补齐期刊名、slug/URL 与电子/印刷 ISSN。Springer Nature 与 Wiley 使用通用元数据与文章 URL 规则提取列表链接。
- MDPI 使用 `__NUXT_DATA__` 压缩引用数组解析真实页面结构：列表容器支持 `articles`、`latest`、`highlyAccessed`、`featured` 等文章数组，文章字段兼容 `id`（`sourceId`）、`reference.doi`、规范化 `pubdate`、字符串/对象作者、嵌套 `journal.name` 与 `issn`、`keywords`/`taxonomyConcepts`/关键词标签、语言、`contentType`、`pdfExists`（为 `false` 时不生成 PDF 链接）与 `journal.totalArticles` 总数回退，按 DOI/URL/标题去重；期刊信息兼容 `journal-base-*` 与 `journal-header-simple-*`。列表模式优先解析标准 `<link rel="next">`，相对于 `base` 解析、去 fragment、校验发布商允许域名与当前授权规则后写入 `nextPageUrl`；无标准链接时仅允许受控续页回退：MDPI `/search` 的 `More Articles` 与 `/most-recent` 的 `See All Most Recent Articles`，Frontiers `/articles` 的 `See All`/`Next`，同当前页或域外链接仍会被忽略。

## Agent 文献检索与直接 URL 渲染

- `publishers.rs` 新增 `publisher_for_url` 将已知发布商主机映射到五家策略；`validate_public_http_url` 统一拒绝非 `http`/`https`、带用户名/密码与非标准端口的 URL。
- `BrowserLiteratureSearch` 实现 `dailypaper_agent::LiteratureSearch`，查询与 URL 模式均复用隐藏 WebView 的串行操作锁、域名限速/抖动、退避、冷却、挑战检测与导航作用域；固定最大 HTML 8 MiB，不并行请求，也不绕过登录、CAPTCHA 或策略拒绝。
- 查询模式将 `build_search_url` 生成的 PubMed/Crossref/Nature 搜索页交给隐藏 WebView 渲染，等待页面稳定后在 4s 渲染窗口内提取最多 20 条结果；`auto` 回退顺序由 Agent 工具控制。结果页 HTML 存入进程内 `SearchCache`，键为去 fragment 的 URL，15 分钟过期、最多 24 条/总量 32 MiB，返回时按调用方 `limit` 截断且不附带 HTML。
- URL 模式先按搜索主机、已知发布商主机、精确授权白名单的优先级解析策略：PubMed/Crossref/Nature 搜索 URL 归 `Search`，Springer Nature/Wiley/MDPI/Frontiers 等发布商 URL 归 `Publisher`，ScienceDirect 默认返回 `PolicyDenied`，未知公网主机默认 `HostNotAllowed`；仅当 `DAILYPAPER_BROWSER_ROBOTS=off` 且主机在 `DAILYPAPER_BROWSER_AUTHORIZED_HOSTS` 中时才允许未知主机的 `AuthorizedHost` 策略。渲染后的 HTML 仅返回给 Agent 层保存为会话临时文件，浏览器层不直接把整页 HTML 暴露为前端 IPC；Agent 随后使用 `readHtml` 按 `fileId` 从该会话文件分段读取，不接收或传递文件路径。

## Tauri 隐藏 WebView 适配层

- `dailypaper-api/src/browser.rs` 以单例隐藏窗口 `publisher-collector` 加载页面：`visible(false)`、`skip_taskbar(true)`、`decorations(false)`、`devtools(false)`、`incognito(true)`，不复用主窗口 Cookie。
- `on_navigation` 仅允许 `about:blank` 或当前导航作用域通过 `BrowserAccessConfig::ensure_url_access` 的有效策略检查（发布商允许主机 + 当前 robots/白名单规则）；`on_new_window` 拒绝新窗口，`on_download` 拒绝下载，`on_permission_request` 拒绝权限请求。窗口 label 未列入 `capabilities/default.json` 或 `capabilities/pdf-window.json`，因此远程页面没有 Tauri IPC 权限。
- 每次请求由 `BrowserRuntimeState.operation` 异步互斥锁串行执行；Throttle、缓存、页面加载广播通道、访问配置与当前导航作用域均保存在运行时状态中。`BrowserRuntimeState::from_env()` 在 `setup` 阶段读取一次环境变量并在非法时回退到强制模式。缓存经 `Storage::private_file_path("browser/cache.json")` 落到数据目录私有路径。
- 复用隐藏窗口前先导航并确认回到 `about:blank`，失败则销毁重建，避免同 URL 刷新读取到旧页面；请求结束后窗口同样回到空白页。
- 页面加载等待以 `on_page_load(Finished)` 事件为主、`readyState == "complete"` 探测为兜底，超时 30s；加载后等待 450ms 稳定，再在 4s 渲染窗口内轮询提取，单次脚本/提取超时分别为 8s/10s，HTML 上限 8 MiB。超时或窗口错误会销毁隐藏窗口以便下次重建。
- 单页缓存/冷却/限速/导航/挑战处理抽取为内部步骤；`browser_extract_page` 可选 `maxPages`（默认 1，允许 1–20）仅在列表模式下顺序跟随 `nextPageUrl` 自动翻页。已访问请求 URL 与最终 URL 会记录在集合中，遇到循环、发布商域外或授权范围外下一页、达到 `maxPages`，或聚合文章数达到正数 `totalItems` 即停止；达到上限时保留当前页的 `nextPageUrl` 供调用方继续。每页独立遵守相同的授权校验、缓存、域名最小间隔、抖动、冷却、页面加载和挑战检测，不并发请求也不绕过限速；聚合结果取各页最早过期时间与最后页最终 URL，任意页走网络则来源为 `Network`，全部命中缓存则为 `Cache`。新抓取页会先写入单页缓存再继续下一页，后续页错误会更新对应冷却并返回错误。
- 挑战或瞬时失败会更新对应域名冷却/退避；处于冷却期时直接返回 `BrowserError::Cooldown`，不发起新请求。单页失败不隐式重试，避免放大上游流量。
- 缓存复验同时检查最终 URL 与 `nextPageUrl` 是否仍满足当前发布商策略/授权白名单；不满足时缓存失效并重新加载。响应返回发布商、模式、请求 URL、最终 URL、缓存/网络来源、抓取与过期时间及 `PageExtraction`；错误统一映射为可读中文信息。

## IPC 边界

| 命令 | 输入 | 输出 | 说明 |
| --- | --- | --- | --- |
| `get_browser_publishers` | 无 | `Vec<BrowserPublisherInfo>` | 返回发布商标识、允许主机、限速参数与策略状态/替代渠道，供后续设置页或探测工具使用 |
| `browser_extract_page` | `publisher`、`mode`、`url`、可选 `forceRefresh`、可选 `maxPages` | `BrowserPageResponse` | 校验发布商、模式、URL、`maxPages`（1–20，默认 1）与有效访问策略后读取缓存或通过隐藏 WebView 提取；列表模式可顺序跟随安全的 `rel=next` 或受控出版社续页链接翻页，达到 `totalItems` 时提前停止；ScienceDirect 默认在导航前返回策略错误，仅显式 `off` + 精确白名单命中时允许 |

两个命令已在 `dailypaper-api/src/lib.rs` 导出并在 `src-tauri/src/lib.rs` 注册；`setup` 注册 `BrowserRuntimeState::from_env()`，初始化阶段把它包装为 `BrowserPageBridge` 注册到 `CollectorManager`，并以 `BrowserLiteratureSearch` 注入 `AgentService`。前端没有直接调用这两个探测命令或浏览器检索接口；Frontiers/MDPI 的采集由 Collector 设置与手动/定时触发驱动，Agent 检索由模型工具调用驱动。

## 测试与 Collector 接入

- `dailypaper-browser/tests/` 全部使用合成 HTML/JSON 与临时目录，不访问真实网站：`publishers.rs` 覆盖策略/别名/URL 校验、`publisher_for_url`、`validate_public_http_url`、ScienceDirect 默认拒绝、robots 模式解析、精确白名单与非法配置 fail closed，`rate_limit.rs` 覆盖域名预约、抖动上限、指数退避与冷却，`cache.rs` 覆盖 TTL、淘汰、私有权限、原子写入与损坏/符号链接回退，`challenge.rs` 覆盖挑战识别与正常内容不误判，`search.rs` 覆盖 PubMed/Crossref/Nature 搜索 URL 与合成结果提取、Nature 搜索页/文章页归类与主机校验，`extract.rs` 覆盖通用元数据、Frontiers 深层 `articles`/`homeComponents.items`、`currentJournal`/总数、`rel=next`/`See all` 续页与非文章过滤，以及 MDPI 首页分区合并/去重、搜索页 `count`/作者结构/`id`/关键词/`pdfExists`/`journal.totalArticles`、`More Articles`/`See All Most Recent Articles` 续页、`journal-header-simple`、列表合并补齐字段、Springer/Wiley 链接/DOI 与授权覆盖下的提取/链接过滤。
- `dailypaper-api/src/browser.rs` 单元测试覆盖请求校验、`maxPages` 边界、聚合 `totalItems` 达峰停止、下一页循环/域外/未授权主机过滤、授权覆盖边界、导航作用域、缓存最终 URL 与 `nextPageUrl` 复验、文献检索 URL 策略解析、`SearchCache` TTL/淘汰、回调 JSON 兼容解析、发布商列表与错误分类；隐藏 WebView 的真实加载行为需要在桌面环境中手工验收，不能由离线测试替代。
- `dailypaper-collector` 的 `BrowserPageFetcher` 隔离 Tauri 依赖，`BrowserProvider` 负责 Frontiers/MDPI 的 `journalUrls`/已选期刊校验、`maxPages` 透传、字段映射、日期/关键词过滤与已知论文跳过；`dailypaper-collector/tests/browser_provider.rs` 覆盖正常映射、相对 URL、发布商校验、部分失败、缺失运行时与 `CollectorManager` 定时触发。`BrowserPageBridge`、探测命令、`BrowserLiteratureSearch` 与 Collector 共享同一个 `BrowserRuntimeState`，因此手工探测、自动采集与 Agent 检索共享串行锁、限速、冷却、搜索缓存与窗口资源。
- Frontiers/MDPI 已进入七来源 `KNOWN_SOURCES`、配置 v7、设置页/引导页来源开关与 `paper_sources` 论文池白名单；新增出版社仍需实现策略/提取规则与 provider 映射，按发布商逐一确认授权渠道，不要把浏览器采集包装成绕过限流或访问控制的手段。
