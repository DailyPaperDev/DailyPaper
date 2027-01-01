# 运行与验证

测试分层、用例放置、mock/隔离边界与断言规范见 [testing.md](testing.md)；本文件聚焦运行命令、发布/自动更新验证、真实桌面验收与数据安全。

## 环境与启动

需要 Node.js/npm、Rust 1.95+、Cargo 与平台 Tauri 构建依赖：Linux GTK 3/WebKitGTK 4.1/librsvg 开发包，Windows WebView2，macOS Xcode Command Line Tools。首次使用先安装前端依赖：

```sh
npm install
```

桌面开发启动（在仓库根目录执行，Vite 与 Tauri 由 `beforeDevCommand` 自动拉起）：

```sh
npm run tauri:dev
```

构建与打包：

```sh
npm run typecheck
npm run build
npm run tauri:build
```

前端只通过 Tauri IPC 与 Rust 后端通信，启动不再需要 Python、`uv`、本地 8765 服务、Vite API 代理或浏览器打开。debug 构建默认数据目录为 `runtime/`；可用 `DAILYPAPER_DATA_DIR` 指定其他数据目录。数据目录、数据库/PDF 资源覆盖与迁移见 [README.md](../../README.md) 与 [data-management.md](../features/data-management.md)。若端口 5173 被其他服务占用，先确认进程属于自己再处理，不要误杀其他服务。

## 提交前验证

代码改动在提交/标记 PR Ready 前至少运行：

```sh
cd src-tauri
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
# 本地 mock 测试走 127.0.0.1，运行测试时建议清除可能继承的代理环境变量
env -u ALL_PROXY -u HTTP_PROXY -u HTTPS_PROXY -u http_proxy -u https_proxy -u all_proxy cargo test --workspace

cd ..
npm run typecheck
npm run build
npm test
git diff --check
```

- Rust 依赖集中声明在 `src-tauri/Cargo.toml` 的 `[workspace.dependencies]`，成员通过 `workspace = true` 引用；依赖变化提交根 `Cargo.toml` 与 `Cargo.lock`。
- crate 级集成测试位于各 `src-tauri/crates/<crate>/tests/`，按模块拆分文件；共享 mock HTTP/临时数据库支持放 `tests/support/mod.rs`。可单独运行 `cargo test -p <crate>` 快速迭代，合并前运行 `cargo test --workspace`。
- `dailypaper-api` 集成测试共享临时 SQLite 连接池，必须单线程运行，避免并发打开数据库触发 `PoolTimedOut`：`env -u ALL_PROXY -u HTTP_PROXY -u HTTPS_PROXY -u http_proxy -u https_proxy -u all_proxy cargo test -p dailypaper-api --offline -- --test-threads=1`。其它 crate 可并行运行。
- 核心测试覆盖：
  - `dailypaper-storage`：schema 初始化/增量迁移（含 0005 库成员/0006 论文别名/0007 回收站/0011 Agent 标注字段）、bootstrap/签名、paper sources、采集事务与预印本→期刊升级合并、私有文件路径/权限/符号链接防护、显式数据目录迁移、AI provider/功能开关/缓存、评分/档案、推荐偏好、收藏/分页/Markdown、每日快照、PDF 元数据/标注（含 Agent pending 生命周期、旧标注 `attachment_id=NULL` 兼容）、Library 分组/标签/多附件/DOI 与标题规范化去重/重复候选查询/替换更新元信息/标签重命名/回收站删除恢复/CrossRef 刷新元数据/分页搜索排序、Agent 会话 SQLite 镜像/FTS/LIKE 搜索（按 `paper_id` 过滤）与原子重建（`tests/library.rs`、`tests/collection.rs`、`tests/annotations.rs`、`tests/agent.rs`、`tests/migration.rs`）。
  - `dailypaper-recommend`：引擎多维评分/解释/无信号与意图门控（含 bioRxiv 预印本按主题/意图正常评分）、论文池分页/筛选/排序（含未评分档位）、每日推荐完成态/冻结与隐藏逻辑、池增长时未完成快照自动刷新与无信号期刊比例公平选取（含 bioRxiv）、偏好统计/档案/AI 配置，以及每日 ensure/rebuild 校验。
  - `dailypaper-collector`：配置/状态/期刊/arXiv 与 bioRxiv 分区持久化及 version 迁移（v1→v7，含 11 本 ISSN 修复、OpenAlex 补充期刊清单与 Frontiers/MDPI 来源）、规范化/去重、文本转义/实体/HTML 双层清洗与各来源候选回归、reqwest 重试/HTTP mock、七来源 provider（Europe PMC/PubMed/bioRxiv/arXiv/OpenAlex/Frontiers/MDPI 的页/批次/期刊进度、16 并发 worker 下长查询多批/多页 max-in-flight 断言、PubMed 真实 DOCTYPE DTD 解析与非 ASCII 月份、bioRxiv 分区逐区查询/全量请求/本地规范化过滤/关键词/版本、arXiv 分区查询/分页/Atom 元数据/错误响应与 1–20 分区边界、OpenAlex ISSN/日期/关键词过滤/摘要还原/缺失与短摘要/截断后按缺失期刊补查/期刊轮询取样、Frontiers/MDPI 的 `journalUrls`/相对 URL/发布商校验/字段映射/翻页与部分失败保留/缺失运行时）、并发编排/事务入库/dry-run、进度 listener 通知/并发单调更新、调度与 CollectorManager 实时事件转发；DP-033 新增显式范围解析/非法输入校验、`trigger_with_range` 透传、重叠范围去重以及各来源跳过已知论文测试；DP-068 新增 OpenAlex 来源的服务级落库与论文池保留测试。
  - `dailypaper-browser`：五家发布商策略与 URL 校验、ScienceDirect 默认策略拒绝、robots 模式解析与精确授权白名单/非法配置 fail closed、覆盖边界、域名串行限速/抖动/指数退避/冷却、缓存 TTL/容量淘汰/私有权限/原子写入/损坏与符号链接回退、挑战检测误判保护，以及 Frontiers 深层 `articles`/`homeComponents.items` Nuxt 解析与非文章过滤、MDPI Nuxt、通用 meta/JSON-LD、Springer/Wiley 链接/DOI 与授权覆盖下的提取/链接过滤（`tests/publishers.rs`、`rate_limit.rs`、`cache.rs`、`challenge.rs`、`extract.rs`）。
  - `dailypaper-net`：代理环境变量解析与 `ALL_PROXY` 回退、代理 URL scheme 校验/归一化、Windows 注册表（非零 DWORD、`REG_EXPAND_SZ`、单地址/分协议独立、SOCKS、通配 override 转 CIDR）/macOS `scutil`（独立 HTTP/HTTPS/SOCKS 开关、IPv6、缺失 HTTPS 字段兼容、`ExceptionsList`）解析、`NO_PROXY` 分隔符/端口/通配/loopback 合并、凭据脱敏、`SharedClient` 代理切换重建，以及伪代理验证 loopback 与通配 `NO_PROXY` 绕过、HTTP/HTTPS 分协议代理路由的集成测试。
  - `dailypaper-ai`：provider 校验/脱敏/错误分类、共享 `completion_model` 动态模型构建、mock HTTP 的 rig 翻译/解读/偏好扩展、OpenCode 域名 `x-opencode-session: dailypaper` 请求头与 `/responses` 路径断言、动态代理传输（`tests/{client,provider,errors,tasks,recommendation}.rs`）；不承载 Agent 工具循环或重复事件。
  - `dailypaper-pdf`：URL/路径/PDF 头校验、流式下载与重定向、开放获取查找、bioRxiv/Nature 固定来源 URL 候选链、PdfService 幂等下载/本地状态/自动下载、收藏 PDF 自动 3 次重试/状态持久化/手动逐次重试/旧缓存强刷新、FullTextService 缓存/JATS 回退/pdf_oxide 解析、XMP/自定义 DOI 元信息解析、Crossref DOI/检索词元信息与 DOI 提取（`tests/paper_metadata.rs` mock HTTP）、按 PDF SHA-1 隔离的逐页预解析索引与 `page-v1` 几何（`tests/pdf_index.rs`）。
  - `dailypaper-agent`：Rig 多轮工具循环与 `AgentStreamChunk` reducer、思考强度映射、图片消息构建、取消与配置校验、JSONL 回放/去重/compact、artifacts 内容寻址、快照 hub 与超时、工具参数校验、多附件选择、按 `paperId` 过滤历史与搜索、同一论文多 PDF 共享会话可续问、跨论文续问拒绝、pending 标注确认状态回写 JSONL、未配置 provider/无 PDF 不残留空会话（`tests/conversation.rs`、`tests/pdf_context.rs`、`tests/service.rs` 与 `src/{prompt,runner}.rs` 单元测试）。
  - `dailypaper-api`：独立 PDF 窗口路由（标题/页码/缩放/适合宽度/备注面板/标注/锚点分数/附件 `pdfAttachment` 编码与非法值忽略）、窗口标题清洗截断与唯一 `pdf-*` label、11 个 Agent 命令/延伸问题 ID 校验/按论文过滤的会话读取与搜索/目录消息读取/pending 标注保留丢弃与旧附件标注兼容（`tests/agent.rs`，须 `--test-threads=1`）；浏览器适配单元测试覆盖发布商/模式/URL 校验、默认强制、授权覆盖边界、导航作用域、缓存复验、回调 JSON 兼容解析、发布商列表与错误分类。
  - `dailypaper-paths` / `dailypaper-runtime`：路径优先级/位置指针/权限；RuntimeService 与 ExternalUrl 外链安全校验。
- Rust 代码合并前须保持 `cargo clippy --workspace --all-targets -- -D warnings` 零警告；后端清理/重构不得改变既有行为，相关 crate 已有测试必须全部通过。
- 前端 Vitest 测试使用 `vitest.config.ts`（happy-dom、`tests/setup.ts`、Vue 插件、Vite CSS 管线），`npm test` 运行全部 suite：
  - `tests/css/**`：PostCSS 解析、`var(--*)` 定义检查、selector specificity/级联 winner 断言、全局主题/标题栏侧栏/引导窗口/共享 UI/设置推荐/论文卡片/Library/PDF 布局与状态契约，并经 Vite `transformRequest("/src/styles.css")` 实际编译全部分片；`npm run test:css` 可单独运行。
  - `tests/components/**`：Vue Test Utils 覆盖 `components/ui/*` 与共享/功能组件（Modal、Confirm、Switch/ToggleRow、Select、ContextMenu、PagerBar、CollectionProgress、ProviderForm、JournalPicker、CollectRangePicker、RecommendationSettings、PDF 工具栏/页码/元信息、PaperCard、FavoriteTools、LibraryDuplicateDialog）的 DOM、emit、ARIA、焦点与状态。
  - `tests/pages/**`：真实 router/Pinia/i18n + 内存 mock Tauri IPC 覆盖 App 壳层、AppTabs/DesktopTitleBar、Recommend/Favorites/Library/Settings/Onboarding/PdfWindow 页面主流程、URL 同步与布局结构。
  - `tests/unit/**`：domain、composables、stores 的纯逻辑/异步状态/防抖/竞态/失败回滚测试（mock services/IPC）。
  - `tests/agent-ui/**`：Agent UI Kit 四包的 `UIMessage` 规范化/chunk reducer、Vue 组件与 labels、延伸问题渲染/去重/点击事件与 reduced-motion、工具描述/摘要与 Tauri transport/Channel。
  - `tests/agent/**`：`AgentPanel` 交互/回复后延伸问题生成与设置门控/点击填入不发送、仅显示当前论文历史/同论文多 PDF 续问/跨论文只读与 pending 标注、Agent typed IPC 与按论文缓存 store、PDF 工具栏/侧栏/快照与 `pdf.css` 契约、PDF 标注服务/store 兼容。
- 仅文档改动至少运行 `git diff --check`，并核对相对链接、命令和路径真实存在。

## 发布 CI 与自动更新验证

发布 workflow 位于 `.github/workflows/release.yml`，基于官方 `tauri-apps/tauri-action@v1`：

- 触发方式：推送与 `src-tauri/tauri.conf.json` 版本一致的 `v*` 标签（如 `v0.5.5`），或在 GitHub Actions 手动运行 Release 并输入相同标签。
- 必需 Secrets：`TAURI_SIGNING_PRIVATE_KEY`（Tauri updater 签名私钥内容或路径）；如私钥设置了密码，同时配置 `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`。更新公钥写入 `src-tauri/tauri.conf.json` 的 `plugins.updater.pubkey`，二者必须配对。
- 工作流行为：`prepare` 校验标签与配置版本一致且签名密钥存在；`build` 在 Linux x86_64（`.deb`/`.AppImage`）、Windows x64（NSIS `.exe`）、macOS Apple Silicon/Intel（`.dmg` + `.app.tar.gz`）并行构建，由 `tauri-action` 上传安装包、更新签名与 `latest.json` 到草稿 Release；`publish` 校验 `.deb`/`.AppImage`/`.exe`/`.dmg` 与 `latest.json` 均存在后才将 Release 设为非草稿，任一平台失败时 Release 保持 Draft。
- 更新端点为 `https://github.com/DailyPaperDev/DailyPaper/releases/latest/download/latest.json`；Linux 自动更新针对 AppImage（`.deb` 需手动下载新版）；仓库为私有仓库时匿名访问会失败，自动更新要求仓库公开或提供可匿名访问的镜像/代理更新源。
- 提交前至少运行：`npm run typecheck`、`npm run build`、`cargo fmt --all -- --check`、`cargo check --workspace --all-targets`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`git diff --check`。
- 可用本地 updater 服务（`latest.json` + 使用 `TAURI_SIGNING_PRIVATE_KEY` 签名的测试包）在 `tauri dev --config` 覆盖端点，验证真实桌面：发现新版本后后台下载并显示进度；侧栏底部展开态显示版本/状态/进度与“重启更新”/“重试”文字操作，折叠态显示更新图标、细进度条或提示点与完整 tooltip；设置页“检查更新”触发手动检查（标题栏不提供该按钮），下载完成后同一按钮变为主按钮“重启更新”，点击安装并重启，失败时变为“重试”；下载完成显示 toast；错误签名/下载失败被拒绝并提示。release 构建还需验证全窗口右键无菜单、F12、Ctrl/⌘+Shift+I/J、Ctrl/⌘+U 等快捷键无法打开检查器；Ctrl+Shift+C 与输入控件内组合键不拦截，外部翻译/复制可正常使用；`tauri dev` 调试能力保留。实际升级需在旧版本发布构建上确认下载、安装与重启后版本更新。

## 真实桌面验证

涉及 UI、路由、Pinia 状态、IPC、评分/收藏/推荐/采集或 PDF 改动的任务，需运行 `npm run tauri:dev` 并用真实桌面窗口核对（Linux 需可用的 GTK/WebKitGTK 环境；无法运行时记录阻塞，不擅自安装主机依赖）：

- 启动后无原生边框主窗口显示，左侧可折叠侧栏与自绘标题栏可用；页面竖向滚动条从标题栏下方开始，不覆盖或包含标题栏；回到顶部、锚点恢复与 PDF 背景滚动锁正常；后端初始化/采集/分页等不阻塞 UI 线程。
- 标题栏平台样式正确：Windows/Linux 在右侧显示最小化/最大化/关闭，macOS 在左侧显示红/黄/绿交通灯且右侧不出现窗口控制；两平台都可拖动、双击最大化/还原，交通灯 hover/键盘聚焦时显示符号，最小化/最大化/关闭复用托盘与采集确认逻辑；light/dark 切换生效并持久化；不显示检查更新按钮；采集进度胶囊可用。
- 实时采集进度：在设置页/推荐页/引导触发采集后，无需等待 800ms 轮询即可看到来源级消息从检索、命中/分批/分页到摘要获取、去重、入库连续更新；Europe PMC/PubMed/bioRxiv/arXiv/OpenAlex 等多来源可并发推进，Frontiers/MDPI 显示目标期刊列表与筛选进度且浏览器页面加载由运行时串行（bioRxiv 显示分区检索、分页获取与筛选进度，arXiv 显示分区检索与页进度，OpenAlex 显示补充期刊批次与筛选进度）；结束事件到达后状态自动切换为完成/失败并刷新最近报告与检查更新。
- PDF 多标签：多个 PDF 自动缩短宽度、选中仅文字高亮、无背景色块，hover 有背景反馈；点击切换，X 关闭当前切换到相邻，最后关闭卸载覆盖层；切换页面隐藏覆盖层但保留标签与阅读状态，重新点击同一 PDF 恢复页码/缩放/标注状态且不重新加载；隐藏 PDF 不覆盖其他页面或拦截点击。
- 外链：点击卡片 DOI/资源/补充材料/开放获取链接由系统浏览器打开，WebView 不跳转；非法链接不打开并有错误提示。
- 每日推荐/论文池/收藏夹/偏好/设置页面：
  - 分页、每页篇数、筛选/搜索/排序/日期切换正确；搜索输入防抖期间旧请求返回不覆盖新输入；无效/越界 query 与非法路径日期被忽略或规范化；刷新/深链/前进后退恢复状态与数据。
  - KeepAlive 页面切换不重新拉取/不抖动，保留输入草稿、展开、筛选与分页；后台缓存页面不发起请求或改写 URL。
  - 评分后当前卡片原地更新、不重排；完成态分组与冻结正确；1 档隐藏/显示与跨页保留正确；先打开推荐页生成快照后再采集新增论文（含 bioRxiv），返回推荐页未完成快照自动刷新并包含新论文。
  - 收藏点击后在收藏页可见且取消后移除；切换分页/页面后星标一致；收藏论文自动尝试获取 PDF（bioRxiv/Nature 固定 URL 优先），最多自动 3 次，失败后显示可反复点击的重试按钮且手动重试成功可恢复；收藏页下载 PDF 成功后切换页面再返回按钮仍隐藏；bioRxiv 论文以 `bioRxiv` 作为期刊展示并可与其他论文一致参与筛选/评分/推荐；无评分无偏好时每日推荐不会因入库顺序漏掉 bioRxiv。
  - 代理开关/切换后无需重启应用，采集、PDF 获取与 AI 请求自动跟随最新代理恢复；OpenCode Go provider 连接测试与翻译/AI 解读可用。
  - 关键词聚合点击跳转论文池并正确过滤，清除后恢复；回到顶部按钮仅在接近底部显示且 PDF 打开时不显示。
  - 偏好保存刷新未完成推荐、完成态冻结提示正确；AI provider 新增/编辑/默认切换/测试/删除、AI 功能开关隐藏对应界面并持久化；无 Key 时翻译/解读引导设置。
  - 仅空库可切换数据目录；已有数据走设置页迁移并显示进度，迁移中采集被拒绝；迁移失败保留原数据。
  - 首次引导步骤与 URL 同步，完成/跳过/重放正常。
  - Windows 上用独立测试数据选择新文件夹，确认引导主路径即时更新，取消选择器后预览保留。分别验证「继续」和「保存并跳过」，重启后设置页应显示相同的盘符或 UNC 共享路径。迁移目标为当前目录的未创建子目录时应拒绝，且不创建目录。
- PDF 阅读器：PDFium WASM 瓦片渲染、缩放/滚动条拖动、跨页选区与四色预览、高亮/下划线/删除线/备注保存与恢复、输入备注后立即切换 PDF 标签不丢失未保存备注、侧栏定位、主题切换（标题栏全局按钮、纸面白底）、失败/锁定 iframe 降级、URL 视图恢复与关闭清理；窄窗口工具栏/弹层不溢出；快捷键 PageUp/← 上一页、PageDown/→ 下一页、↑/↓ 平滑滚动、+/- 缩放、0 适应宽度生效，备注输入框聚焦时不被快捷键拦截；F11 切换全屏、Escape 退出全屏；主工具栏无全屏/下载/主题重复按钮。
- PDF 独立窗口与全屏沉浸：工具栏 `#pdf-window-toggle` 分离后主窗口移除对应标签/覆盖层并打开无系统装饰的极简自绘标题栏独立窗口，标题栏不显示 PDF 标签/采集进度、无单独 PDF 页面工具栏，仅在应用图标后显示省略号截断的 PDF 文件名与页数胶囊，右侧精简 PDF 控件集群 + light/dark + 窗口控制，拖动/最小化/最大化/关闭可用；标题栏关闭会 flush 备注并只关闭独立窗口；页面快捷键翻页/缩放/滚动生效；再次点击同一切换按钮还原回主窗口后，页面、缩放/适合宽度、页面内锚点位置、备注侧栏、选中标注与主窗口原列表滚动位置均保持；F11 进入全屏后标题栏隐藏、自动收起且移到顶部/聚焦标题栏控件可唤起，Escape 先退出全屏且独立窗口普通模式下不会关闭窗口。
- 浅/深主题下各页面与覆盖层无残留白底/不可读文本，无 Console 错误，无横向溢出；键盘焦点与 tooltip 可见且不被指针遮挡。

## 数据安全与测试约束

- 离线测试使用临时数据库、合成论文与 mock HTTP，不依赖真实 `runtime/`、私有数据库、API Key 或网络。
- 测试结束清理临时目录/引擎；不要把测试数据库、PDF、日志、备份写入仓库。
- 迁移前建议停止应用；失败时保持原数据目录不变。详见 [data-management.md](../features/data-management.md) 与 [data.md](../architecture/data.md)。


## DP-031 验证补充

- 设置页：左侧六个分区点击切换右侧内容并同步 `?section=`，页面宽度与论文页面一致；应用分区可检查更新、切换开机自启、关闭时最小化到托盘、打开 GitHub、展开更新日志；外观分区主题/语言/字体/字号/默认侧栏折叠即时应用；论文采集分区可保存并发数/来源开关并配置时间与期刊；AI 分区保留 provider 管理与功能开关；数据分区路径为只读并用文件夹选择器选择新目录后迁移；推荐分区显示评分与偏好表单/档案。
- PDF：工具栏无适应宽度按钮；左侧缩略图生成后可点击跳页并高亮当前页；右边缘拖拽调宽、缩到约 96px 以下自动隐藏、最左细条向右拖出；主覆盖层与独立窗口页码输入 Enter/失焦跳转、非法/越界输入恢复或夹取、Escape 不关闭阅读器；切换论文/重试/卸载后旧缩略图 URL 被释放。
- 路径选择：引导页与设置页不再允许手动编辑路径，点击“选择文件夹”打开系统目录选择对话框。开机自启与关闭时最小化到托盘切换后重启应用验证持久化（Linux 托盘左键事件受平台限制，右键菜单可显示主窗口/退出）。


## DP-032 验证补充

- PDF 去重与版本合并：`cargo test -p dailypaper-storage --test library --test collection` 覆盖 DOI/标题规范化、Library 成员重复候选（标题相似度与附件/分组返回）、预印本与期刊自动合并（期刊优先、旧 DOI/标题别名、预印本不降级期刊）、替换元信息更新与别名、采集批次期刊升级；`cargo test -p dailypaper-collector --test service upgrades_existing_preprint` 覆盖采集服务放行期刊版本并合并；`cargo test -p dailypaper-api --test library` 覆盖 `import_library_pdf_with_service` 的重复确认/替换（删除旧附件与文件、更新元信息、保留旧别名/分组）、追加附件、强制新增与重复 DOI 拒绝；前端 `npm run typecheck`、`npm run build` 通过。
- `npm run typecheck`、`npm run build`、`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 与清除 `ALL_PROXY` 后的 `cargo test --workspace --offline` 全部通过（含 `dailypaper-pdf --test metadata` 的 PDF 元信息提取与无效 PDF 拒绝测试）；`git diff --check` 通过。
- 启动：冷启动先显示主题化内联 splash，随后并行预加载配置/bootstrap/初始路由并平滑切换主界面，无长时间白屏。
- 中英文与 tooltip：设置页/引导切换中文/English 全站即时生效并持久化；英文论文卡片显示 `Abs.` / `Meth.` / `Contrib.` 且不遮挡正文；hover 不足 1 秒不显示 tooltip，超过 1 秒显示完整英文（如 `Abstract`），移出/按下/滚动/Escape 取消待显示；中文卡片保持两字标签。
- PDF：工具栏仅保留标注备注、分离/还原与最右 info 按钮，无上一页/下一页/缩放组；点击 info 经后端 `get_pdf_metadata` 显示元信息弹窗（标题/作者/页数/大小等），Escape/点击背景关闭；左下角缩放胶囊默认半透明、hover/focus 不透明，缩放后点击中间百分比恢复 100% 并同步视图；多 PDF 标签切换不重新加载、保留页码/缩放/滚动/缩略图/标注与备注状态。

## DP-033 验证补充

- 后端：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过；清除 `ALL_PROXY` 后 `cargo test --workspace --offline` 全部通过（含 `dailypaper-collector` 新增范围解析、重叠范围跳过已入库论文、`trigger_with_range` 透传窗口及三来源已知论文跳过测试）。
- 前端：`npm run typecheck`、`npm run build`、`git diff --check` 通过。
- 真实桌面验证（设置页/引导）：设置页“论文采集 → 采集范围”显示最近天数/指定日期模式、7/30/90/180 天快捷 chip 与可编辑天数输入，范围摘要正确显示起止日期与总天数；切换指定日期显示两个日期输入与语法校验；点击“立即采集”将范围传入后端并在非法输入时提示；首次引导确认采集范围步骤（当前第 5 步）显示同一范围选择器（默认最近 30 天）；中英文与 light/dark、深色主题及窄窗口布局正常。

## DP-034 验证补充

- 版本号核对：`package.json`、`package-lock.json`（仅根包）、`src-tauri/tauri.conf.json`、workspace 与 10 个 crate `Cargo.toml` 及 `Cargo.lock` 中 11 个 `dailypaper-*` 包均为 `0.4.1`；第三方 `0.4.0` 未改动。
- 前端：`npm run typecheck`、`npm run build`、`git diff --check` 通过；`changelog.json` 具名导入默认采集时间配置后构建产物未包含无关配置字段。
- Rust：`cargo fmt --all -- --check`、`cargo metadata --offline --no-deps` 通过（本任务仅改版本号与前端/文档，无 Rust 逻辑变更）。

## DP-035 验证补充

- 论文卡片评分：顶部最左侧默认折叠小红花，未评分仅红色描边无填充；点击展开 5 朵可选择，悬停/聚焦预览对应数量高亮，选定后折叠显示对应数量红色填充花朵；点击当前评分取消，外部点击/Escape 收起；中英文 tooltip 与 light/dark 正常。
- 设置页 AI provider：编辑已有 provider 时 API Key 输入框空值不启用“保存 API Key”，输入新 Key 后按钮启用，点击/回车仅提交一次并清空输入；失焦不保存 Key，修改名称/模型/Base URL 的自动保存不会提交 Key；新建 provider 点击保存 Key 后创建；成功显示“API Key 已保存”。
- 应用更新按钮：设置页更新卡片仅一个 `#refresh-button`，下载完成后变为“重启更新”主按钮并触发安装重启；下载失败变“重试”。
- release 保护：`npm run build`/release 构建下右键无菜单、F12 与常见检查器快捷键无效；Tauri 主窗口、引导窗口与 PDF 独立窗口均 `.devtools(false)`；开发模式仍可右键与调试。

## DP-036 验证补充

- 前端：`npm run typecheck`、`npm run build`、`git diff --check` 通过。
- Rust：`cargo fmt --all -- --check`、`cargo check --workspace --all-targets --offline`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过；清除代理环境变量后 `cargo test --workspace --offline` 全部通过（新增 `dailypaper-storage --test library` 7 项、`dailypaper-pdf --test paper_metadata` 4 项，`dailypaper-api --test pdf_window` 6 项含 `pdfAttachment` 路由）。
- 真实桌面验证（Git 分支 `task/DP-036-library`，Tauri dev，1360×900 与 1024×768 窗口、中英文基础界面与 light/dark）：
  - 导航显示推荐/收藏/Library，独立论文池页签已移除；推荐页顶部“推荐 / 论文池”横向分段开关可切换，论文池视图标题/副标题/筛选/日期/期刊/排序/分页正常（旧 `/daily`、`/pool` 与日期深链重定向由 router 配置实现并随构建验证）。
  - Library 页面宽屏双列 + 左侧分组/标签侧栏，1024×768 窄窗口自动单列且无横向溢出；新建分组、加入/移出分组（计数刷新）、添加/移除标签、标签筛选、全文搜索、摘要展开、排序与分页状态同步正常。
  - 卡片“添加 PDF”与顶部“添加 PDF”经系统文件选择器导入本地 PDF：后端校验 `%PDF-` 头并写入 `pdfs/library/`，同一论文可添加多个附件并显示页数/大小/来源；点击不同附件分别打开对应 PDF（页数 34 / 18 切换）、元信息弹窗读取 Library 附件元信息；附件分离到独立窗口、还原回主窗口后仍保持对应附件与备注面板状态；删除附件经应用内 `ConfirmDialog` 取消/确认后移除记录与文件。
  - 顶部添加 PDF 在离线环境返回“已添加（未匹配在线元信息，已使用文件内嵌信息）”并创建论文/附件；DOI 添加在当前离线环境返回安全错误提示且保留输入、不写入半成品；Crossref 成功解析/未找到/检索词查询与 DOI 提取由 mock HTTP 单元测试覆盖，联网 DOI 自动下载未在当前离线环境实测。
  - 重启应用后分组/标签/附件数据持久化；测试写入的本地 runtime 记录与附件文件已在验证后清理，未提交任何私有数据。

## DP-037 验证补充

- 前端：`npm run typecheck`、`npm run build` 通过；`npx vue-tsc --noEmit --noUnusedLocals --noUnusedParameters` 仅剩 `PdfViewer.vue`/`LibraryPage.vue` 的模板字符串 ref 已知 TS6133 误报；`git diff --check` 通过。
- 后端：清除代理后 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings`、`cargo test --workspace --offline`、`cargo check --workspace --all-targets --offline --locked` 全部通过（未删除有效测试，仅随合并类型同步 2 处 `tests/collection.rs` 类型名）。
- 统计：`src/**` 31,810 → 27,917 行（-12.24%，其中 CSS -26.99%）；Rust 源码 27,316 → 24,968（-8.60%）、测试 13,550 → 12,778（-5.70%）；合计 72,676 → 65,663（-9.65%）。
- 说明：本轮完成组件库化与可安全删除的死代码/重复实现清理，未做纯格式压缩；随后修复侧栏折叠宽度、引导窗口根尺寸与更新胶囊定位，并恢复误删的推荐错误/删除确认、Library 详情操作按钮、PDF 错误/删除提示、偏好输入宽度等 CSS 规则。
- 前端测试：`npm test` 通过（60 个文件 / 815 项：CSS 128、组件 151、页面 75、逻辑/stores 461），`npm run test:css` 通过；`npm run typecheck`（含 tests）与 `npm run build` 通过。测试驱动修复：`PdfPageInput` Enter 后 blur 重复提交、`insights` bullet 正则误吞 `**`、`config` 初始化回滚基准、Library 附件悬停/详情激活/分页/空态级联覆盖与 archive first-child 边线。

## DP-038 验证补充

- 前端：`npm run typecheck`、`npm test`（61 个文件 / 837 项）、`npm run build`、`git diff --check` 通过。新增/更新测试覆盖：侧栏折叠按钮透明背景与折叠态图标选中/悬停无圆形背景、AI 开关乐观更新/失败回滚与 checkbox hover 无块级白条、PaperCard 纯图标发送按钮/原小红花评分、收藏页无笔记与 AI 提示词、Library 左键详情/空白收起/右键删除与 CrossRef 更新/标签三点菜单与重命名/回收站删除恢复与彻底删除及 CSS 契约。
- 后端：清除代理后 `cargo fmt --all -- --check`、`cargo test --offline -p dailypaper-storage -p dailypaper-api -p dailypaper-pdf` 全部通过（storage `library` 17 项、api `library` 7 项）。
- 真实桌面：已启动开发应用由用户人工检查 Library 左键/右键/空白点击、标签悬停三点菜单、右键 CrossRef 更新、删除入回收站、恢复与彻底删除、侧栏折叠图标高亮、设置页 AI 复选框 hover 与开关乐观更新；小红花维持原整朵计数显示。

## DP-039 验证补充

- 前端：`npm run typecheck`、`npx vitest run`（61 个文件 / 839 项）、`npm run build`、`git diff --check` 通过；新增/更新测试覆盖 config store 托盘不可用标记/初始化规范化/启用失败回滚，以及标题栏无托盘时最小化/关闭降级。
- 后端：清除代理后 `cargo fmt --all -- --check`、`cargo check --offline`、`cargo test --offline -p dailypaper-pdf -p dailypaper-api` 通过（`paper_metadata` 8 项含 OpenAlex DOI/检索回退、双失败与默认端点无占位 mailto）。
- 网络检查：原先应用请求因 `mailto=research@example.org`（保留示例域名）被 CrossRef 返回 429；移除占位 mailto 后 `https://api.crossref.org/works/<doi>` 与 `works?query.bibliographic=...` 返回 200，OpenAlex 回退接口可用。当前 WSLg 环境无 DBus 会话总线/StatusNotifierWatcher，托盘宿主检测返回不可用，应用启动不创建不可见托盘、不会将窗口隐藏到无法恢复。
- 真实桌面（Linux 托盘）：需在有 StatusNotifierWatcher（如 KDE 或 GNOME AppIndicator 扩展）的桌面会话验证托盘图标显示、左键/菜单“显示主窗口”恢复与持久化；无托盘宿主时设置页开启开关应失败提示并保持关闭，关闭窗口降级最小化并提示托盘不可用。

## DP-040 验证补充

- 前端：`npm run typecheck`、`npx vitest run`（62 个文件 / 841 项）、`npm run build`、`git diff --check` 通过；新增 `tests/components/library-details-panel.test.ts` 覆盖标题/作者/摘要/链接展开→折叠闭环与收起后短内容隐藏按钮。
- 真实桌面：重启开发应用后可在 Library 详情面板点击任一展开按钮验证箭头旋转、按钮保持可见，再次点击可折叠回截断状态。

## DP-041 验证补充

- 前端：`npm run typecheck`、`npx vitest run`（合并后 62 个文件 / 837 项）、`npm run build`、`git diff --check` 通过；新增/更新测试覆盖 `+` 菜单展开、添加 PDF 入口、DOI 菜单项与加载动画/完成后关闭、表头右键列菜单连续切换/重置/Escape 关闭，以及移除刷新/列按钮后的 CSS 契约。
- 真实桌面：重启开发应用后可验证 Library 顶部单行布局、`+` 菜单两项操作、DOI 提交加载态、表头右键选择显示列与恢复默认，以及列表相邻行交替浅色背景。

## DP-042 验证补充

- 版本号核对：`package.json`、`package-lock.json`（仅根包）、`src-tauri/tauri.conf.json`、workspace 与 10 个 crate `Cargo.toml` 及 `Cargo.lock` 中 11 个 `dailypaper-*` 包均为 `0.5.0`；第三方依赖未改动。
- 前端：`npm run typecheck`、`npx vitest run`（62 个文件 / 837 项）、`npm run build`、`git diff --check` 通过；`changelog.json` v0.5.0 中英文条目可由设置页更新日志读取。
- Rust：清除代理后 `cargo fmt --all -- --check`、`cargo metadata --offline --no-deps`、`cargo check --offline` 通过（仅版本号变更，无 Rust 逻辑改动）。

## DP-043 验证补充

- 前端：`npm run typecheck`、`npx vitest run`（62 个文件 / 837 项）、`npm run build`、`git diff --check` 通过；标题栏测试覆盖开启托盘设置时最小化调用 `minimize()`（不调用 `hide()`）、关闭调用 `hide()`，关闭设置后关闭调用 `close()`，以及托盘不可用时关闭降级最小化并提示。
- 真实桌面：点击最小化应进入任务栏；开启“关闭时最小化到托盘”后点击关闭应隐藏窗口并可在系统托盘恢复；关闭该设置后点击关闭应正常退出。

## DP-044 验证补充

- 前端：`npm run typecheck`、`npx vitest run --testTimeout=15000`（62 文件 / 839 项）、`npm run build`、`git diff --check` 通过；页面测试覆盖选择分组/标签后标题切换且不显示清除 chip、搜索词仍显示可清除 chip，以及侧栏拖拽调宽/持久化/折叠/reveal 展开/双击重置；CSS 测试覆盖变量网格、隐藏态网格、resizer/reveal 样式与响应式宽度变量。
- 真实桌面：重启应用后确认侧栏顶部 `Library` 右侧与右侧标题区均不显示任何篇数/统计文字；默认标题显示“全部文献”，选择分组显示分组名，再选择标签时在分组文字后追加 `#标签名`（如 `Group Name #Tag`，标签名与分组名有间距且使用蓝色区别于分组名），无清除 chip；拖拽侧栏右边缘调宽、拖到最小宽度以下折叠、向右拖拽或双击把手展开、双击边界恢复默认宽度，刷新后自定义宽度保持。

## DP-045 验证补充

- 后端：`cargo fmt --all -- --check`、清除代理后的 `cargo clippy --workspace --all-targets --offline -- -D warnings`、`cargo test --workspace --offline`（含 dailypaper-pdf 元信息 XMP/Info DOI、CrossRef/OpenAlex 的 ISSN/出版商/类型/语言/作者 ORCID/参考文献题目解析、pdf_oxide Markdown 解析与全文缓存标识、dailypaper-api 的 PDF 导入/DOI 添加/发送到 Library 自动 CrossRef 刷新新字段与失败降级测试）、`git diff --check` 通过。
- 前端：`npm run typecheck`、`npx vitest run --testTimeout=15000`（62 文件 / 846 项）、`npm run build`、`git diff --check` 通过；详情面板测试覆盖作者外链、详细信息新字段、参考文献默认显示（从 1 编号、仅题目与期刊、题目外链点击、旧记录从引文解析题目、过滤裸链接）及前三篇展开/收起，页面测试覆盖右键菜单“更新元信息”、详情面板左边界拖拽调宽/持久化/夹取/双击重置、分组/标签右键菜单、分组图标选择弹窗（20 项彩色图标网格/点击更新）、`≤50` 隐藏分页/`>50` 显示分页；CSS 测试覆盖详情 resizer、右键菜单项与图标选择弹窗样式。
- 真实桌面：Library 打开详情面板后应可看到参考文献默认显示且样式为“1. 题目（可点击）+ 期刊”，不显示额外 DOI 链接文本；拖动详情面板左边界可调整宽窄并持久化，双击边界恢复默认宽度；分组/标签行无悬停三点按钮，右键弹出菜单（分组仅重命名/删除，不支持嵌套或拖拽分组）；分组项左侧显示彩色图标，右键分组选择“更换图标”可在 20 种含原子/DNA/望远镜/试管的科研图标网格中点击更换并持久保存；分组标题行 `+` 默认隐藏，鼠标移入整个分组区块或键盘聚焦时显示并与分组数字右对齐；回收站上方无横线且上下留白一致；Library 列表不超过 50 篇时不显示分页栏，超过 50 篇时显示固定 50 篇分页；折叠 Library 左侧栏后主列表保持正常横向铺满、文字不竖排；折叠后仅见与应用侧栏右边框重合的细线，悬停时该线高亮，向右拖拽时侧栏随指针连续展开，向左拖拽时持续缩窄直到 ≤32px 才完全折叠，双击可恢复默认/已保存宽度。
- 目标 PDF 实测：使用 `pdf_oxide` 读取 `runtime/pdfs/s41586-026-11434-2.pdf` 得到标题、15 位作者、主题 DOI 与 `doi=10.1038/s41586-026-11434-2`、43 页、33,766,146 字节；全文 Markdown 约 206,057 字符并生成 43 页图片资产。

## DP-046 验证补充

- 版本号核对：`package.json`、`package-lock.json`（仅根包）、`src-tauri/tauri.conf.json`、workspace 与 10 个 crate `Cargo.toml` 及 `Cargo.lock` 中 11 个 `dailypaper-*` 包均为 `0.5.1`；第三方依赖未改动。
- 前端：`npm run typecheck`、`npx vitest run --testTimeout=15000`（62 文件 / 846 项）、`npm run build`、`git diff --check` 通过；`changelog.json` v0.5.1 中英文条目可由设置页更新日志读取。
- Rust：清除代理后 `cargo fmt --all -- --check`、`cargo metadata --offline --no-deps`、`cargo check --workspace --all-targets --offline` 通过（仅版本号变更，无 Rust 逻辑改动）。

## DP-047 验证补充

- 前端：`npm run typecheck`、`npx vitest run --testTimeout=15000`（62 文件 / 881 项）、`npm run test:css`（8 文件 / 135 项）、`npm run build`、`git diff --check` 通过。新增/更新测试覆盖全局滚动条与 PDF 缩略图/EmbedPDF 轴滚动条 CSS、PaperCard 已加入 Library/多分组/无分组发送、content store `libraryMember` 保留与标记、Library 已有标签建议 domain/页面与详情页分组/标签 `+` 按需就地编辑组件/CSS、Library 无附件右键下载/有附件隐藏/store 防重入与失败提示、PDF 选区标记几何与 Library 附件标注接口、PDF 来源去重键（协议/`www.`/fragment/追踪参数/版本/PMC/PMID/出版商 PDF 与文章页/DOI 落地页）、详情面板来源区默认隐藏/详情开关展开收起、等价来源折叠、默认选中与候选 URL 复制（不改变选中项、toast 提示与 Clipboard API/`execCommand` 兜底）。
- Rust：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过；`cargo test --workspace --offline --exclude dailypaper-api` 全部通过；`cargo test -p dailypaper-api --offline -- --test-threads=1`（`library` 21 项 + `pdf_window` 6 项）通过。注意 `dailypaper-api` 的 Library 测试并发运行时会出现 SQLite 连接池 `PoolTimedOut`，应按本文件约定单线程执行。后端测试覆盖 PDF 来源发现/排序/去重（bioRxiv 版本、arXiv、PMC/PubMed、Springer/Wiley/T&F/SAGE/ScienceDirect/MDPI/IEEE 的 PDF 与落地页、DOI 落地页）、OpenAlex/Unpaywall 合并去重、期刊优先于预印本、落地页解析与 `Referer`、`library_pdf_sources` 等价 URL 变体去重、指定来源追加附件、自动下载 3 轮重试、发送论文自动刷新/下载、手动下载重试/已有附件拒绝/`local:` 缓存 PDF 跳过 OA 查询、附件 PDF 标注校验。
- 真实桌面：建议手动确认缩略图滚动条仅在 hover/focus 时显示、页签/表格/设置页滚动条样式统一；Library 添加 PDF/DOI 后无 PDF 时可重试下载，并可在无附件论文行右键点击“下载 PDF”手动启动并使用 3 轮重试，成功刷新附件、失败提示原因；详情面板进入时“PDF 来源”区域默认隐藏，点击右上角“详细信息”后才显示、再次点击收起；展开后列表仅显示去重后的来源且期刊版本排在预印本之前，点击每条候选右侧复制按钮可复制完整 URL 并提示成功且不改变选中来源，可切换来源下载为新增附件、已有附件不被覆盖；详情面板分组/标签区默认只显示 chips 与末尾 `+`，点击 `+` 后在对应区域就地出现输入框与已有项下拉（无候选时不显示下拉），添加或取消后收起，不出现长下拉列表与旧空态文案；发送到 Library 后 PaperCard 变为已加入且无重复发送；多分组时弹出分组选择、单/无分组直达；行右键仍可点击已有标签建议；Library 附件 PDF 可正常划线与添加备注。

## DP-048 验证补充

- Rust 静态检查：`cargo fmt --all -- --check`、清除代理后 `cargo clippy --workspace --all-targets --offline --locked -- -D warnings` 通过。
- Rust 相关 crate 测试：清除代理后 `cargo test -p dailypaper-pdf -p dailypaper-storage -p dailypaper-ai -p dailypaper-agent --offline --locked` 全部通过（其中 `dailypaper-pdf` 的 `pdf_index` 6 项、`dailypaper-storage` 的 `agent` 5 项与 `annotations` 9 项、`dailypaper-ai` 12 项、`dailypaper-agent` 49 项均通过；新增回归覆盖图文交错阅读顺序、同论文跨附件续问隔离与 pending 标注确认状态回写 JSONL）。
- `dailypaper-api` 测试：`env -u ALL_PROXY -u HTTP_PROXY -u HTTPS_PROXY -u http_proxy -u https_proxy -u all_proxy cargo test -p dailypaper-api --offline --locked -- --test-threads=1` 通过（`tests/agent.rs` 1 项、`tests/library.rs` 21 项、`tests/pdf_window.rs` 6 项）。必须保留 `--test-threads=1`，否则并发测试共享 SQLite 连接池可能报 `PoolTimedOut`。
- 前端：`npm run typecheck`、`npm test`（74 个文件 / 1033 项）、`npm run test:css`（8 个文件 / 135 项）、`npm run build`、`git diff --check` 全部通过。新增/更新测试覆盖 `packages/agent-ui-*` 四包 reducer/组件/工具/transport（`tests/agent-ui/**`）、Markdown 稳定 frozen 快照/图片放大/SVG 图片与源码切换、`AgentPanel` 当前论文历史过滤/同论文多 PDF 续问/跨论文只读/全屏切换/流式 delta 合并/快照/pending 标注（`tests/agent/*`）、PDF 工具栏 Agent 开关与侧栏 CSS 契约、PDF 标注 `attachmentId` 过滤与旧标注兼容、`dailypaper-pdf` 预解析索引与图文交错顺序、storage Agent 会话/FTS 镜像与待确认标注迁移、`dailypaper-agent` 对话/compact/快照/工具/附件隔离服务/标注状态回写、`dailypaper-ai` Provider/共享模型构建与 `dailypaper-api` Agent 命令集成。
- 真实桌面手动验收（待完成）：本任务尚未运行 `npm run tauri:dev` 做真实窗口验收。合并前需手动确认：PDF 工具栏 Agent 按钮可展开/折叠右侧侧栏，拖拽调宽与 `dailypaper.pdfAgentWidth` 持久化、双击重置及窄屏覆盖式正常；当前页/选区 chip、`focus-pdf` 定位与 EmbedPDF 页面快照采集正常；思考强度、流式文本/reasoning/工具卡片、停止/取消与错误提示正常；历史会话列表、220ms 跨对话搜索、消息定位与续问正常，跨论文或同论文跨附件历史只读、显示对应提示并禁用 composer；pending 标注在 PDF 中以琥珀色虚线/`!` 徽标区分，可保留/丢弃且不影响用户标注，历史工具输出同步更新；Library 多附件可分别打开并隔离索引，同论文不同附件会话互不续问，升级前 `attachment_id IS NULL` 标注仍可见；主窗口与独立 PDF 窗口行为一致。

## DP-049 验证补充

- Rust 静态检查：`cargo fmt --all -- --check`、清除代理后 `cargo clippy --workspace --all-targets --offline --locked -- -D warnings` 通过。
- Rust Agent 测试：清除代理后 `cargo test -p dailypaper-agent --offline --locked` 通过（45 单元 + 5 conversation + 3 pdf_context + 13 service = 66 项），新增 `system_prompt_reflects_configured_response_language` 并扩展 HTML 沙箱/自包含文档提示断言。
- 前端静态与构建：`npm run typecheck`、`npm run build`、`git diff --check` 通过。
- 前端测试：`npx vitest run --testTimeout=15000` 通过（77 个文件 / 1069 项）；`npm run test:css` 通过（8 个文件 / 135 项）。新增 `tests/agent-ui/artifacts.test.ts`（HTML sandbox/Preview-Source/全屏/折叠/复制失败与恢复/下载/表格）、`tests/agent-ui/message-interactions.test.ts`（图片缩放快捷键与事件阻断/labels 透传/sticky 契约）、`tests/agent/fullscreen-layout.test.ts`（列宽拖拽夹取/持久化隔离/工具栏隐藏 CSS）与多粒度引用测试（`tests/agent-ui/{markdown,vue}.test.ts`、`tests/agent/{agent-panel,pdf-agent-css}.test.ts` 覆盖 `dailypaper-cite:` 解析、多目标去重、单/多目标 payload、高亮与导航 CSS），并补充 `tests/agent/agent-panel.test.ts` 中英文响应语言上下文断言。
- 真实桌面手动验收（待用户检查）：本任务未运行 `npm run tauri:dev`。需手动确认：窄 Agent 侧栏内宽表格可横向滚动且单元格不被挤成竖排；长 reasoning、工具输出、SVG/HTML 滚动时折叠头吸附顶部并可随时收起；Agent 全屏列宽可拖拽、双击重置且退出全屏后恢复 `dailypaper.pdfAgentWidth` 侧栏宽度；主窗口与独立 PDF 窗口全屏时隐藏 PDF 工具栏只保留应用标题栏与 Agent header；图片 lightbox 缩放快捷方式正常且不改变 PDF 缩放；HTML 可自包含运行、切换源码与全屏、脚本在 sandbox 内正常且无法访问宿主；SVG/HTML 复制与下载及全屏顶栏操作正常；中英文设置下 Agent 回复语言与系统提示一致；正文引用为下划线超链接，hover 可看原文/目的地，单目标点击后高亮并于 2.2 秒淡出，多目标同时高亮且顶部“当前/总数 + 下一个”可循环跳转并在关闭侧栏或切换 PDF 后清理。

## DP-050 发布准备验证

- 版本号核对：`package.json`、`package-lock.json`（仅根包）、`src-tauri/tauri.conf.json`、workspace 与 11 个 crate `Cargo.toml`、`src-tauri/Cargo.lock` 中 12 个 `dailypaper-*` 包及 PDF 解析 User-Agent 均为 `0.5.2`；`cargo metadata --offline --no-deps` 确认工作区依赖版本一致；第三方依赖未改动。
- 前端：`npm run typecheck`、`npm run build`、`npx vitest run --testTimeout=15000`（77 文件 / 1069 项）、`npm run test:css`（8 文件 / 135 项）通过；`changelog.json` v0.5.2 中英文条目经 JSON 解析校验。
- Rust：清除代理后 `cargo fmt --all -- --check`、`cargo metadata --offline --no-deps`、`cargo check --workspace --all-targets --offline --locked`、`cargo test -p dailypaper-pdf --offline --locked`（69 项）通过。
- 发布：PR #45 待合并；合并到 `main` 后推送与 `src-tauri/tauri.conf.json` 一致的 `v0.5.2` 标签触发 Release 工作流。

## DP-051 功能验证（2026-12-28）

- **数据**：`config/collector.json` v3 覆盖 97 本追踪期刊（core 12 / extended 85，含用户 `journal(1).txt` 追加的 20 本）；AILatest 与 Agents365-ai/journal-if 数据交叉核验一致，eLife 无核验的 2025 JIF 以 `null` 表示并显示 `IF N/A`。`tests/unit/journal-impact-factors.test.ts`（3 项）通过；`cargo test -p dailypaper-collector --test config_store --test config`（4 + 5 项，含 v2→v3 迁移新增刊名/ISSN）通过。
- **核心交互回归**：前端 focused 66 项通过（pool store 12、urlState 29、PaperCard 15、RecommendPage 10）；Rust `dailypaper-recommend` pool_page 7 + recommendations 6、`dailypaper-storage` ai_records 3、`dailypaper-ai` tasks 3 全部通过。覆盖标题独立缓存/切换、复制标题、日期下拉 `visibleCount` 与分页 `total` 一致、多关键词 AND + 自定义词、旧单 `keyword` 兼容。
- **前端全量**：`npm run typecheck`、`npm run build` 通过；`npx vitest run --testTimeout=15000` 执行到 1046 项全部通过，但 app-shell/layout/onboarding/pdf-window 4 个 page suites 在 import 阶段因本机 Windows Vite 的 `file:///favicon.svg` 解析错误未执行（在基线 worktree cd0f397 同样复现，不是本次回归）。`npm run test:css` 8 文件 / 135 项通过；注意 repo root 存在 `src-tauri/target`（本机约 20GB）时 Vite watcher 会拖慢 styles transform 超时，移出 target 后 1 秒级通过（基线 clean worktree + 本次 CSS 同样通过）。
- **Rust 静态检查**：GNU 1.101 工具链下 `cargo fmt --all -- --check`、`cargo check --workspace --all-targets --offline --locked`、`cargo clippy --workspace --all-targets --offline --locked -- -D warnings` 通过（对 Windows-only 的上游基线 warning 做了 3 处无害兼容修复：Linux 专属 gsettings helper 的 cfg、仅 Linux 修改的 `mut config`、旧 clippy lint 名加 unknown_lints）。
- **全量 Rust 测试环境限制**：`cargo test --workspace` 在单并发下可完成编译（先前高并发曾触发 rustc 1.101 GNU ICE）；`dailypaper-agent` 66 项通过；`dailypaper-ai --test client` 的 `completes_through_rig_responses_api_and_reports_safe_errors` 因本机对 `127.0.0.1:1` 连接错误的分类是 `Unknown` 而非 `Connection` 失败（该 client 文件本次未改）；排除 ai 重跑后 `dailypaper-api --lib` 测试 exe 以 `0xc0000139 STATUS_ENTRYPOINT_NOT_FOUND` 异常退出。两者为环境/基线问题；本次改动的所有受影响 crate 测试均通过。
- **桌面启动**：`tauri build --no-bundle -- --offline --locked` 本地 release 构建成功（optimized，34m32s）；新 exe 替换 `D:\software\DailyPaper\dailypaper-tauri.exe`（旧 exe 已备份，新 SHA-256 `E91659015B8D9D261C201DA7EF784A1087AE0107AEA7AD5D3AB01EDFCD979368`）。CUA 启动单实例成功，真实界面确认 `0013 title translation` 迁移已应用、AppData 配置 v3（97 刊/97 ISSN）、`collector-journals.json` 已选 97（含 20 本新刊）、94 篇论文保留。界面验证：复制标题/标题翻译控件存在；论文池可见“添加聚合关键词（支持自定义）”，输入自定义 `genome` → 26 篇、再加 `cancer` → 2 篇且两个 chips 并存；论文卡片显示 `IF 28.2` 等，日期下拉与分页当前均 3 篇。
- **发布状态**：首次本地验证后按用户要求保持 Draft；用户人工复查后指示合并。PR #46 已合并；DP-052 与 DP-053 后续纳入同一 v0.5.3 发布，最终发布准备见 DP-054（尚未推送标签）。

## DP-051 v0.5.3 发布准备（2026-12-28）

- 版本号统一升至 `0.5.3`：`package.json`、`package-lock.json`（根包两处）、`src-tauri/tauri.conf.json`、12 个 `Cargo.toml`、`src-tauri/Cargo.lock` 的 12 个 `dailypaper-*` 包、PDF 解析 User-Agent；`changelog.json` 顶部新增 v0.5.3 中英文条目，`.github/workflows/release.yml` 与本文档的标签示例同步。
- 发布前复验：版本一致性/JSON 解析/`git diff --check`、前端 typecheck/build 通过。此处为 PR #46 的历史准备记录；最终 v0.5.3 发布范围与验证见下节 DP-054。

## DP-054 v0.5.3 最终发布准备（2026-12-28）

- 发布范围：汇总 `v0.5.2` 之后合并的 DP-051（2026 期刊 IF、标题翻译与复制、论文池多关键词、推荐日期计数）、DP-052（数据目录显示与迁移校验）与 DP-053（Agent SVG/HTML 产物、侧栏 70% 上限与 PDF 聚焦高亮）；`changelog.json` 顶部 v0.5.3 已补齐为 8 条中英文条目。
- 版本核对：`package.json`、`package-lock.json`（根包两处）、`src-tauri/tauri.conf.json`、workspace 与 11 个 crate `Cargo.toml`、`src-tauri/Cargo.lock` 的 12 个 `dailypaper-*` 包及 PDF 解析 User-Agent 均为 `0.5.3`；`cargo metadata --offline --no-deps --locked` 与 JSON 解析校验通过。
- 前端：`npm run typecheck`、`npm run build`、`npm run test:css`（8 文件 / 135 项）、`npm test -- --testTimeout=15000`（78 文件 / 1113 项）通过。
- Rust：`cargo fmt --all -- --check`、清除代理后 `cargo check --workspace --all-targets --offline --locked` 通过。
- 发布：PR #49 待合并；合并到 `main` 后推送与 `src-tauri/tauri.conf.json` 一致的 `v0.5.3` 标签触发 Release 工作流。当前未推送标签、未触发发布。

## DP-055 代理与网络增强验证（2026-12-28）

- 实现：`dailypaper-net` 改用显式 `Proxy::all`/`Proxy::http`/`Proxy::https` + `NoProxy`，修复 custom 匹配器忽略 `no_proxy` 的问题；补充代理 URL 校验/`ALL_PROXY` 回退、Windows `REG_DWORD`/`REG_EXPAND_SZ` 与 `ProxyOverride` 通配转 CIDR、`NO_PROXY` 分隔符/端口/loopback 合并、脱敏失败回退。
- 静态检查：`cargo fmt --all -- --check`、清除代理后 `cargo check --workspace --all-targets --offline`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过。
- 测试：`cargo test -p dailypaper-net --offline`（14 单元 + 5 集成）通过，覆盖 Windows 单地址/分协议代理独立与 macOS 独立 HTTP/HTTPS/SOCKS 开关、loopback 绕过、通配 `NO_PROXY`/`NO_PROXY=*` 绕过、HTTP/HTTPS 分协议代理与动态代理切换；`cargo test -p dailypaper-collector -p dailypaper-pdf -p dailypaper-ai --offline` 通过（collector 69 + pdf 69 + ai 13，共 151 项）。
- 真实代理：WSL 中经本机代理 `http://172.25.32.1:7897` 请求 bioRxiv 与 GitHub release `latest.json` 均返回 `200 OK`。
- 代码检查：`git diff --check` 通过。

## DP-058 Agent 对话记录增强验证（2026-12-28）

- Rust 静态检查：`cargo fmt --all -- --check`、`cargo check --workspace --all-targets --offline`、清除代理后 `cargo clippy --workspace --all-targets --offline -- -D warnings` 通过。
- Rust 测试：清除代理后 `cargo test --workspace --offline -- --test-threads=1` 通过；`dailypaper-agent` 50 单元 + 6 conversation + 3 pdf_context + 13 service，`dailypaper-pdf` 覆盖多行引文几何，`dailypaper-api` 覆盖窗口与索引。
- 前端：`npm run typecheck`、`npm test`（78 文件 / 1134 项）、`npm run test:css`（8 文件 / 138 项）、`npm run build`、`git diff --check` 通过。
- 未完成项：未运行 `npm run tauri:dev` 做真实桌面人工验收；后端窗口查询当前仍完整加载解压分段后内存分页。

## DP-069 多出版社浏览器采集基础验证（2026-12-29）

- 实现：新增 `dailypaper-browser` 领域 crate 与 `dailypaper-api/src/browser.rs` 隐藏 WebView 适配层，注册 `get_browser_publishers`/`browser_extract_page`；内置 Frontiers、MDPI、Springer Nature、Elsevier/ScienceDirect、Wiley 策略，按域名串行限速/抖动/指数退避/缓存并检测挑战页；ScienceDirect 默认返回 `PolicyDenied` 并提示使用官方 API/TDM。
- 默认强制与授权边界：`DAILYPAPER_BROWSER_ROBOTS` 默认 `enforce`；仅显式 `off` 且目标精确主机在 `DAILYPAPER_BROWSER_AUTHORIZED_HOSTS` 白名单内时允许覆盖 `PolicyDenied`，并贯穿初始请求、导航重定向、最终 URL、缓存复验与链接提取；非法模式或非法主机名按 fail closed 回退强制模式。覆盖不改变限速、抖动、退避、缓存、挑战冷却、超时与窗口隔离。
- 隔离与合规：隐藏窗口未加入 `capabilities/`，无 Tauri IPC 权限；导航限制为当前有效策略允许的主机，拒绝新窗口、下载与权限请求；不伪造 User-Agent/指纹、不轮换代理、不自动求解 CAPTCHA 或绕过登录/付费墙。发布商策略为静态快照，正式定时接入前需再次复核 `robots.txt`/ToS。
- Rust 静态检查：`cargo fmt --all -- --check`、清除代理后 `cargo check --workspace --all-targets --offline --locked`、`cargo clippy --workspace --all-targets --offline --locked -- -D warnings` 通过。
- Rust 测试：`dailypaper-browser` 35 项集成测试、`dailypaper-api` 9 项单元测试 + 32 项集成测试通过；清除代理后 `cargo test --workspace --offline --locked -- --test-threads=1` 完整运行通过。
- 前端与代码检查：`npm run typecheck`、`npm run build`、`npm run test:css -- --testTimeout=15000`（8 文件 / 140 项）、`npm test -- --testTimeout=15000`（83 文件 / 1201 项）、`git diff --check` 全部通过。
- 未完成项：未在真实桌面运行 `npm run tauri:dev` 验证隐藏 WebView 的实际出版社页面加载；浏览器采集尚未接入 `dailypaper-collector` 定时 provider 与前端设置/界面。

## DP-069 Frontiers 列表提取优化验证（2026-12-30）

- 根因与修复：Frontiers 真实页面将文章放在深层 `data[0].articles` 或 `homeComponents[*].$props.items`，旧解析器仅在 `return {` 后 4 KiB 内查找 `articles:[`。现改为在 Nuxt 返回对象中定向扫描 `articles` 与文章型 `items` 数组，解析压缩参数与 `\u002F` 转义，并仅接受含合法 DOI 或 Frontiers 文章 URL 的条目，过滤 research-topic 等非文章内容。
- 离线测试：新增深层超过旧 4 KiB 扫描窗口的 `articles` 测试与 `homeComponents.items` 混合条目测试；`dailypaper-browser` 37 项集成测试通过。
- 真实页面校验：对捕获的 Frontiers 期刊首页（约 1.3 MB）与文章列表页（约 1.4 MB）执行 `extract_page`，分别提取 4 篇/4 条链接与 24 篇/24 条链接，debug 构建解析耗时约 72–85 ms。
- Rust 检查：`cargo fmt --all -- --check`、`cargo check --workspace --all-targets --offline --locked` 与 `git diff --check` 通过；`dailypaper-api` 测试通过。

## DP-069 MDPI 重构与自动翻页验证（2026-12-30）

- MDPI 解析重构：适配当前 `__NUXT_DATA__` 压缩引用数组，期刊首页从 `journal-articles-*` 的 `latest`/`highlyAccessed`/`featured` 分区提取并按 DOI/URL/标题去重，搜索页/最新文章页读取 `articles` 与 `count` 得到文章和 `totalItems`，作者兼容字符串与 `{name}` 对象，期刊信息兼容 `journal-base-*` 与 `journal-header-simple-*`，并提取标准 `<link rel="next">` 生成经授权校验的 `nextPageUrl`。
- 自动翻页：`browser_extract_page` 新增可选 `maxPages`（默认 1，允许 1–20），仅在列表模式顺序跟随 `nextPageUrl`；每页复用缓存、冷却、域名最小间隔+抖动、挑战检测与访问策略，记录已访问请求/最终 URL 防止循环，跨域或授权范围外下一页直接停止，达到上限时保留下一页链接；任意页失败更新冷却并返回错误，已抓取页仍保留在单页缓存中。
- 离线测试：新增 MDPI 首页分区合并、搜索页总数/作者结构/下一页、`journal-header-simple`、列表合并去重、下一页域名/同页过滤测试，以及 API 层 `maxPages` 边界、循环/域外/未授权下一页和缓存 `nextPageUrl` 复验测试；`dailypaper-browser` 41 项测试通过，`dailypaper-api` 11 项单元 + 32 项集成测试通过。
- 真实页面校验：对本地捕获的 MDPI Genes 期刊首页、最新文章页与搜索第 1/2 页执行 `extract_page`，期刊首页提取 14 篇/14 条链接，最新文章与搜索页各提取 50 篇及 `totalItems = 15637`，搜索第 1/2 页分别得到第 2/3 页 `nextPageUrl`。
- 静态检查：`cargo fmt --all -- --check`、清除代理后的 `cargo check --workspace --all-targets --offline --locked`、`cargo clippy --workspace --all-targets --offline --locked -- -D warnings` 与 `git diff --check` 通过。
- 未完成项：未在真实桌面运行 `npm run tauri:dev` 验证隐藏 WebView 的连续页面导航；自动翻页目前仅通过提取与调度辅助函数测试验证，正式接入采集 provider 前仍需桌面手工验收。

## DP-069 Frontiers/MDPI 自动解析与翻页补全验证（2026-12-30）

- 字段补全：Frontiers 列表提取 `articleId`、规范化日期（`publishedDate`，缺失时回退 `acceptedDate`/`recentDate`）、作者、摘要、期刊/ISSN、`articleType`、卷号、语言、PDF URL 与 `currentJournal` 期刊信息；MDPI 提取 `id`、规范化 `pubdate`、关键词（`keywords`/`taxonomyConcepts`/关键词标签）、语言、`contentType`、`pdfExists` 开关与 `journal.totalArticles` 总数回退；`ArticleMetadata` 新增 `sourceId`/`keywords`，列表合并会补齐重复文章的缺失字段并合并期刊信息。
- 翻页补全：在标准 `<link rel="next">` 外，受控支持 MDPI `/search` 的 `More Articles`、`/most-recent` 的 `See All Most Recent Articles` 与 Frontiers `/articles` 的 `See All`/`Next`；续页仍经过域名白名单、授权规则、去 fragment 与当前页去重校验。聚合文章数达到正数 `totalItems` 时提前停止翻页。
- 离线测试：`dailypaper-browser` 47 项通过（cache 7、challenge 5、extract 21、publishers 8、rate_limit 6）；`dailypaper-api` 12 项单元测试（含 browser 11 项）+ 32 项集成测试通过。
- 真实样本校验：本地捕获的 Frontiers Plant Science 首页提取 4 篇/4 条链接、文章列表第 1 页提取 24 篇/24 条链接，`totalItems = 37307`，下一页分别为 `https://www.frontiersin.org/journals/plant-science/articles` 与 `https://www.frontiersin.org/journals/plant-science/articles?page=2`；MDPI Genes 首页/最新文章/搜索页分别提取 14/50/50 篇，续页链为 `journal/genes` → `journal/genes/most-recent` → `search?journal=genes&sort=publication_date` → `search?...&page=2`。
- 静态检查：`cargo fmt --all -- --check`、清除代理后的 `cargo check --workspace --all-targets --offline --locked`、`cargo clippy --workspace --all-targets --offline --locked -- -D warnings`、`cargo test --workspace --offline --locked -- --test-threads=1` 与 `git diff --check` 通过。
- 未完成项：未在真实桌面运行 `npm run tauri:dev` 手工验证隐藏 WebView 连续导航；浏览器采集尚未接入 `dailypaper-collector` 定时 provider，字段映射与发布商启停仍待后续任务。

## DP-069 接入 dailypaper-collector 验证（2026-12-30）

- 接入：`dailypaper-collector` 新增 `BrowserPageFetcher`/`BrowserProvider`，支持 `frontiers` 与 `mdpi`，并通过 `CollectorManager::set_browser_fetcher` 接入手动触发与定时调度；合并 DP-068 的 OpenAlex 后，`KNOWN_SOURCES` 与核心来源常量为七来源。
- 运行时保护：Tauri `BrowserPageBridge` 复用共享 `BrowserRuntimeState`，同一隐藏 WebView 串行抓取，沿用限速/抖动/缓存/冷却、`maxPages`、`totalItems`、循环 URL 检测与授权域名校验。
- 配置与数据：collector 配置升级 v7，支持 `journalUrls`/`maxPages` 及两个并行 v6 分支的统一迁移（补齐 OpenAlex/Frontiers/MDPI、修复 11 本 ISSN）；Frontiers/MDPI 论文可通过存储来源白名单进入论文池与每日推荐，设置页及引导页可启停来源。
- 离线测试：`browser_provider.rs` 6 项、`config.rs` 6 项、`config_store.rs` 12 项、`dailypaper-storage` 论文池 3 项通过；完整 `cargo test --workspace --offline --locked -- --test-threads=1` 通过。
- 静态与前端检查：`cargo fmt --all -- --check`、`cargo check --workspace --all-targets --offline --locked`、`cargo clippy --workspace --all-targets --offline --locked -- -D warnings`、`npm run typecheck`、`npm test -- --testTimeout=15000`（83 文件 / 1201 项）、`npm run build`、`git diff --check` 全部通过。
- 未完成项：未在真实桌面运行 `npm run tauri:dev` 手工联网验收隐藏 WebView 连续导航与出版社定时采集。

## DP-068/DP-069 合并验证（2026-12-30）

- 合并结果：统一为 Europe PMC/PubMed/bioRxiv/arXiv/OpenAlex/Frontiers/MDPI 七来源与配置 v7；`version < 7` 同时补齐 OpenAlex、Frontiers、MDPI 来源及 32 本补充期刊、修复 11 本 ISSN，覆盖两个并行 v6 分支的升级路径。
- 冲突修复：合并 `dailypaper-storage` 论文池测试时移除重复的 `paper-6` OpenAlex 插入，保留一条论文记录同时关联 Frontiers 与 OpenAlex 来源元数据；统一采集/后端架构/前端采集/期刊指标/浏览器架构与任务文档中的七来源、v7 描述。
- Rust：`cargo fmt --all -- --check`、清除代理后 `cargo check --workspace --all-targets --offline --locked`、`cargo clippy --workspace --all-targets --offline --locked -- -D warnings`、`cargo test --workspace --offline --locked -- --test-threads=1` 全部通过。
- 前端：`npm run typecheck`、`npm test -- --testTimeout=15000`（83 文件 / 1201 项）、`npm run build` 全部通过；`git diff --check` 通过。
- 未完成项：未运行 `npm run tauri:dev` 做真实桌面隐藏 WebView 联网采集手工验收。

## DP-065 v0.5.4 发布准备（2026-12-29）

- 发布范围：汇总 `v0.5.3` 之后合并的 DP-055 至 DP-064，包括动态代理、UI 交互修复、设置与论文池输入、Agent 对话记录与分页、GA4 自动埋点及防风暴限流、arXiv/bioRxiv 分区采集与文本清洗、期刊/分区专业预设、设置页与引导重构；`changelog.json` 顶部新增 v0.5.4 中英文条目（11 条）。
- 版本核对：`package.json`、`package-lock.json`（根包两处）、`src-tauri/tauri.conf.json`、workspace 根与 12 个 crate `Cargo.toml`、`src-tauri/Cargo.lock` 的 13 个 `dailypaper-*` 包及 PDF 解析 User-Agent 均为 `0.5.4`；`cargo metadata --offline --no-deps --locked` 与 JSON 解析校验通过，updater `latest.json` 端点不变。
- 前端：`npm run typecheck`、`npm run build`、`npm run test:css -- --testTimeout=15000`（8 文件 / 140 项）、`npm test -- --testTimeout=15000`（83 文件 / 1199 项）通过；首次 CSS 管线用例 5 秒超时，按仓库既有做法提高超时后通过。
- Rust：`cargo fmt --all -- --check`、清除代理后 `cargo check --workspace --all-targets --offline --locked`、`cargo clippy --workspace --all-targets --offline --locked -- -D warnings`、`cargo test --workspace --offline --locked -- --test-threads=1` 全部通过。
- 代码检查：`git diff --check` 通过。
- 发布：PR #58 待合并；合并到 `main` 后推送与 `src-tauri/tauri.conf.json` 一致的 `v0.5.4` 标签触发 Release 工作流。当前未推送标签、未触发发布。

## DP-074 v0.5.5 发布准备（2027-01-01）

- 发布范围：汇总 `v0.5.4` 之后合并的 DP-066 至 DP-073，包括 Agent 多轮缓存与去重读取、无轮数限制与原文输入及后端坐标计算、AI Provider 模型发现与上下文/输出配置及自动 compact、Agent 工具与章节批量读取/附件分析/标注 CRUD/URL 搜索、延伸问题同轮生成、Agent 上下文与长期记忆重构、Cell 等大 PDF 预览修复、OpenAlex 补充期刊采集、Frontiers/MDPI WebView 浏览器采集与自动翻页以及前后端稳定版依赖升级；`changelog.json` 顶部新增 v0.5.5 中英文条目（9 条）。
- 版本核对：`package.json`、`package-lock.json`（根包两处）、`src-tauri/tauri.conf.json`、workspace 根与 13 个 crate `Cargo.toml`、`src-tauri/Cargo.lock` 的 14 个 `dailypaper-*` 包及 PDF 解析 User-Agent 均为 `0.5.5`；`cargo metadata --offline --no-deps --locked` 与 JSON 解析校验通过，updater `latest.json` 端点不变。
- 前端：`npm run typecheck`、`npm run build`、`npm run test:css -- --testTimeout=15000`（8 文件 / 143 项）、`npm test -- --testTimeout=15000`（88 文件 / 1365 项）通过。
- Rust：`cargo fmt --all -- --check`、`cargo check --workspace --all-targets --offline --locked`、`cargo clippy --workspace --all-targets --offline --locked -- -D warnings`、`cargo test --workspace --offline --locked -- --test-threads=1` 全部通过。
- 代码检查：`git diff --check` 通过。
- 发布：发布准备 PR #67 待合并；合并到 `main` 后推送与 `src-tauri/tauri.conf.json` 一致的 `v0.5.5` 标签即可触发 Release 工作流。当前未推送标签、未触发发布。
