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
│       ├── dailypaper-runtime/   运行时目录、日志、外链校验与系统浏览器启动
│       ├── dailypaper-storage/   SQLx/SQLite schema、全部本地数据与私有文件
│       ├── dailypaper-paths/     数据目录解析、位置指针与 paths.json
│       ├── dailypaper-api/       薄 Tauri IPC commands
│       ├── dailypaper-recommend/ 推荐算法、论文池/每日推荐/偏好页面读模型
│       ├── dailypaper-collector/ Europe PMC/PubMed 采集、调度与进度
│       ├── dailypaper-ai/        rig AI provider 调用与翻译/解读/偏好扩展
│       └── dailypaper-pdf/       开放获取 PDF、pdf4rag 全文解析与缓存
├── config/collector.json         公开采集默认配置
├── docs/                         分层文档与功能说明
├── runtime/                      本地默认数据目录（不提交）
└── .agent/tasks/                 任务记录与索引
```

- Rust 依赖集中声明在 `src-tauri/Cargo.toml` 的 `[workspace.dependencies]`，各 crate 通过 `workspace = true` 引用；Rust crate 集成测试位于各 crate 的 `tests/` 目录。
- 前端只通过 `@tauri-apps/api` typed IPC 调用 Rust 命令（封装在 `src/services/desktop.ts` 及各功能 service 中）；路由固定使用 hash history，不包含浏览器 Web 兼容分支。样式分片位于 `src/styles/`，由 `src/styles.css` 按顺序导入。
- 本地数据统一由 `dailypaper-storage` 管理（SQLite migrations、论文、关键词、评分与档案、收藏与笔记、推荐偏好、每日快照、AI provider/开关/缓存、PDF 元数据与标注、采集批次与来源元信息）；`dailypaper-recommend` 在读取的 storage 数据上计算推荐与分页读模型，`dailypaper-api` 只做参数校验/序列化与调用。

## 主要功能

- 完整论文池（含 `poolOnly` 与 1 档论文），按采集日/期刊/关键词聚合/搜索/排序（发表时间、收集时间、兴趣程度、精选、期刊）筛选与分页；每日推荐从同一论文池候选集生成。
- 多信号可解释推荐：主题/标签相似度、期刊偏好、自定义关键词/描述（可选 AI 扩展，受 AI 功能开关控制）、新鲜度、探索多样性与正负评分；每日快照完成态冻结，未完成时可按最新偏好重建。
- 评分档案：归档/重置先保存可恢复快照，重新启用档案时自动归档当前不同评分，支持列表与删除。
- 统一论文卡片、关键词点击聚合、资源图标分组/提示、评分折叠与重选、按需中文摘要翻译、基于全文的方法/贡献 AI 解读。
- 收藏夹、笔记、收藏页分页、桌面端 Rust SQLite 收藏状态与本地 PDF 持久化、Markdown 导出。
- PDFium WASM（`@embedpdf/engine`）本地 PDF 阅读器：高分屏缩放瓦片、跨页文本选区高亮/下划线/删除线、备注自动保存、自定义滚动条、URL 视图恢复、浅/深主题跟随；Tauri 标题栏支持多 PDF 标签切换/关闭并保留阅读状态；支持将 PDF 分离到极简自绘标题栏独立窗口（标题栏显示省略号截断的 PDF 文件名 + 页数，集成精简 PDF 控件，无标签/检查更新/下载与全屏按钮）、按当前页码/缩放/阅读位置/备注面板还原回主窗口；支持键盘快捷键（PageUp/PageDown 或左右方向键翻页、上下方向键滚动、+/- 缩放、0 适应宽度），以及仅通过 F11 切换的全屏沉浸阅读（隐藏标题栏/侧栏、工具栏自动隐藏并可在顶部/聚焦唤起、Escape 退出全屏）。
- 公开来源多线程并行采集与定时调度（Europe PMC/PubMed/bioRxiv 并发、分批/分页 worker、PubMed XML 线程池 DTD 解析、bioRxiv 预印本分页抓取与本地关键词过滤）、重试与来源隔离、`collector-progress` Tauri 事件实时推送进度、首次启动引导、AI provider 配置与功能开关、数据目录在线迁移。
- 桌面自绘标题栏（无原生边框、应用图标、拖动/最大化、主题切换、检查更新、采集进度、窗口控制）、可折叠侧栏、路由页面 KeepAlive 缓存、系统浏览器打开 HTTP(S) 外链。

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

前端检查与构建：

```sh
npm run typecheck
npm run build
```

Rust 格式化、检查与完整测试：

```sh
cd src-tauri
cargo fmt --all -- --check
cargo check --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

首次启动会在数据目录中创建 SQLite schema 与引导状态，并显示引导流程（选择数据目录、期刊范围、可选 AI provider/API Key、开始采集）。不预置论文语料；没有 API Key 也可使用采集、推荐、评分、收藏与 PDF 功能，仅 AI 翻译/解读/偏好扩展需要配置 provider。

## 数据目录与配置

- debug 构建默认数据目录为仓库 `runtime/`；发布构建默认使用操作系统 app-data 下的 `data/`。
- 当前数据目录位置保存在操作系统 app-data 的私有 `data-location.json`，后续启动据此恢复；在线迁移在设置页/引导中执行，迁移旧数据前校验并保留回滚备份。
- `DAILYPAPER_DATA_DIR` 可显式指定数据目录；`DAILYPAPER_DB_PATH`、`DAILYPAPER_PDF_DIR`、`DAILYPAPER_PATHS_CONFIG` 可覆盖单个路径资源；`DAILYPAPER_COLLECTOR_CONFIG` 可指定采集配置 JSON；`DAILYPAPER_COLLECTOR_EMAIL` 可提供公开采集联系邮箱。
- 环境变量显式覆盖存在时不执行空库切换/在线目录迁移，请先移除覆盖。

| 路径 | 用途 |
| --- | --- |
| `radar.db` | 论文、关键词、评分/档案、偏好、每日快照、收藏/笔记、AI provider/功能开关/缓存、PDF 元数据、标注、采集批次与来源元信息 |
| `pdfs/` | 下载的开放获取 PDF 文件 |
| `fulltext-cache/` | `pdf4rag` 全文 Markdown/图片与校验元数据 |
| `config/collector.json` | 数据目录内的采集配置副本（首次启动写入默认值，可本地修改） |
| `collector-state.json` | 采集历史与去重状态 |
| `collector-journals.json` | 已选期刊范围 |
| `paths.json` | 可选的显式路径配置 |

请保护数据目录：数据库可能包含 API Key、评分、笔记与阅读历史，不要提交数据库、PDF、日志、缓存或备份。

## 测试与文档

- 测试仅使用临时数据库与合成论文记录，不依赖真实 `runtime/` 数据、API Key 或网络；mock HTTP 用于网络 provider 测试。
- 详细文档见 [`docs/README.md`](docs/README.md)：流程与验证、架构（后端/前端/数据）、功能说明（推荐、论文阅读、采集、引导设置、数据管理）。
- 仓库文件索引见 [`AGENTS.md`](AGENTS.md)。
