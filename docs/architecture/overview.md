# 系统总览

DailyPaper 是本地优先的 Tauri 2 桌面应用：Vue 3 前端运行在 Tauri WebView 中，全部业务逻辑与本机能力由 Rust workspace 实现，数据保存在本地 SQLite 与数据目录，不需要 Python 服务、浏览器 Web 后端或在线必需服务。

```text
Europe PMC / PubMed
        │ async reqwest
        ▼
dailypaper-net (代理/共用 reqwest) ──┐
dailypaper-collector ────────────────┤
dailypaper-ai (providers + rig model)┤
dailypaper-pdf (pdf-index) ──────────┤
dailypaper-agent (tools + JSONL) ────┼──► dailypaper-storage (SQLx/SQLite + 私有文件)
dailypaper-recommend ──┘            ▲
                                    │ typed API
                             dailypaper-api (薄 IPC commands)
                                    ▲ invoke / events
                         Vue 3 + Pinia + Vue Router (Tauri WebView)
```

## 边界与分层

- **Tauri 应用壳**（`src-tauri/src/`）：装配 runtime、paths、storage、collector、pdf、fulltext 与任务状态；在异步后台任务中完成后端初始化后再延迟创建无原生边框主窗口，避免阻塞 UI 主线程；注册 `dailypaper-api` 的异步 commands，支持创建带同样自绘标题栏的独立 PDF 窗口并在主窗口/独立窗口间还原阅读状态；注册 `tauri-plugin-updater`/`tauri-plugin-process`，通过 GitHub Release 的 `latest.json` 与签名校验后台下载更新并在侧栏提示重启。
- **IPC 适配层**（`src-tauri/crates/dailypaper-api/`）：只做输入校验、调用稳定 crate API、序列化响应与安全错误字符串映射，不承载领域算法或直接编写 SQL。前端只通过 `src/services/desktop.ts` 封装后的 typed IPC 调用。
- **存储层**（`src-tauri/crates/dailypaper-storage/`）：统一管理 SQLite schema/migrations、全部论文与读者数据、采集批次、AI provider/缓存、推荐偏好与每日快照、PDF 元数据/标注、Agent 会话索引/跨对话 FTS/待确认标注、引导元数据、数据目录迁移 API；通过共享 `Arc<RwLock<StorageState>>` 支持运行期数据库/数据目录热切换。
- **领域能力**：
  - `dailypaper-recommend`：在 storage 读出的论文/评分/偏好上完成多信号推荐、论文池筛选排序、每日推荐快照与页面读模型。
  - `dailypaper-collector`：公开来源异步采集、去重/规范化、事务入库编排、进度、配置/状态持久化、Asia/Shanghai 调度与 `CollectorManager` 手动/定时触发。
  - `dailypaper-net`：跨平台代理自动检测（环境变量、Windows 注册表、macOS `scutil --proxy`、Linux GNOME `gsettings`）、后台定时刷新与 TTL、按代理变化重建 `reqwest` 客户端（loopback 始终绕过、支持 SOCKS）。
  - `dailypaper-ai`：基于 `rig` 的 provider 校验、共享 `completion_model` 模型构建与单轮完成调用（使用动态代理传输，OpenCode Go 注入 `x-opencode-session` 请求头）、摘要翻译、全文方法/贡献解读、推荐偏好扩展与安全错误分类；不承载 Agent 工具循环或 Agent 事件协议。
  - `dailypaper-pdf`：open access 查找、bioRxiv/Nature 固定 PDF 来源候选链、收藏自动获取（3 次重试状态机与手动重试）、流式动态代理 `reqwest` 下载、本地 PDF 状态、`pdf_oxide` 元信息/全文解析与 `fulltext-cache`、Europe PMC JATS 回退、按 PDF SHA-1 隔离的逐页预解析索引（`pdf-index`：文本 span、图片去重、阅读顺序、Markdown 与 `page-v1` 几何）。
  - `dailypaper-agent`：PDF 阅读 Agent 领域服务，基于 `dailypaper-ai::completion_model` 直接驱动 `rig` 多轮工具循环与 `AgentStreamChunk` 流式事件，并组合预解析索引、当前页/选区上下文、前端快照请求、待确认标注、被引论文隔离缓存、JSONL 对话与 artifacts 持久化、自动 compact 与跨对话搜索索引。
  - `dailypaper-ga`：GA4 Loopback WebView 隔离传输；在 `127.0.0.1` 随机端口提供一次性隔离页面、严格 CSP 与回调校验，加载 `gtag.js` 并在加载阶段禁用自动命中后通过 `gtag('event', ...)` 上报事件，提供进程级事件令牌桶并持久化 `analytics/client.json` 中的 `client_id`，由 `dailypaper-api::ga` 在创建隐藏 `incognito` WebView 前限流后通过 `ga_track_events` 转发事件；默认启用 `G-HF70VPS5VB`，可由环境变量覆盖或关闭。
  - `dailypaper-runtime` / `dailypaper-paths` / `dailypaper-core`：运行时目录/tracing/外链打开、路径解析与位置指针、共享错误与核心类型。
- **前端**（`src/`）：Vue 3 + TypeScript + Pinia + Vue Router（hash history）+ Vite；服务层只经 Tauri IPC 访问后端；PDF 阅读器内置 PDFium WASM，无 CDN 或运行时图标包依赖。
- **数据位置**：debug 默认仓库 `runtime/`，发布默认 OS app-data 下 `data/`；当前数据目录位置保存在 OS app-data 的 `data-location.json`。论文、采集、推荐、AI、PDF、标注、Agent 对话索引与 artifacts、逐页 PDF 索引均由本机管理；JSONL 对话记录与 artifacts 位于数据目录 `agent/`，可重建的 `pdf-index/` 与 `agent-citations/` 也在数据目录内。
- **隐私与安全**：数据库、Agent JSONL/artifacts 与私有配置不提交 Git；API Key 只在本地 SQLite 保存，公开视图仅返回掩码，日志/错误/URL 不包含密钥、笔记或全文；只有用户当前问题、所选 PDF 上下文与必要的工具/快照结果会发送给已配置的模型服务；外链只允许 HTTP(S) 且经系统浏览器打开；GA 隔离页仅接受同源回调与严格 CSP 限定的 Google Analytics 请求，默认启用并自动采集 `app_open`、匿名页面/交互与业务白名单结果，不附带论文内容、笔记、搜索词或输入值，前后端限流并静默丢弃重复/超限事件，可用 `DAILYPAPER_GA_MEASUREMENT_ID=off` 关闭。

各功能行为详见 [recommendations.md](../features/recommendations.md)、[paper-reading.md](../features/paper-reading.md)、[journal-metrics.md](../features/journal-metrics.md)、[reading-agent.md](../features/reading-agent.md)、[library.md](../features/library.md)、[collection.md](../features/collection.md)、[onboarding-settings.md](../features/onboarding-settings.md)、[desktop-shell.md](../features/desktop-shell.md)、[analytics.md](../features/analytics.md)、[data-management.md](../features/data-management.md)。跨页面 UI 规范见 [UI 设计规范](../ui/design.md)，测试规范见 [测试规范](../workflows/testing.md)。
