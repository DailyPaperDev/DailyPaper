# DailyPaper

DailyPaper 是一个本地运行的每日论文推荐与阅读跟踪应用，面向基因组序列分析、计算生物学方法学论文。它把“每天采集论文 → 当天形成推荐 → 评完后查看全部非不感兴趣论文”组织成一条完整的每日工作流。

## 架构

前后端分离：

- **后端**：`src/dailypaper`，Python 3.12 + FastAPI + SQLAlchemy 2 ORM + SQLite，只提供 `/api/*`。
- **前端**：`frontend/`，Vue 3 + TypeScript + Pinia + Vue Router + Vite；页面、组件、状态、服务、领域逻辑分层实现。
- **内容**：`content/`，公开论文 JSON、每日报告和台账；通过 `dailypaper build` 同步到后端数据库。
- **运行时**：`runtime/radar.db` 保存读者评分、收藏、笔记、译文和 API Key，不进入版本控制。

开发时 Vite 把 `/api` 代理到 `http://127.0.0.1:8765`；也可通过环境变量 `VITE_API_BASE_URL` 让前端直接访问后端 API（后端已配置本地 Vite 来源的 CORS）。

## 功能

- **每日推荐**：按采集日划分论文池，从当天采集池按当前偏好预测分选最多 20 篇并保存快照。
- **按天查看**：通过日期下拉切换 2026-12-16、2026-12-17、2026-12-18 等采集日；缺少快照的日期首次查看时自动生成。
- **完成态自动展开**：当天推荐全部评分后，自动显示“今日推荐”和“其他论文 · 按感兴趣程度”；两组不重复，合起来覆盖全部非“不感兴趣”论文。
- **偏好与隐藏**：1–5 档评分、1 档隐藏、可临时显示隐藏论文；评分后当前卡片原地更新，不重排、不跳动。
- **收藏夹与阅读工具**：收藏、笔记、开放获取 PDF/全文查找与本地下载、应用内 PDF 查看器、AI 解读提示词、Markdown 导出。
- **统一论文卡片**：推荐、收藏、归档共用同一字段顺序（期刊/日期 → 标题 → 摘要 → 方法 → 贡献 → 资源/标签 → 评分/收藏）；缺失字段用一致占位，长文本统一“显示全部/收起”。
- **按需摘要翻译**：精编与候选论文的摘要都能切换中英文；只有点击“中文”才把当前摘要发给当前启用的 provider，译文缓存到本地 SQLite。
- **多 AI provider**：设置页可新增/编辑/删除 provider，修改 Base URL、模型与 API Key，切换默认或测试连接；支持 OpenAI-compatible（含 OpenCode Go）、Anthropic、Gemini。旧单 Key 配置升级后自动生成默认 provider，原有 Key/Base URL/模型不丢失；任何接口都不返回明文 Key。
- **内容与读者数据分离**：`content/papers.json` 是可公开的编辑内容；`runtime/radar.db` 是本地私有数据库，不进入版本控制。
- **可配置路径与显式迁移**：数据库与 PDF 目录可由环境变量或 `runtime/paths.json` 指定；`dailypaper migrate` 显式复制、校验并切换，不在改配置时偷偷移动文件。

## 快速开始

需要 Python 3.12、[uv](https://docs.astral.sh/uv/) 和 Node.js/npm。

```powershell
# 1. 后端：同步依赖、校验内容并启动 API
uv sync
uv run dailypaper build
uv run dailypaper serve

# 2. 前端：另开终端安装依赖并启动 Vite
cd frontend
npm install
npm run dev
```

打开 `http://127.0.0.1:5173/`。后端 API 在 `http://127.0.0.1:8765/api/health`。

Windows 也可以双击根目录的 `start.cmd`，或在 PowerShell 中运行：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/start.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/stop.ps1
```

`start.ps1` 会分别启动后端和 Vite 前端并打开 `http://127.0.0.1:5173/`。首次运行会创建 `runtime/radar.db` 并从 `content/papers.json` 导入内容；不会预翻译摘要，也不会写入任何 API Key。

### 环境变量

| 变量 | 用途 |
| --- | --- |
| `VITE_API_PROXY_TARGET` | Vite 开发/预览代理的后端地址，默认 `http://127.0.0.1:8765` |
| `VITE_API_BASE_URL` | 前端直接请求 API 的基地址（跨域部署时设置）；默认空，即同源 `/api` |
| `DAILYPAPER_CORS_ORIGINS` | 后端允许的 CORS 来源，逗号分隔；默认包含本地 5173/4173 |
| `DAILYPAPER_DB_PATH` | SQLite 数据库位置，默认 `runtime/radar.db` |
| `DAILYPAPER_PDF_DIR` | 本地 PDF 下载目录，默认 `runtime/pdfs/` |
| `DAILYPAPER_PATHS_CONFIG` | 本地路径配置文件位置，默认 `runtime/paths.json`（由 migrate 写入，属私有数据） |

### 前端构建

```powershell
cd frontend
npm run build       # 输出 frontend/dist
npm run preview     # 本地预览构建产物，代理 /api 到后端
```

生产部署时，把 `frontend/dist` 交给静态服务器，并让 API 地址可达；后端本身不托管 HTML。

## CLI

```text
uv run dailypaper build                 校验内容并同步 ORM 数据库
uv run dailypaper serve [--open]        启动本地 FastAPI 服务
uv run dailypaper status                查看论文、每日推荐、评分和收藏摘要
uv run dailypaper hints                 输出偏好提示（供下一次采集使用）
uv run dailypaper set-feedback ID 4     设置一篇论文的 1–5 档评分
uv run dailypaper clear-feedback        清空评分（仅供本地调试）
uv run dailypaper collect --dry-run     采集候选论文，仅预览+暂存，不改内容
uv run dailypaper collect --apply       采集并将通过校验的候选写入 pool
uv run dailypaper collect --source pubmed --since 2026-12-01
uv run dailypaper migrate --db-to D:/data/radar.db --pdf-to D:/data/pdfs
uv run dailypaper migrate --db-to ... --purge-old    # 验证成功后清理原文件
```

### 论文自动采集（DP-001）

采集器从公开、无需密钥的 Europe PMC 与 PubMed E-utilities 发现候选论文，标准化后按规范化 DOI 与标题去重，写入 git-ignored 的 `runtime/collector/` 暂存；`--apply` 只把符合 `content.py` 校验的候选作为 `poolOnly` 追加到 `content/papers.json` 的 `pool`，**不生成** method/contribution，也不触碰读者评分、收藏、笔记、译文或推荐快照。

- 采集配置在 `config/collector.json`（公开、无密钥）：检索词、期刊清单（含 ISSN）、日期窗口、每源上限、超时/重试/限流，以及定时任务开关与小时。联系邮箱可用环境变量 `DAILYPAPER_COLLECTOR_EMAIL` 提供，不写入仓库。
- 期刊清单分 `core`（正刊+方法学/基因组旗舰）与 `extended`（生命科学子刊+领域顶刊），共 77 种；可在设置页勾选子集，选择存于 `runtime/collector-journals.json`（私有）。未勾选时采集全部期刊。
- 定时任务在后端启动时注册（默认每天 06:00 Asia/Shanghai），也可在设置页手动触发“立即采集并入池 / 预览采集”。单来源失败会被隔离并在报告中列出，不影响其他来源。
- 状态与去重游标写在 `runtime/collector-state.json`；所有运行产物都在 `runtime/`，不进入版本控制。

相关 API：`GET /api/collect/status`、`POST /api/collect/run`、`GET /api/collect/history`、`GET/POST /api/collect/journals`。

### 开放获取 PDF（DP-003）

`pdf.py` 查到开放获取 PDF 后，`pdfstore.py` 会把合法 PDF 下载到被忽略的 `runtime/pdfs/`：只接受 http(s) URL，限制大小（30 MB）、超时（12 s）与重定向（3 次且每次重新校验目标），校验 `Content-Type` 与 `%PDF-` 文件头，先写临时文件再原子替换。文件名是论文 id 的哈希，元数据（相对文件名、来源 URL、时间、大小、状态）存在 `local_pdfs` 表，不记录绝对路径。

- 设置页“开放获取 PDF”面板提供“自动下载开放获取 PDF”开关（默认开启）与当前目录展示；收藏工具可手动“下载到本地 / 重试”，失败不写永久否定缓存，也不破坏已有本地文件。
- 卡片与收藏工具在有本地文件时显示“打开 PDF / 打开本地 PDF”，以覆盖层查看器在应用内打开（支持返回、新窗口打开、下载、加载失败提示），关闭后回到原列表且不改变排序；没有本地文件时回退到原来的开放获取链接。
- 状态通过 `/api/data` 的 `localPdfs` 返回；重复触发不会重复下载。相关 API：`GET/POST /api/pdf/settings`、`POST /api/papers/{id}/pdf/download`、`GET|HEAD /api/papers/{id}/pdf`。
- PDF 文件、临时 `.part` 和测试夹具都不进入版本控制。

### 统一卡片与摘要（DP-004）

- 37 篇精编论文的 `abstract` 由 OpenAlex 公开元数据按 DOI 的 `abstract_inverted_index` 重建回填，只新增字段、不改标题/方法/贡献/评分/收藏/推荐快照，不编造内容；`content.validate` 对精编与候选摘要使用同一 ≥80 字符规则（精编缺字段仍兼容旧数据）。
- 前端 `PaperCard.vue` 统一显示摘要、方法、贡献三段；候选论文方法/贡献缺失时显示“尚未精编，暂无结构化方法/贡献说明”占位，长文本统一展开交互，展开/收起不改变列表排序。
- `reading` store 用 `fieldKey(paperId, field)` 管理 `abstract`/`method`/`contribution` 的展开状态与中文视图；`/api/translate` 接受稳定字段名 `field: "abstract"`（当前仅翻译摘要），不再与 `poolOnly` 绑定。

### 路径配置与迁移（DP-005）

路径优先级统一为：CLI `--db` 显式参数 > 环境变量 > `runtime/paths.json` > 默认值；`serve`、`build`、`status`、`hints`、`collect` 与 `start.ps1` 都通过 `paths.resolve_db_path()` / `paths.resolve_pdf_dir()` 解析，不再各自拼接默认路径。设置页“本地数据位置”面板展示当前数据库、PDF 目录、来源与配置文件位置。

- `runtime/paths.json` 由 `migrate` 命令原子写入（`{"dbPath": "...", "pdfDir": "..."}`），属被忽略的私有文件，不提交个人绝对路径；环境变量优先于它，可用 `DAILYPAPER_PATHS_CONFIG` 改变配置文件位置。
- `dailypaper migrate --db-to ... --pdf-to ...` 必须显式执行：先打印源/目标与影响范围，数据库用 SQLite 在线备份（兼容 WAL）后用 ORM 校验 9 张关键表的计数与 schema，PDF 目录先复制到 `<target>.migrating`、逐文件校验 `%PDF-` 头与 SHA-256，再原子切换，最后才写配置。
- 目标已存在、源缺失、复制校验失败或中断时保留原数据并明确报错；默认保留原文件作为备份与回滚入口，只有 `--purge-old` 会在验证成功后显式清理。回滚提示会把配置改回原值并重启服务。
- DB 只保存相对安全文件名，PDF 目录整体迁移后卡片仍能通过 `/api/papers/{id}/pdf` 打开；迁移后旧路径不再被写入。相关 API：`GET /api/paths`。

## 项目结构

```text
DailyPaper/
├─ src/dailypaper/
│  ├─ config.py          项目路径、CORS 与常量
│  ├─ paths.py           统一路径配置：环境变量 > runtime/paths.json > 默认值
│  ├─ migration.py       显式迁移：SQLite 在线备份、ORM 校验、PDF 复制校验与切换
│  ├─ db.py              SQLAlchemy ORM 模型、引擎与会话
│  ├─ store.py           状态读取、每日推荐快照、评分/收藏/设置服务
│  ├─ recommend.py       可解释的 TF-IDF 内容推荐算法
│  ├─ content.py         内容校验与 ORM 同步
│  ├─ api.py             FastAPI 应用与路由（仅 API）
│  ├─ ai.py              按需摘要翻译（多 provider 适配器、错误分类）
│  ├─ aiproviders.py     本地 provider 配置：CRUD、旧 Key 迁移、掩码、URL 校验
│  ├─ pdf.py             开放获取 PDF/全文查找
│  ├─ pdfstore.py        本地 PDF 下载、校验、原子落盘与元数据
│  ├─ collector/         公开文献采集：providers/normalize/http/state/scheduler/service
│  └─ cli.py             `dailypaper` 命令入口（含 collect、migrate）
├─ config/
│  └─ collector.json     公开采集配置：检索词、期刊清单、窗口、定时
├─ frontend/
│  ├─ src/
│  │  ├─ App.vue         根布局与 RouterView 拼装
│  │  ├─ main.ts         应用、Pinia、Router 启动入口
│  │  ├─ pages/          路由页面（薄层，只负责组合组件与生命周期）
│  │  ├─ components/     复用 UI：AppTabs、ToastHost、PaperCard、FavoriteTools、PdfViewer、ArchiveControls
│  │  ├─ stores/         Pinia 状态：app/content/recommendation/archive/preferences/favorites/reading/settings/collector/pdf/ui
│  │  ├─ services/       HTTP 与各领域 API 操作函数
│  │  ├─ domain/         类型化纯逻辑：格式化、排序、搜索、提示词、签名
│  │  ├─ router/         vue-router 路由与页面映射
│  │  ├─ composables/    组合式函数（文档标题）
│  │  ├─ types/          API 数据模型
│  │  ├─ env.d.ts        Vite 环境类型
│  │  └─ styles.css      与旧界面一致的样式
│  ├─ package.json
│  ├─ package-lock.json
│  ├─ tsconfig.json
│  ├─ vite.config.ts
│  └─ index.html
├─ content/
│  ├─ papers.json        公开内容源
│  ├─ ledger.md          追踪台账
│  └─ reports/           每日报告 Markdown
├─ docs/                 架构与内容格式说明
├─ scripts/              Windows 启停包装
├─ tests/                单元与 API 测试
├─ pyproject.toml
├─ uv.lock
└─ start.cmd
```

## 数据与隐私

- **不要提交 `runtime/`、`.venv/`、`node_modules/`、`dist/`、日志、数据库或备份**：它们已被 `.gitignore` 排除。
- `runtime/radar.db` 包含读者评分、收藏、笔记、摘要译文，以及通过设置页写入的各 provider API Key；`runtime/pdfs/` 保存本机下载的开放获取 PDF，`runtime/paths.json` 保存自定义路径，同样属于私有数据。
- 本地 PDF 只来自 http(s) 开放获取链接，下载前校验响应类型与 `%PDF-` 文件头；数据库只保存相对安全文件名，不保存机器绝对路径。
- API Key 只保存在本地 SQLite 的 `ai_providers` 表（旧 `app_settings` 条目仅用于兼容镜像），通过设置页输入；接口只返回尾号掩码，不写入源码、内容 JSON 或日志。旧单 Key 会自动迁移为默认 provider。
- 翻译是显式点击触发的按需操作，不会预先批量上传摘要。
- `content/papers.json` 只包含公开论文元数据、摘要、方法/贡献与资源链接，不含读者评分或密钥。
- 迁移数据库/PDF 位置请使用 `dailypaper migrate`（见上文），或把备份放到 `runtime/radar.db`；同步内容不会删除评分、收藏、译文或每日推荐。

## 内容更新

1. 编辑 `content/papers.json`，追加新 run、论文和候选池内容；保留已有历史。
2. 可选：把当天报告写入 `content/reports/YYYY-MM-DD.md`。
3. 运行：

```powershell
uv run dailypaper build
```

`build` 只校验内容并同步后端数据库，不再生成或写入前端文件。前端通过 API 获取更新后的内容。

内容字段与校验规则见 [docs/content.md](docs/content.md)。

## 测试

```powershell
uv sync --locked
uv run python -m unittest discover -s tests -v

cd frontend
npm run typecheck
npm run build
```

Python 测试使用临时数据库，不读写 `runtime/radar.db`，不需要 API Key，也不会访问外网。

## 架构说明

模块边界、ORM 数据模型、每日推荐算法、Vue 组件与 API 路由见 [docs/architecture.md](docs/architecture.md)。

后续开发必须遵守的 UI 保护基线、组件粒度、交互不变量和文档维护规则见 [AGENTS.md](AGENTS.md)。
