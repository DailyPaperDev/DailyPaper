# 内容格式与更新

`content/papers.json` 是 DailyPaper 的公开内容源，`content/reports/YYYY-MM-DD.md` 是每日中文报告，`content/ledger.md` 是跨天追踪台账。它们都不包含读者评分、收藏、笔记、译文或 API Key。

## 顶层字段

```json
{
  "meta": {
    "title": "…",
    "subtitle": "…",
    "description": "…",
    "timezone": "Asia/Shanghai",
    "schedule": "…",
    "updatedAt": "2026-12-18T07:18:00+08:00",
    "latestRun": "2026-12-18"
  },
  "journals": {
    "core": ["Nature Methods", "…"],
    "extended": ["…"],
    "flagship": ["…"]
  },
  "runs": [],
  "papers": [],
  "pool": []
}
```

- `journals.core`、`journals.extended`、`journals.flagship` 构成期刊名单；论文的 `journalGroup` 只能是 `core` 或 `extended`。
- `runs` 每项包含 `date`、`label`、`runAt`、`window{start,end,label}`、`summary`、`conclusion`、`sourcesNote`、`checkedJournals[]`。
- `checkedJournals[].new` 的合计必须等于 `papers` 中该 `runDate` 的论文数。

## 论文对象

`papers[]` 的字段：

| 字段 | 说明 |
| --- | --- |
| `id` | 小写短横线稳定 ID，全库唯一 |
| `shortTitle` | 可选，卡片短标题 |
| `runDate` | 所属每日运行日期，对应 `runs[].date` |
| `published` | 在线发表日期 `YYYY-MM-DD` |
| `journal` | 期刊名称，必须在 `journals` 中 |
| `journalGroup` | `core` 或 `extended` |
| `title` | 论文原题 |
| `doi` | DOI，全库唯一（忽略大小写） |
| `method` | 核心方法中文摘要 |
| `contribution` | 方法学贡献中文摘要 |
| `dataCode` | 数据/代码可用性说明 |
| `availability` | `verified`、`partial` 或 `unverified` |
| `links[]` | `{ "label": "…", "url": "https://…" }` |
| `tags[]` | 非空主题词数组 |
| `abstract` | 可选，英文摘要原文；若提供必须至少 80 字符（与 `pool` 同一规则）。当前 37 篇精编论文均已从公开元数据回填 |
| `collectedDate` | 可选，采集日 `YYYY-MM-DD`；缺省取 `runDate` |

`pool[]` 是额外推荐候选，不属于每日精编计数。它需要 `id`、`shortTitle`、`published`、`journal`、`journalGroup`、`title`、`doi`、`abstract`（至少 80 字符）、`tags`，可选 `sourcePmid`。`pool` 的 `id`/DOI 必须与 `papers` 合并后全库唯一。`pool[]` 建议显式写 `collectedDate`，用于归入对应采集日的推荐池（当前 63 篇候选为 `2026-12-17`）；缺省时退回 `meta.latestRun`。

## 采集与内容更新流程

1. 按主题筛选新论文：优先直接分析基因组/测序序列、变异、序列衍生特征的新算法、软件、流程、基准和方法学资源；排除纯湿实验、普通应用、新闻、更正和预印本。
2. 逐篇核实题名、在线发表日期、DOI、期刊、核心方法、方法学贡献以及数据/代码可用性；未知信息写“未核实”，不要编造链接或公开状态。
3. 把新论文追加到 `content/papers.json` 的 `papers`，把候选追加到 `pool`；不要删除历史，按 `id` 和 DOI 去重。
4. 更新 `meta.latestRun` 与 `meta.updatedAt`；把报告写入 `content/reports/YYYY-MM-DD.md`，并在 `content/ledger.md` 追加记录。
5. 运行：

```powershell
uv run dailypaper build
```

该命令会：

- 校验 JSON 字段、期刊归属、日期、唯一 ID/DOI 与每日计数；
- 用 SQLAlchemy ORM 将内容同步进 `runtime/radar.db`；
- 不写前端文件；Vue 前端在页面轮询或刷新时从 `/api/data` 读取更新内容。

同步不会删除或覆盖读者的 `feedback`、`favorites`、笔记、译文、PDF 缓存或 `daily_recommendations`。

### 自动采集入池（DP-001）

`uv run dailypaper collect --apply`（或设置页“立即采集并入池”）会把公开来源发现的新候选追加到 `pool`：

- 候选必须具备 `id`、`title`、`doi`、`journal`、`journalGroup`、`published`、`abstract`（≥ `minAbstractChars`）、非空 `tags`，并带 `collectedDate`；不满足者被丢弃，不会伪造 method/contribution。
- `journal` 必须在 `journals` 名单中；若使用设置页新勾选的期刊，apply 时会先把该期刊补进 `core`/`extended`，再执行校验。
- `published` 必须不晚于最新 run 日期，否则跳过（`skippedLate`）。
- 按规范化 DOI 与标题对现有 `papers`/`pool`、`runtime/collector-state.json` 及本批次去重，重复运行同一窗口不会重复入池。
- 所有运行文件在 `runtime/`（被忽略）：`collector-state.json`（状态/游标）、`collector-journals.json`（期刊筛选）、`collector/latest.json`（暂存）。

`config/collector.json` 是公开配置（检索词、期刊+ISSN、窗口、每源上限、定时），不含密钥；联系邮箱可用 `DAILYPAPER_COLLECTOR_EMAIL` 环境变量提供。

### 精编论文摘要回填（DP-004）

37 篇精编论文的 `abstract` 来自 OpenAlex 公开元数据：按 DOI 取 `abstract_inverted_index`，按词位重建英文摘要原文，仅做标点空格规范化；不编造、不改写、不由 `method`/`contribution` 拼接。回填只新增 `abstract` 字段，标题、方法、贡献、资源、标签、评分、收藏与每日推荐快照均不变。

- `content.validate` 对 `papers[].abstract` 与 `pool[].abstract` 使用同一阈值（≥ 80 字符）；精编论文缺字段时仍兼容旧内容，但前端会用统一占位显示。
- `sync_from_json` 把 `abstract` 写入 `papers.abstract`（ORM）；已有 `abstract_zh` 译文等读者数据不被覆盖。
- 前端统一卡片顺序为：期刊/日期 → 标题 → 摘要 → 方法 → 贡献 → 资源/标签 → 评分/收藏 → 收藏工具；缺失的方法/贡献显示一致占位，不生成两套卡片布局。

## 隐私红线

不要把以下内容写入 `content/` 或任何受版本控制的文件：

- SQLite 数据库、数据库备份、日志、PID 文件；
- 任何 provider 的 API Key（OpenCode Go / OpenAI / Anthropic / Gemini 等）、其他 token、密码、`.env`；
- 读者评分、收藏、笔记、翻译缓存；
- 个人邮箱、本机用户名路径或其他非公开信息。

默认运行时数据库在 `runtime/radar.db`（可由 `DAILYPAPER_DB_PATH` 或 `runtime/paths.json` 改到别处），`runtime/` 由 `.gitignore` 排除；PDF 目录与路径配置同理，均不进入版本控制。发布前建议运行仓库检查：

```powershell
git status --short
git ls-files | Select-String -Pattern '\.(db|sqlite|log|env)$'
```
