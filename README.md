# DailyPaper

DailyPaper 是一个本地运行的每日论文推荐与阅读跟踪应用，面向基因组序列分析、计算生物学方法学论文。它把“每天采集论文 → 当天形成推荐 → 评完后查看全部非不感兴趣论文”组织成一条完整的每日工作流。

## 功能

- **每日推荐**：按采集日划分论文池，从当天采集池按当前偏好预测分选最多 20 篇并保存快照。
- **按天查看**：通过日期下拉切换 2026-12-16、2026-12-17、2026-12-18 等采集日；缺少快照的日期首次查看时自动生成。
- **完成态自动展开**：当天推荐全部评分后，自动显示“今日推荐”和“其他论文 · 按感兴趣程度”；两组不重复，合起来覆盖全部非“不感兴趣”论文。
- **偏好与隐藏**：1–5 档评分、1 档隐藏、可临时显示隐藏论文；评分后当前卡片原地更新，不重排、不跳动。
- **收藏夹与阅读工具**：收藏、笔记、开放获取 PDF/全文查找、AI 解读提示词、Markdown 导出。
- **按需摘要翻译**：只有点击“中文”才把当前摘要发给 OpenCode Go；未点击不翻译，译文缓存到本地 SQLite。
- **内容与读者数据分离**：`content/papers.json` 是可公开的编辑内容；`runtime/radar.db` 是本地私有的读者数据库，不进入版本控制。

## 技术栈

- Python 3.12，使用 **uv** 管理环境与依赖（`pyproject.toml`、`uv.lock`、`.python-version`）
- **FastAPI** + Uvicorn
- **SQLAlchemy 2 ORM** + SQLite
- pydantic-ai / OpenAI Responses（按需翻译）
- 原生 HTML / CSS / JavaScript（无前端框架）

## 快速开始

```powershell
uv sync
uv run dailypaper build
uv run dailypaper serve --open
```

Windows 也可以双击根目录的 `start.cmd`，或在 PowerShell 中运行：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/start.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/stop.ps1
```

服务地址：`http://127.0.0.1:8765/`。首次运行会创建 `runtime/radar.db` 并从 `content/papers.json` 导入内容；不会预翻译摘要，也不会写入任何 API Key。

### CLI

```text
uv run dailypaper build                 校验内容、同步 ORM 数据库并生成前端外壳
uv run dailypaper serve [--open]        启动本地 FastAPI 服务
uv run dailypaper status                查看论文、每日推荐、评分和收藏摘要
uv run dailypaper hints                 输出偏好提示（供下一次采集使用）
uv run dailypaper set-feedback ID 4     设置一篇论文的 1–5 档评分
uv run dailypaper clear-feedback        清空评分（仅供本地调试）
```

## 项目结构

```text
DailyPaper/
├─ src/dailypaper/
│  ├─ config.py          项目路径与常量
│  ├─ db.py              SQLAlchemy ORM 模型、引擎与会话
│  ├─ store.py           状态读取、每日推荐快照、评分/收藏/设置服务
│  ├─ recommend.py       可解释的 TF-IDF 内容推荐算法
│  ├─ content.py         内容校验、ORM 同步与前端外壳生成
│  ├─ api.py             FastAPI 应用与路由
│  ├─ ai.py              按需摘要翻译
│  ├─ pdf.py             开放获取 PDF/全文查找
│  └─ cli.py             `dailypaper` 命令入口
├─ frontend/
│  ├─ index.html         生成的页面外壳（由 build 写入）
│  └─ assets/            app.js、style.css、favicon.svg
├─ content/
│  ├─ papers.json        公开内容源：论文、期刊、运行记录、候选池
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

- **不要提交 `runtime/`、`.venv/`、日志、数据库或备份**：它们已被 `.gitignore` 排除。`runtime/radar.db` 包含读者评分、收藏、笔记、摘要译文，以及通过设置页写入的 OpenCode Go API Key。
- API Key 只保存在本地 SQLite 的 `app_settings` 表，通过设置页输入；接口只返回尾号掩码，不写入源码、内容 JSON 或日志。
- 翻译是显式点击触发的按需操作，不会预先批量上传摘要。
- `content/papers.json` 只包含公开论文元数据、摘要、方法/贡献与资源链接，不含读者评分或密钥。
- 需要迁移旧数据库时，把备份放到 `runtime/radar.db` 即可；同步内容不会删除评分、收藏、译文或每日推荐。

## 内容更新

1. 编辑 `content/papers.json`，追加新 run、论文和候选池内容；保留已有历史。
2. 可选：把当天报告写入 `content/reports/YYYY-MM-DD.md`。
3. 运行：

```powershell
uv run dailypaper build
```

`build` 会校验字段与计数、用 ORM 同步 SQLite，并重写 `frontend/index.html` 与日期外壳。读者数据不会被清空。

内容字段与校验规则见 [docs/content.md](docs/content.md)。

## 测试

```powershell
uv sync
uv run python -m unittest discover -s tests -v
```

测试使用临时数据库，不读写 `runtime/radar.db`，不需要 API Key，也不会访问外网。

## 架构说明

模块边界、ORM 数据模型、每日推荐算法与 API 路由见 [docs/architecture.md](docs/architecture.md)。
