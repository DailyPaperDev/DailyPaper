# DailyPaper 架构

## 总览

DailyPaper 是前后端分离的单机应用：

- **后端** `src/dailypaper`：FastAPI 提供 `/api/*`，SQLAlchemy 2 ORM 持久化到 SQLite；不托管 HTML 或前端资源。
- **前端** `frontend`：Vue 3 + TypeScript + Pinia + Vue Router + Vite；开发时 Vite 将 `/api` 代理到后端，生产构建输出静态 `dist/`。
- **内容** `content/papers.json`：公开内容源，由 `dailypaper build` 校验并同步到 ORM 数据库。
- **运行时** `runtime/radar.db`：私有读者数据，被 `.gitignore` 排除。

```text
content/papers.json
        │  validate + ORM sync (uv run dailypaper build)
        ▼
  dailypaper.content ──► SQLite (runtime/radar.db)
                                ▲
                                │ SQLAlchemy ORM sessions
  Vue 3 + TS + Pinia + Router (frontend) ──HTTP /api──► dailypaper.api ◄── dailypaper.cli
```

## 后端模块

| 模块 | 职责 |
| --- | --- |
| `config.py` | 项目根、`content/`、`runtime/`、默认数据库路径、AI 端点与 CORS 来源 |
| `paths.py` | 统一路径解析：CLI 参数 > 环境变量 > `runtime/paths.json` > 默认值；原子写配置 |
| `db.py` | SQLAlchemy 2 Declarative ORM 模型、引擎缓存、SQLite 会话、ORM 查询与字典序列化 |
| `store.py` | 应用状态：内容读取、每日推荐快照、评分、收藏、设置、译文与 PDF 缓存 |
| `recommend.py` | 纯计算的 TF-IDF 加权余弦推荐模型与偏好提示 |
| `content.py` | 内容 JSON 校验与 ORM upsert 同步 |
| `api.py` | FastAPI `create_app`、请求模型、API 路由、异常处理、首次 seed、CORS |
| `ai.py` | pydantic-ai 按需翻译：OpenAI-compatible / Anthropic / Gemini 适配器、错误分类（key/model/connection/rate），不泄露 Key |
| `aiproviders.py` | 本地 provider 配置：ORM CRUD、旧 `opencode_go_api_key` 迁移、掩码、http(s) URL 校验、默认切换与删除回退、旧行镜像 |
| `pdf.py` | OpenAlex / Unpaywall 的开放获取 PDF 查询 |
| `pdfstore.py` | 本地 PDF 下载服务：URL/重定向安全校验、大小/超时/并发限制、PDF 头校验、临时文件原子替换、`local_pdfs` 元数据与自动下载开关 |
| `collector/` | 公开文献采集：`config`（公开配置）、`normalize`（DOI/标题/日期规范化与去重键）、`http`（超时/重试/限流、可注入 transport）、`providers`（Europe PMC / PubMed）、`state`（runtime 暂存与状态）、`scheduler`（FastAPI 生命周期后台定时任务 + 手动触发）、`service`（编排、去重、校验后 apply） |
| `migration.py` | 显式迁移：SQLite 在线备份（WAL-safe）、ORM schema/计数校验、PDF 复制 + SHA-256 校验、原子切换与回滚提示 |
| `cli.py` | `dailypaper` 命令：`build`、`serve`、`status`、`hints`、`set-feedback`、`clear-feedback`、`collect`、`migrate` |

### 采集数据流

`config/collector.json`（公开检索词、期刊+ISSN、窗口、定时）→ `collector.service` 按来源采集 → `normalize` 标准化并过滤（缺 DOI / 摘要过短 / 期刊不在清单 / `published` 晚于最新 run 均丢弃）→ 按规范化 DOI + 标题对 `content/papers.json`、`runtime/collector-state.json` 与本次批次去重 → 暂存 `runtime/collector/latest.json` → `--apply` 时把选定期刊补进 `journals` 名单后经 `content.validate` 校验，再把 `poolOnly` 候选追加进 `pool`。全过程不写读者数据库；单来源失败隔离并记录在报告 `sources[].error`。

期刊筛选前端存 `runtime/collector-journals.json`（私有）；未配置时采集全部期刊。定时任务由 `create_app` 的 lifespan 启停，默认每天 06:00（Asia/Shanghai），与手动触发共用 `CollectorManager` 的线程锁，同一时刻只跑一个采集。

### 本地开放获取 PDF 数据流

`pdf.lookup_open_access(doi)` → 缓存 `Paper.pdf_url/oa_url/pdf_checked_at` → 若 `pdf_auto_download` 开启，`pdfstore.ensure_download` 以论文 id 为粒度加锁，存在有效本地文件则直接返回；否则校验 URL（http(s)、拒绝凭据与本地/私有地址）后流式下载，经 `LimitedRedirectHandler` 最多 3 次重定向并逐次校验，检查 `Content-Type` 与 `%PDF-` 文件头，限制 30 MB / 12 s，写入 `runtime/pdfs/` 下临时 `.part` 再 `os.replace` 原子落盘，最后 upsert `local_pdfs`。失败只记录可重试的 `failed` 状态，不删除已有文件、不改 OA 否定缓存。

`store.get_state` 通过 `pdfstore.local_pdfs_state` 把仍存在且为 `ready` 的文件以 `localPdfs` 映射返回（无绝对路径），前端 `usePdfStore` 与 `PaperCard` / `FavoriteTools` 据此显示应用内查看器入口；`PdfViewer` 是 `App.vue` 中的覆盖层，由 `ui.pdfViewerId` 控制，不新增路由、不改页签、不触发列表重排。

### 路径配置与迁移

`paths.resolve_db_path(explicit)` / `paths.resolve_pdf_dir()` 是唯一路径入口，优先级为 CLI `--db` > `DAILYPAPER_DB_PATH`/`DAILYPAPER_PDF_DIR` > `runtime/paths.json`（可由 `DAILYPAPER_PATHS_CONFIG` 改位置）> `runtime/radar.db`/`runtime/pdfs/`。`db.db_path_from(None)`、`cli._db_path` 与 `pdfstore.pdf_dir()` 都委托给它；`start.ps1` 读取同一配置并注入环境变量，启动日志打印实际数据库路径。`store.get_state()["db"]["path"]` 也用 `db_path_from` 解析。

修改配置**不会**移动文件。`dailypaper migrate` 先由 `plan()` 输出源/目标与影响范围，再执行：

1. `migrate_db`：`sqlite3` 在线备份到 `<target>.migrating`（显式 `close()` 释放句柄），用 SQLAlchemy `inspect` 校验 9 张关键表存在、用 ORM `select(func.count())` 比对计数（含 WAL 中的读者数据），`dispose_engine` 后 `os.replace` 原子切换；
2. `migrate_pdfs`：复制到 `<target>.migrating` 目录，逐文件校验 `%PDF-` 头与 SHA-256，再原子重命名为目标目录；
3. 全部成功后才由 `paths.write_config` 原子写 `runtime/paths.json`；环境变量存在时给出优先级警告。

目标冲突、源缺失、非 PDF 文件、磁盘/中断失败都会清理临时目标并保留源数据；默认保留原文件作为备份与回滚入口，`--purge-old` 才在验证成功后清理。DB 只存相对文件名，因此 PDF 目录整体迁移后 `/api/papers/{id}/pdf` 仍可打开。`GET /api/paths` 与设置页“本地数据位置”面板展示当前路径、来源和配置位置。

### 数据库访问约束

- 所有数据库访问经 `dailypaper.db` 的 SQLAlchemy 模型与会话完成；业务模块使用 `Session.get`、`session.scalars(select(...))`、`session.add`、`session.delete` 等 ORM 接口。
- 不拼接 SQL 字符串。`content.sync_from_json` 的 upsert 也通过 ORM 实体属性赋值完成。
- SQLite 连接事件只设置 `PRAGMA foreign_keys=ON` 与 `journal_mode=WAL` 这类连接级配置，不参与业务查询。
- 引擎与 sessionmaker 按解析后的数据库路径缓存；`open_session` 上下文管理器负责关闭会话。

### ORM 表

| 表 / 模型 | 内容 |
| --- | --- |
| `meta` / `Meta` | 标题、描述、时间、`latestRun`、`lastSyncAt` 等键值 |
| `journals` / `Journal` | 期刊名称、层级、排序 |
| `runs` / `Run` | 每日运行记录、检索窗口、摘要、结论、核查期刊 JSON |
| `papers` / `Paper` | 论文池（每日精编 + `pool_only` 候选）、方法/贡献、资源、摘要、翻译与 PDF 缓存 |
| `feedback` / `Feedback` | 读者 1–5 档评分及更新时间 |
| `daily_recommendations` / `DailyRecommendation` | 每个采集日一条推荐快照：池大小、目标数、推荐 id 顺序 JSON |
| `favorites` / `Favorite` | 收藏、文件夹、笔记与时间 |
| `ai_providers` / `AiProvider` | 本地 AI provider：名称、类型、Base URL、模型、API Key（仅本地私有）、是否默认、时间 |
| `app_settings` / `AppSetting` | 兼容用的 `opencode_go_api_key` 镜像（与默认 provider 的 Key 同步）；`pdf_auto_download` 开关；旧读者数据保留 |
| `local_pdfs` / `LocalPdf` | 本机开放获取 PDF 元数据：论文 id、哈希文件名（相对路径）、来源 URL、下载时间、大小、状态与失败原因；不存绝对路径 |

没有 `recommendation_batches` / `batch_items` 新表：批次制已被每日推荐替代，旧数据库里的历史表会被 ORM 忽略，不影响运行。

## 每日推荐数据流

1. `content.sync_from_json` 写入论文。每日精编的 `collectedDate` 取 `run_date`；`pool_only` 候选取 `pool_added_at` 的 Asia/Shanghai 日期（同步时由 `pool[].collectedDate` 写入）。
2. `store.get_state` 按 `collectedDate` 生成 `dailyRecommendations`（按日期倒序），每项包含：
   `date`、`poolCount`、`poolIds`、`recommendedIds`、`createdAt`、`completed`。
3. 某日无快照时，前端调用 `POST /api/daily-recommendations/ensure {"date":"YYYY-MM-DD"}`。`store.ensure_daily_recommendation` 只从该日采集池取候选，用 `RecommendationModel` 按当前评分预测分排序，取最多 20 篇写入快照。
4. 快照幂等：已有日期直接返回，不因评分或刷新重算。
5. 前端完成态判断：`recommendedIds` 全部有评分即完成。未完成时只显示“今日推荐”；完成后显示：
   - “今日推荐”：当日快照中的非 1 档论文，按兴趣程度降序；
   - “其他论文 · 按感兴趣程度”：整个论文池中不在快照、且非 1 档的其余论文，按 5→4→未评预测分→3→2→1 排序。

### 推荐算法

`recommend.py` 把标题、标签、期刊、方法与贡献转成带权 TF-IDF 向量；评分中心化权重为 `(rating - 3) / 2`，以加权余弦相似度给候选打分。匹配指数 `round(50 + 50*tanh(14*score))` 是展示分数，不是概率。没有正向信号时每日快照退回收录顺序。

## 前端模块

前端使用 **Vue 3 + TypeScript + Pinia + Vue Router + Vite**。按职责分层：`pages` 负责页面级组合、页面内状态展示和路由生命周期；`components` 只保留可复用且有独立职责的较大 UI 单元；状态在 `stores`，关键操作在 `services`，纯逻辑在 `domain`。不把页面专属的标题、空状态、统计块、按钮等拆成大量微组件。

| 路径 | 职责 |
| --- | --- |
| `src/main.ts` | 创建 Vue 应用，安装 Pinia、Router 并挂载 `#app` |
| `src/App.vue` | 启动初始化、加载/错误状态、`AppTabs` + `router-view` + `PdfViewer` 覆盖层拼装 |
| `src/pages/RecommendPage.vue` | `/recommend`：组合推荐头部、推荐分组、空状态 |
| `src/pages/FavoritesPage.vue` | `/favorites`：收藏夹列表、空状态、导出 |
| `src/pages/DailyArchivePage.vue` | `/daily/:date?`：归档筛选、摘要与列表 |
| `src/pages/PreferencesPage.vue` | `/preferences`：偏好面板 |
| `src/pages/SettingsPage.vue` | `/settings`：AI provider、自动采集、开放获取 PDF、本地数据位置面板 |
| `src/router/index.ts` | 路由表、旧日期路径重定向、当前页面记录 |
| `src/stores/app.ts` | 应用启动、初始化、轮询检查更新 |
| `src/stores/content.ts` | API 内容、论文索引、每日记录、评分上下文 |
| `src/stores/recommendation.ts` | 每日推荐日期、ensure、完成态分组、冻结推荐顺序 |
| `src/stores/archive.ts` | 归档筛选条件、排序快照、期刊选项 |
| `src/stores/preferences.ts` | 评分、清空评分、隐藏切换、评分完成态转换 |
| `src/stores/favorites.ts` | 收藏、笔记、PDF、提示词、Markdown 导出 |
| `src/stores/reading.ts` | 统一字段（abstract/method/contribution）展开状态、摘要中英文切换、按需翻译；`fieldKey(paperId, field)` 为稳定缓存键 |
| `src/stores/settings.ts` | AI provider 列表/增删改/切换默认/测试连接，兼容旧单 Key 保存与清除 |
| `src/stores/collector.ts` | 采集状态、手动触发、期刊勾选与保存、运行轮询 |
| `src/stores/pdf.ts` | PDF 自动下载开关/目录、手动下载与重试、本地 PDF 查询、查看器打开 |
| `src/stores/ui.ts` | toast、隐藏开关、当前页面名、PDF 查看器覆盖层状态 |
| `src/services/*.ts` | `fetch` 与各领域 API 操作函数（daily/feedback/favorites/settings/translation/content/collector/aiproviders/pdf/paths） |
| `src/domain/*.ts` | 类型化纯逻辑：format/ranking/prompt/signature/dom/constants |
| `src/types/api.ts` | API 数据模型 TypeScript 类型 |
| `src/components/layout/` | `AppTabs`（页签导航）、`ToastHost`（全局提示） |
| `src/components/paper/` | `PaperCard`（完整论文卡片：元信息、方法/贡献或摘要、资源、评分、收藏、PDF 入口）、`FavoriteTools`（PDF、解读提示词、笔记）、`PdfViewer`（应用内 PDF 覆盖层：返回/新窗口/下载/失败提示） |
| `src/components/archive/` | `ArchiveControls`（搜索、日期、范围、期刊、排序） |
| `src/composables/useDocumentTitle.ts` | 基于路由和 Pinia 状态的文档标题 |
| `src/styles.css` | 与原界面一致的浅色内容优先样式（390px 移动端） |

路由：

| 路径 | 页面 |
| --- | --- |
| `/` | 重定向 `/recommend` |
| `/recommend` | 每日推荐 |
| `/favorites` | 收藏夹 |
| `/daily/:date?` | 日报归档（可选日期） |
| `/preferences` | 偏好 |
| `/settings` | 设置 |
| `/YYYY-MM-DD/` | 兼容旧链接，重定向到 `/daily/YYYY-MM-DD` |

### 界面保持与不跳动

- Vue 模板沿用原界面的类名与 ID（如 `recommend-view`、`recommend-title`、`daily-date-select`、`paper-list`、`paper-entry`、`rate-btn` 等），并复用原 `styles.css`，视觉与交互保持不变。
- `useRecommendationStore().recommendOrder` 保存完成态下“今日推荐/其他论文”的冻结顺序；`useArchiveStore().dailyOrderIds` 保存日报归档的冻结顺序。评分时只更新 Pinia 中的响应式评分数据，不重新排序当前列表。
- 未完成态使用 `recommendedIds` 的固定顺序；完成、切日、进入页面、筛选条件变化或检查更新时才重建排序快照。
- 1 档默认隐藏，`偏好 → 显示` 可展开；偏好页清除评分需二次确认。
- `PaperCard.vue` 是推荐/收藏/归档共用的唯一卡片：统一顺序为期刊与日期 → 标题 → 摘要 → 方法 → 贡献 → 资源/标签 → 评分/收藏 → 收藏工具。精编与候选论文不再走两套模板；缺失字段显示一致占位，长文本由 `reading` store 按 `fieldKey` 统一展开/收起，不改变排序与滚动位置。

## API 摘要

| 方法 | 路径 | 说明 |
| --- | --- | --- |
| GET | `/api/health` | 服务与数据库健康 |
| GET | `/api/data` | 完整状态：meta、journals、runs、papers、feedback、recommendation、dailyRecommendations、favorites 等 |
| POST | `/api/daily-recommendations/ensure` | 生成或读取某日每日推荐 |
| POST | `/api/feedback` | 单篇评分/取消 |
| POST | `/api/feedback/bulk` | 批量恢复/合并评分 |
| POST | `/api/feedback/reset` | 清空评分 |
| POST | `/api/favorites` | 收藏/移出收藏 |
| POST | `/api/favorites/note` | 保存笔记 |
| POST | `/api/favorites/pdf` | 查询并缓存开放获取 PDF/全文，按开关自动下载本地 PDF |
| GET | `/api/paths` | 当前数据库/PDF 路径、来源、配置文件位置与迁移提示 |
| GET / POST | `/api/pdf/settings` | 读取/保存自动下载开关与当前下载目录 |
| POST | `/api/papers/{id}/pdf/download` | 手动下载或重试本地 PDF；失败返回 502 且不写否定缓存 |
| GET / HEAD | `/api/papers/{id}/pdf` | inline 返回本地 PDF（HEAD 用于查看器探测）；缺失 404、路径越界 400、非 PDF 415 |
| GET / POST | `/api/ai/settings` | 兼容旧接口：读取掩码/配置或清除 Key（作用于默认 provider） |
| GET | `/api/ai/providers` | provider 列表（仅掩码，不含明文 Key）与默认 id |
| POST | `/api/ai/providers` | 新增 provider |
| PATCH | `/api/ai/providers/{id}` | 编辑 provider（名称/类型/Base URL/模型/Key/默认） |
| DELETE | `/api/ai/providers/{id}` | 删除 provider（默认被删时自动回退） |
| POST | `/api/ai/providers/{id}/default` | 切换默认 provider |
| POST | `/api/ai/providers/{id}/test` | 测试连接（不改变默认 provider） |
| POST | `/api/translate` | 点击“中文”后按当前 provider 按需翻译并缓存；接受 `{paperId, field:"abstract"}`，仅支持 `abstract`，不再与 `poolOnly` 绑定 |
| GET | `/api/preferences/export` | 导出评分 JSON |
| GET | `/api/collect/status` | 采集器状态：启用/运行中/定时小时/上次与下次运行、上次报告 |
| POST | `/api/collect/run` | 手动触发采集（`{apply, source}`）；运行中返回 409 |
| GET | `/api/collect/history` | 采集运行历史 |
| GET / POST | `/api/collect/journals` | 读取/保存采集期刊筛选（私有 `runtime/`） |

后端不提供 `/`、HTML 或静态资源路由。Vite 开发服务器默认 `http://127.0.0.1:5173/`，`server.proxy` 把 `/api` 代理到 `VITE_API_PROXY_TARGET`（默认 `http://127.0.0.1:8765`）。

## 运行与配置

- 后端：`uv run dailypaper serve`（API-only），默认监听 `127.0.0.1:8765`。
- 前端：`cd frontend && npm run dev`，默认监听 `127.0.0.1:5173`。
- 生产构建：`cd frontend && npm run build` → `frontend/dist`；由静态服务器托管，API 通过 `VITE_API_BASE_URL` 或同源反向代理访问。
- CORS：后端允许本地 Vite 来源（5173/4173），可用 `DAILYPAPER_CORS_ORIGINS` 覆盖。
- 路径：`DAILYPAPER_DB_PATH`、`DAILYPAPER_PDF_DIR`、`DAILYPAPER_PATHS_CONFIG` 与 `runtime/paths.json`；`start.ps1` 读取同一配置，设置页显示当前值，改动需 `dailypaper migrate` 显式执行并重启。
- `start.cmd` / `scripts/start.ps1` 启动两个进程并打开前端；`scripts/stop.ps1` 停止两者。

## 安全与仓库边界

- `runtime/`、`*.db`、`*.log`、`.venv/`、`node_modules/`、`dist/`、`__pycache__/` 与 `.env*` 均在 `.gitignore` 中。
- `content/papers.json` 是公开内容；读者评分、收藏、笔记、译文、API Key 只在本地 SQLite。
- provider 与设置接口不回传明文 Key（仅尾号掩码）；日志不写 Key 或 Authorization 头；翻译只由显式点击触发。
- Base URL 仅允许 http(s) 且必须带主机，字段有长度上限；错误按 Key/连接/模型/限流分类，不回显底层响应。
- 本地 PDF 下载只接受 http(s) 开放获取 URL，拒绝凭据 URL、本地/私有地址与不安全重定向；限制大小、超时与重定向次数，校验 PDF 文件头后原子落盘；文件名由论文 id 哈希生成，接口不接收文件路径，避免路径穿越。
