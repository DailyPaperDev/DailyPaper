# DailyPaper 架构

## 总览

DailyPaper 是前后端分离的单机应用：

- **后端** `src/dailypaper`：FastAPI 提供 `/api/*`，SQLAlchemy 2 ORM 持久化到 SQLite；不托管 HTML 或前端资源。
- **前端** `frontend`：Vue 3 单文件组件 + Vite；开发时 Vite 将 `/api` 代理到后端，生产构建输出静态 `dist/`。
- **内容** `content/papers.json`：公开内容源，由 `dailypaper build` 校验并同步到 ORM 数据库。
- **运行时** `runtime/radar.db`：私有读者数据，被 `.gitignore` 排除。

```text
content/papers.json
        │  validate + ORM sync (uv run dailypaper build)
        ▼
  dailypaper.content ──► SQLite (runtime/radar.db)
                                ▲
                                │ SQLAlchemy ORM sessions
  Vue 3 + Vite (frontend) ──HTTP /api──► dailypaper.api ◄── dailypaper.cli
```

## 后端模块

| 模块 | 职责 |
| --- | --- |
| `config.py` | 项目根、`content/`、`runtime/`、默认数据库路径、AI 端点与 CORS 来源 |
| `db.py` | SQLAlchemy 2 Declarative ORM 模型、引擎缓存、SQLite 会话、ORM 查询与字典序列化 |
| `store.py` | 应用状态：内容读取、每日推荐快照、评分、收藏、设置、译文与 PDF 缓存 |
| `recommend.py` | 纯计算的 TF-IDF 加权余弦推荐模型与偏好提示 |
| `content.py` | 内容 JSON 校验与 ORM upsert 同步 |
| `api.py` | FastAPI `create_app`、请求模型、API 路由、异常处理、首次 seed、CORS |
| `ai.py` | pydantic-ai / OpenAI Responses 的按需摘要翻译 |
| `pdf.py` | OpenAlex / Unpaywall 的开放获取 PDF 查询 |
| `cli.py` | `dailypaper` 命令：`build`、`serve`、`status`、`hints`、`set-feedback`、`clear-feedback` |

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
| `app_settings` / `AppSetting` | 本地设置；`opencode_go_api_key` 只存于运行时数据库 |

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

| 文件 | 职责 |
| --- | --- |
| `src/main.js` | 创建 Vue 应用并挂载到 `#app` |
| `src/App.vue` | 加载状态/错误状态、五个视图的拼装、文档标题 |
| `src/components/AppTabs.vue` | sticky 五页签导航与收藏数 |
| `src/components/RecommendView.vue` | 每日推荐：日期下拉、未完成态、完成态两组 |
| `src/components/PaperCard.vue` | 论文卡片：元信息、方法/贡献或摘要、资源、评分、收藏、偏好匹配 |
| `src/components/FavoriteTools.vue` | 收藏夹工具：PDF、解读提示词、笔记 |
| `src/components/FavoritesView.vue` | 收藏夹列表、空状态、导出 |
| `src/components/DailyView.vue` | 日报归档：搜索、日期、范围、期刊、排序、摘要列表 |
| `src/components/PreferencesView.vue` | 偏好统计、隐藏显示、清空评分 |
| `src/components/SettingsView.vue` | API Key 配置/清除、检查更新 |
| `src/components/ToastHost.vue` | 全局 toast |
| `src/store.js` | 响应式状态、API 操作、轮询更新、评分/收藏/翻译/设置动作、冻结排序 |
| `src/api.js` | `fetch` 封装，支持 `VITE_API_BASE_URL` |
| `src/utils.js` | 搜索/高亮/排序/匹配/提示词等纯函数 |
| `src/styles.css` | 与原界面一致的浅色内容优先样式（390px 移动端） |

### 界面保持与不跳动

- Vue 模板沿用原界面的类名与 ID（如 `recommend-view`、`recommend-title`、`daily-date-select`、`paper-list`、`paper-entry`、`rate-btn` 等），并复用原 `styles.css`，视觉与交互保持不变。
- `store.recommendOrder` 保存完成态下“今日推荐/其他论文”的冻结顺序；`store.dailyOrderIds` 保存日报归档的冻结顺序。评分时只更新响应式评分数据，不重新排序当前列表。
- 未完成态使用 `recommendedIds` 的固定顺序；完成、切日、切页签、筛选条件变化或检查更新时才重建排序快照。
- 1 档默认隐藏，`偏好 → 显示` 可展开；偏好页清除评分需二次确认。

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
| POST | `/api/favorites/pdf` | 查询并缓存开放获取 PDF/全文 |
| GET / POST | `/api/ai/settings` | 读取掩码/配置或清除 API Key |
| POST | `/api/translate` | 点击“中文”后按需翻译并缓存 |
| GET | `/api/preferences/export` | 导出评分 JSON |

后端不提供 `/`、HTML 或静态资源路由。Vite 开发服务器默认 `http://127.0.0.1:5173/`，`server.proxy` 把 `/api` 代理到 `VITE_API_PROXY_TARGET`（默认 `http://127.0.0.1:8765`）。

## 运行与配置

- 后端：`uv run dailypaper serve`（API-only），默认监听 `127.0.0.1:8765`。
- 前端：`cd frontend && npm run dev`，默认监听 `127.0.0.1:5173`。
- 生产构建：`cd frontend && npm run build` → `frontend/dist`；由静态服务器托管，API 通过 `VITE_API_BASE_URL` 或同源反向代理访问。
- CORS：后端允许本地 Vite 来源（5173/4173），可用 `DAILYPAPER_CORS_ORIGINS` 覆盖。
- `start.cmd` / `scripts/start.ps1` 启动两个进程并打开前端；`scripts/stop.ps1` 停止两者。

## 安全与仓库边界

- `runtime/`、`*.db`、`*.log`、`.venv/`、`node_modules/`、`dist/`、`__pycache__/` 与 `.env*` 均在 `.gitignore` 中。
- `content/papers.json` 是公开内容；读者评分、收藏、笔记、译文、API Key 只在本地 SQLite。
- 设置接口不回传明文 Key；日志不写 Key；翻译只由显式点击触发。
