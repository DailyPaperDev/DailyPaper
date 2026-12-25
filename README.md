# DailyPaper

DailyPaper 是本地优先的论文推荐与阅读跟踪桌面应用：从 Europe PMC 与 PubMed 公开采集论文，按个人评分与自定义偏好生成每日推荐，并在应用内阅读本地 PDF、做标注与笔记。应用采用 **Tauri 2 + Rust 后端 + Vue 3 前端**，不依赖 Python 服务、浏览器 Web 后端或在线必需服务。

## 架构与目录

项目采用标准 Tauri 根目录结构：

```text
.
├── package.json / package-lock.json / vite.config.ts / tsconfig.json
├── index.html
├── public/                       favicon 与静态资源
├── src/                          Vue 3 + TypeScript + Pinia 前端源码
├── src-tauri/                    Tauri 2 桌面壳与 Rust Cargo workspace
│   ├── Cargo.toml                workspace 成员与集中依赖版本
│   ├── tauri.conf.json           窗口、图标与构建命令
│   ├── src/                      应用装配与后台异步初始化
│   └── crates/
│       ├── dailypaper-core/      共享错误与核心类型
│       ├── dailypaper-net/       跨平台代理自动检测与动态重建 reqwest 客户端
│       ├── dailypaper-runtime/   运行时目录、日志、外链校验与系统浏览器启动
│       ├── dailypaper-storage/   SQLx/SQLite schema、全部本地数据与私有文件
│       ├── dailypaper-paths/     数据目录解析、位置指针与 paths.json
│       ├── dailypaper-api/       薄 Tauri IPC commands
│       ├── dailypaper-recommend/ 推荐算法、论文池/每日推荐/偏好页面读模型
│       ├── dailypaper-collector/ Europe PMC/PubMed 采集、调度与进度
│       ├── dailypaper-ai/        rig AI provider 调用与翻译/解读/偏好扩展
│       └── dailypaper-pdf/       开放获取 PDF、pdf_oxide 全文解析与缓存、PDF 文档元信息提取（Info/XMP）与 Crossref 元信息检索
├── changelog.json               应用更新日志（发版更新只改此文件）
├── config/collector.json         公开采集默认配置
├── docs/                         分层文档与功能说明
├── .github/workflows/            GitHub Actions 发布与自动更新 CI
├── runtime/                      本地默认数据目录（不提交）
└── .agent/tasks/                 任务记录与索引
```

- Rust 依赖集中声明在 `src-tauri/Cargo.toml` 的 `[workspace.dependencies]`，各 crate 通过 `workspace = true` 引用；Rust crate 集成测试位于各 crate 的 `tests/` 目录。
- 前端只通过 `@tauri-apps/api` typed IPC 调用 Rust 命令（封装在 `src/services/desktop.ts` 及各功能 service 中）；路由固定使用 hash history，不包含浏览器 Web 兼容分支。样式分片位于 `src/styles/`，由 `src/styles.css` 按顺序导入（`ui-kit.css` 最后导入统一组件与主题细节）。
- 本地数据统一由 `dailypaper-storage` 管理（SQLite migrations、论文、关键词、评分与档案、收藏与笔记、收藏 PDF 自动尝试状态、推荐偏好、每日快照、AI provider/开关/缓存、PDF 元数据与标注、Library 分组/标签/附件、采集批次与来源元信息）；`dailypaper-recommend` 在读取的 storage 数据上计算推荐与分页读模型，`dailypaper-api` 只做参数校验/序列化与调用。
- 所有网络客户端（采集、PDF 查找/下载/全文、AI）共用 `dailypaper-net`：自动检测环境变量与 Windows/macOS/Linux 系统代理，后台定时刷新并在代理变化时重建 `reqwest` 客户端；本地回环地址始终绕过代理，支持 SOCKS。

## 主要功能

- 推荐页内通过“推荐 / 论文池”分段开关统一切换每日推荐与论文池：完整论文池（含 `poolOnly` 与 1 档论文）按采集日/日期/期刊/关键词聚合/搜索/排序（发表时间、收集时间、兴趣程度、精选、期刊）筛选与分页，旧 `/daily`、`/pool`、日期深链兼容重定向；每日推荐从同一论文池候选集生成。
- Zotero 风格 Library 文献库（侧栏 `Library`）：独立库成员表与三栏布局（分组/标签侧栏 + 可列宽拖拽/自动适配/列选择/多字段排序的表格 + 可折叠详情面板），在库内管理分组与标签、5 行折叠摘要与翻译、资源链接图标与卷期/页码详细元信息（详细信息展开卷、期、页码、ISSN、出版商、文献类型、语言、在线/印刷发表日期、关键词、作者 ORCID 主页链接与参考文献），为单篇论文关联多个 PDF 附件并打开阅读；分组/标签不再显示悬停三点按钮而通过右键菜单操作（分组保持单层，右键“更换图标”/重命名/删除；标签右键重命名/删除；不支持分组嵌套或拖拽分组；分组项左侧显示可选彩色图标，含原子/DNA/望远镜/试管等 20 种科研与通用图标；分组标题行 `+` 仅在悬停整个分组区块时显示且与分组数字右对齐）；主标题按选择显示“全部文献”/分组名并在同时选择标签时追加蓝色 `#标签名` 并与分组名保留间距（如 `Group Name #Tag`）、侧栏顶部 `Library` 与右侧标题区不显示篇数统计，且不再显示清除 chip（仅搜索关键词保留清除），左侧分组/标签栏可拖拽边界连续调宽（可见约 33–360px 并本地持久化，仅拖到 ≤32px 才折叠），折叠后仅在应用侧栏右边界显示细线且悬停高亮，向右拖拽随指针连续展开（双击边界恢复默认宽度），右侧详情面板左边界亦支持拖拽调宽（260–640px 并本地持久化、双击恢复默认宽度）；列表固定每页 50 篇，默认一次显示全部，仅当前列表超过 50 篇时才显示简洁分页栏；支持通过文件选择器、详情面板、论文卡片“发送到 Library”或直接拖拽 PDF 到页面添加（校验 PDF 头、自动从内嵌元信息/文件名提取 DOI 并按标题+作者查询 Crossref 元信息（CrossRef 不可用、限流或未收录时回退 OpenAlex），失败时回退内嵌信息，支持一次拖入多个 PDF，自动归入当前分组）、按 DOI 添加论文并自动查询开放获取 PDF 下载、右键菜单快捷操作（添加到分组/标签、添加 PDF、更新元信息、删除记录移入回收站）；Library 回收站保留删除记录并可一键恢复或确认后彻底删除（侧栏回收站入口上方无分隔线且上下留白一致），标签与分组一致使用右键菜单重命名/删除；所有进入 Library 的论文（PDF 导入、DOI 添加、从推荐/收藏发送、详情面板追加 PDF）入库后自动通过 CrossRef（不可用或未收录时回退 OpenAlex）刷新并更新标题、作者（含 ORCID 链接）、期刊、ISSN、出版商、文献类型、语言、发表日期/在线/印刷日期、摘要、DOI、链接、关键词、卷期页码、参考文献（含 DOI/链接）等数据库字段，详情面板作者可点击个人主页链接、参考文献默认显示前三篇（从 1 开始编号，仅展示可点击题目与期刊，无单独 DOI 链接）并可展开全部，查询失败保留已导入信息且不阻断入库；PDF 元信息由 `pdf_oxide` 合并 Info 与 XMP 提取（识别 `prism:doi`/自定义 `/doi` 等字段）；上传 PDF 自动检测 Library 内 DOI/标题/相似标题重复并弹出处理对话框（打开详情跳转、替换旧 PDF 并更新元信息、追加为新附件或仍然新增），预印本与期刊版本入库自动合并并以期刊为准、保留旧别名；删除等确认使用应用内 `ConfirmDialog`；标题栏最小化始终最小化到任务栏；系统托盘可用并开启“关闭时最小化到托盘”时右上角关闭自动隐藏到托盘，无托盘宿主时开关提示失败、关闭降级为普通最小化；附件阅读器支持主窗口/独立窗口分离还原与元信息查看，中英文、light/dark 与宽屏自适应布局完整适配。
- 多信号可解释推荐：主题/标签相似度、期刊偏好、自定义关键词/描述（可选 AI 扩展，受 AI 功能开关控制）、新鲜度、探索多样性与正负评分；每日快照完成态冻结，未完成时可按最新偏好重建。
- 评分档案：归档/重置先保存可恢复快照，重新启用档案时自动归档当前不同评分，支持列表与删除。
- 统一论文卡片、关键词/期刊/发表日期点击聚合到论文池筛选、资源图标分组/提示、小红花图形化评分（默认折叠）、按需中文摘要翻译、基于全文的方法/贡献 AI 解读；卡片底部“发送到 Library”为纯图标按钮，收藏夹卡片与推荐页保持一致，仅保留收藏 PDF 工具而不显示笔记/复制 AI 提示词。
- 收藏夹、笔记、收藏页分页、桌面端 Rust SQLite 收藏状态与本地 PDF 持久化、Markdown 导出。
- 收藏论文自动获取 PDF：收藏后后台按 bioRxiv `.full.pdf` / Nature 文章 PDF 固定 URL → 已有缓存链接 → OpenAlex/Unpaywall 强刷新顺序尝试下载并校验 PDF 头；自动最多尝试 3 次并持久化尝试状态，3 次失败后在收藏工具行显示可反复点击的重试按钮；取消收藏停止任务，启动时恢复未完成收藏任务，手动重试忽略旧缓存。
- PDFium WASM（`@embedpdf/engine`）本地 PDF 阅读器：高分屏缩放瓦片、跨页文本选区高亮/下划线/删除线、备注自动保存、自定义滚动条、URL 视图恢复、浅/深主题跟随；Tauri 标题栏支持多 PDF 标签切换/关闭并保留阅读状态（每个标签独立挂载阅读器实例，切换不重新加载）；支持将 PDF 分离到极简自绘标题栏独立窗口（标题栏显示省略号截断的 PDF 文件名 + 页数，集成精简 PDF 控件，无标签/检查更新/下载与全屏按钮）、按当前页码/缩放/阅读位置/备注面板还原回主窗口；工具栏右侧提供 info 元信息按钮（元信息由后端 `pdf_oxide` 提取并展示标题/作者/页数/大小等），移除上一页/下一页/工具栏缩放控件，缩放改为左下角半透明胶囊（hover/focus 不透明，点击中间百分比恢复 100%）；支持键盘快捷键（PageUp/PageDown 或左右方向键翻页、上下方向键滚动、+/- 缩放、0 适应宽度）；PDF 左侧提供按自然比例显示的页面缩略图侧栏（无黑边、点击跳页、仅框选预览图、拖拽调宽、缩到阈值自动隐藏并可从左边缘拖出），页码支持扁平输入框数字跳转；标记可点击定位备注，无备注时仅在右下角显示铅笔按需编辑；以及仅通过 F11 切换的全屏沉浸阅读（隐藏标题栏/侧栏、工具栏自动隐藏并可在顶部/聚焦唤起、Escape 退出全屏）。
- 完整中英文界面（`vue-i18n`）：所有页面、组件、弹层、tooltip、状态/错误/toast 与 aria 文案随设置即时切换并持久化；论文卡片英文标签使用 `Abs.` / `Meth.` / `Contrib.` 简写并在 hover 1 秒后显示完整英文，避免挤占正文空间；启动使用主题化内联 HTML splash，并行预加载运行时/配置/bootstrap/初始路由后挂载 Vue 应用。
- 公开来源多线程并行采集与定时调度（Europe PMC/PubMed/bioRxiv 并发数可配置、分批/分页 worker、PubMed XML 线程池 DTD 解析、bioRxiv 预印本分页抓取与本地关键词过滤）、重试与来源隔离、`collector-progress` Tauri 事件实时推送进度、首次启动独立引导窗口、AI provider 配置与功能开关、数据目录在线迁移（系统文件夹选择器）。首次启动引导与设置页支持按时间范围采集：快捷选择最近 7/30/90/180 天或自定义最近 N 天（1–3650，默认 30）、自定义起止日期与实时范围预览；已入库/已见论文按规范化 DOI 与标题在各来源分页筛选阶段跳过，不会重复写入，并可继续向后获取新论文。
- 设置页两栏分类布局（应用/外观/论文采集/AI/数据/推荐）：检查更新、开机自启、关闭时最小化到托盘、GitHub 入口、更新日志（读取 `changelog.json`）、主题/语言/默认侧栏折叠、采集并发与来源、期刊（默认展开）与时间（默认展示当前定时），AI 设置、数据目录选择与迁移、推荐偏好与评分档案；配置中心位于 `dailypaper-core`，持久化于 `config/app.json`。统一 UI kit 提供暖纸张浅色与冷调中性深色主题、扁平无阴影控件与自定义下拉选择。
- AI provider 支持 OpenAI-compatible / Anthropic / Gemini；OpenCode Go（`opencode.ai`）自动通过 Responses 端点并附带 `x-opencode-session: dailypaper` 请求头，AI 请求随系统代理开关实时恢复连接。
- 桌面自绘标题栏（无原生边框、应用图标、拖动/最大化、主题切换、采集进度、窗口控制）、可折叠侧栏（展开 200px / 折叠 52px 居中图标，选中与悬停仅高亮图标不显示圆形背景）、路由页面 KeepAlive 缓存、系统浏览器打开 HTTP(S) 外链。
- 自动更新：应用启动后延迟检查并每 6 小时自动检查 GitHub Release 更新列表 `latest.json`；发现新版本后在后台下载并校验签名，侧栏底部显示新版本版本/下载进度/“重启更新”操作（展开为紧凑文字操作，折叠为图标、细进度条或提示点），下载完成后提示重启应用；设置页“检查更新”也可手动触发，下载完成后同一按钮变为“重启更新”，点击即安装并重启。

## 快速开始

环境要求：

- Node.js 与 npm
- Rust 1.95+ 与 Cargo
- 平台 WebView/Tauri 构建依赖：Linux 需 GTK 3、WebKitGTK 4.1、librsvg 开发包；Windows 使用 WebView2；macOS 使用 Xcode Command Line Tools

安装与开发启动：

```sh
npm install
npm run tauri:dev
```

打包与构建：

```sh
npm run tauri:build
```

前端检查、构建与 Vitest 测试（覆盖 domain/composables/stores、UI/功能组件、页面与 CSS/布局）：

```sh
npm run typecheck
npm run build
npm test
npm run test:css
```

Rust 格式化、检查与完整测试：

```sh
cd src-tauri
cargo fmt --all -- --check
cargo check --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## 发布与自动更新

GitHub Actions 发布工作流位于 `.github/workflows/release.yml`：推送与 `src-tauri/tauri.conf.json` 版本一致的 `v*` 标签（例如 `v0.5.1`）或在 Actions 中手动触发 Release（输入相同标签）时：

- 校验标签与应用版本一致，并确认仓库 Secret `TAURI_SIGNING_PRIVATE_KEY` 已配置；
- 在 Linux x86_64（`.deb` / `.AppImage`）、Windows x64（NSIS `.exe`）、macOS Apple Silicon 与 Intel（`.dmg`）并行构建，通过 `tauri-action` 生成并上传更新签名产物与 `latest.json`；
- 所有平台构建成功后校验资产齐全再将 GitHub Release 发布为非草稿状态；任一平台失败时 Release 保持 Draft，不对外发布残缺版本。

仓库 Secrets 需配置 `TAURI_SIGNING_PRIVATE_KEY`（Tauri updater 签名私钥内容或文件路径）；如私钥设置了密码，同时配置 `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`。更新公钥以内容形式写入 `src-tauri/tauri.conf.json` 的 `plugins.updater.pubkey`，更新端点为 `https://github.com/DailyPaperDev/DailyPaper/releases/latest/download/latest.json`。

设置页“检查更新”和启动后的自动检查均使用该更新源（下载完成后设置页按钮变为“重启更新”，点击安装并重启）；发布版（release）页面禁用右键与浏览器调试快捷键/检查器，开发模式保留调试能力；Linux 自动更新使用 AppImage 版本（`.deb` 用户请手动下载新版安装包），仓库为私有仓库时匿名访问 Release 资产会失败，自动更新需要将仓库公开或改为可匿名访问的镜像/代理更新源。

首次启动会在数据目录中创建 SQLite schema 与引导状态，并在独立固定尺寸引导窗口（816×540，无边框、可拖动）中显示引导流程（选择数据目录、期刊范围、可选 AI provider/API Key、来源手动选择并开始采集或跳过）。不预置论文语料；没有 API Key 也可使用采集、推荐、评分、收藏与 PDF 功能，仅 AI 翻译/解读/偏好扩展需要配置 provider。

## 数据目录与配置

- debug 构建默认数据目录为仓库 `runtime/`；发布构建默认使用操作系统 app-data 下的 `data/`。
- 当前数据目录位置保存在操作系统 app-data 的私有 `data-location.json`，后续启动据此恢复；在线迁移在设置页/引导中执行，迁移旧数据前校验并在失败时保留原数据目录。
- `DAILYPAPER_DATA_DIR` 可显式指定数据目录；`DAILYPAPER_DB_PATH`、`DAILYPAPER_PDF_DIR`、`DAILYPAPER_PATHS_CONFIG` 可覆盖单个路径资源；`DAILYPAPER_COLLECTOR_CONFIG` 可指定采集配置 JSON；`DAILYPAPER_COLLECTOR_EMAIL` 可提供公开采集联系邮箱。数据目录选择在界面中使用系统文件夹选择器，不要求手动输入路径。
- 环境变量显式覆盖存在时不执行空库切换/在线目录迁移，请先移除覆盖。

| 路径 | 用途 |
| --- | --- |
| `radar.db` | 论文、关键词、评分/档案、偏好、每日快照、收藏/笔记、收藏 PDF 自动尝试状态、AI provider/功能开关/缓存、PDF 元数据、标注、采集批次与来源元信息 |
| `pdfs/` | 下载的开放获取 PDF 文件（`pdfs/library/` 保存 Library 手动上传与自动下载的附件） |
| `fulltext-cache/` | `pdf_oxide` 全文 Markdown/图片与校验元数据 |
| `config/collector.json` | 数据目录内的采集配置副本（首次启动写入默认值，可本地修改，含来源开关与并发数；设置页默认展示定时采集时间） |
| `changelog.json` | 应用更新日志唯一数据源（中英文条目按版本维护，设置页读取展示；每次发版只需修改此文件） |
| `config/app.json` | 配置中心持久化（应用/外观/采集偏好；损坏或非法值回退默认） |
| `collector-state.json` | 采集历史与去重状态 |
| `collector-journals.json` | 已选期刊范围 |
| `paths.json` | 可选的显式路径配置 |

请保护数据目录：数据库可能包含 API Key、评分、笔记与阅读历史，不要提交数据库、PDF、日志、缓存或备份。

## 测试与文档

- 测试仅使用临时数据库与合成论文记录，不依赖真实 `runtime/` 数据、API Key 或网络；mock HTTP 用于网络 provider 测试。
- 详细文档见 [`docs/README.md`](docs/README.md)：流程与验证、架构（后端/前端/数据）、功能说明（推荐、论文阅读、Library、采集、引导设置、数据管理）。
- 仓库文件索引见 [`AGENTS.md`](AGENTS.md)。
