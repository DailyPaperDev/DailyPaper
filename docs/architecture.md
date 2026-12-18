# DailyPaper 架构

## 总览

DailyPaper 是一个单机应用：FastAPI 提供本地 API 与静态前端，SQLAlchemy ORM 持久化到 SQLite。后端按职责拆分为小型模块，业务逻辑不散落在独立脚本里；命令行入口统一为 `dailypaper`。

```text
content/papers.json
        │  validate + ORM sync
        ▼
  dailypaper.content ──► SQLite (runtime/radar.db)
        │                       ▲
        │ writes frontend shell │ ORM sessions
        ▼                       │
  frontend/index.html      dailypaper.store ◄── dailypaper.recommend
        │                       ▲
        └── served by ── dailypaper.api ── dailypaper.cli / uvicorn
```

## 后端模块

| 模块 | 职责 |
| --- | --- |
| `config.py` | 项目根、`frontend/`、`content/`、`runtime/`、默认数据库路径与 AI 端点常量 |
| `db.py` | SQLAlchemy 2 Declarative ORM 模型、引擎缓存、SQLite 会话、ORM 查询与字典序列化 |
| `store.py` | 应用状态：内容读取、每日推荐快照、评分、收藏、设置、译文与 PDF 缓存 |
| `recommend.py` | 纯计算的 TF-IDF 加权余弦推荐模型与偏好提示 |
| `content.py` | 内容 JSON 校验、ORM upsert 同步、前端外壳生成 |
| `api.py` | FastAPI `create_app`、请求模型、路由、异常处理、首次 seed |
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

1. `content.sync_from_json` 写入论文。每日精编的 `collectedDate` 取 `run_date`；`pool_only` 候选取 `pool_added_at` 的 Asia/Shanghai 日期。
2. `store.get_state` 按 `collectedDate` 生成 `dailyRecommendations`（按日期倒序），每项包含：
   `date`、`poolCount`、`poolIds`、`recommendedIds`、`createdAt`、`completed`。
3. 某日无快照时，前端调用 `POST /api/daily-recommendations/ensure {"date":"YYYY-MM-DD"}`。`store.ensure_daily_recommendation` 只从该日采集池取候选，用 `RecommendationModel` 按当前评分预测分排序，取最多 20 篇写入快照。
4. 快照幂等：已有日期直接返回，不因评分或刷新重算。
5. 前端完成态判断：`recommendedIds` 全部有评分即完成。未完成时只显示“今日推荐”；完成后显示：
   - “今日推荐”：当日快照中的非 1 档论文，按兴趣程度降序；
   - “其他论文 · 按感兴趣程度”：整个论文池中不在快照、且非 1 档的其余论文，按 5→4→未评预测分→3→2→1 排序。

### 推荐算法

`recommend.py` 把标题、标签、期刊、方法与贡献转成带权 TF-IDF 向量；评分中心化权重为 `(rating - 3) / 2`，以加权余弦相似度给候选打分。匹配指数 `round(50 + 50*tanh(14*score))` 是展示分数，不是概率。没有正向信号时每日快照退回收录顺序。

## 前端

- `frontend/assets/app.js`：原生 JS 单页应用；状态包含 `dailyDate`、`showHidden`、`expandedAbstracts` 等。没有前端构建步骤。
- `frontend/assets/style.css`：浅色、单列、内容优先的样式；390px 移动端无横向溢出。
- `frontend/index.html`：由 `dailypaper build` 生成的外壳；`api.py` 对 `/` 和 `/{date}/` 返回同一外壳，前端再按路由/查询参数渲染。
- 推荐页只有 `daily-date-select` 日期下拉；没有“换一批”、批次下拉或排序下拉。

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

## 安全与仓库边界

- `runtime/`、`*.db`、`*.log`、`.venv/`、`__pycache__/` 与 `.env*` 均在 `.gitignore` 中。
- `content/papers.json` 是公开内容；读者评分、收藏、笔记、译文、API Key 只在本地 SQLite。
- 设置接口不回传明文 Key；日志不写 Key；翻译只由显式点击触发。
