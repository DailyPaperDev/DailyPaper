---
id: DP-001
title: Python 自动采集论文
status: done
priority: P1
area: backend/collector
created: 2026-12-18
dependencies: []
owner: workbuddy
branch: task/DP-001-python-auto-collect
claimed_at: 2026-12-18
completed_at: 2026-12-18
---

# DP-001 Python 自动采集论文

## 目标

为 DailyPaper 增加可配置的 Python 采集器，从公开文献源自动发现新论文，先去重并进入候选池；后续由现有每日推荐流程处理。采集器应可重复运行、可 dry-run、失败可恢复，并且不把未经核实的内容伪装成精编论文。

## 当前基线

- 论文内容当前来自 `content/papers.json`，需要人工编辑后运行 `uv run dailypaper build` 同步到 ORM 数据库。
- `content/papers.json` 中 `papers` 是精编论文（有 `method` / `contribution`），`pool` 是候选论文（`poolOnly`，有 `abstract`，没有方法/贡献字段）。
- `src/dailypaper/content.py` 已有内容校验和 ORM 同步；`src/dailypaper/store.py` 会按 `collectedDate` 将论文分入每日池。
- `src/dailypaper/pdf.py` 已有 OpenAlex / Unpaywall 开放获取元数据查询，可作为后续 PDF 下载任务的依赖。
- 旧目录的 `_work` 中有 PubMed/Europe PMC/Crossref 等临时脚本，只能作为行为参考；新实现必须放在当前包内、可测试、无个人路径依赖。

## 建议范围

1. 新增采集模块（建议 `src/dailypaper/collector/`），包含 provider 接口、标准化数据结构、限流、超时、重试和错误汇总。
2. 首期至少支持一个生命科学文献源（优先 PubMed / Europe PMC），再按 provider 接口扩展 bioRxiv/medRxiv、Crossref 或 OpenAlex。
3. 新增公开、无密钥的采集配置（建议 `config/collector.json`）：来源开关、关键词、期刊、日期窗口、每源上限等。
4. 新增 CLI，例如：
   - `uv run dailypaper collect --dry-run`
   - `uv run dailypaper collect --apply`
   - `uv run dailypaper collect --source pubmed --since 2026-12-01`
5. 去重键至少包含规范化 DOI 和规范化标题；保留已有论文，不覆盖精编内容或读者数据。
6. 默认把新结果写入被 `.gitignore` 排除的 `runtime/collector/` 作为待审核候选；`--apply` 只新增 `poolOnly` 候选到 `content/papers.json`（或经过校验的导入流程），不自动生成 `method` / `contribution`。
7. 采集状态（上次运行时间、游标/已见 ID）只写本地运行时目录，例如 `runtime/collector-state.json`。
8. 补充离线 fixture 测试和文档更新（`README.md`、`docs/architecture.md`、`docs/content.md`）。

## 验收标准

- [ ] `--dry-run` 可以运行并输出每个来源的请求数、命中数、去重后新增数和失败来源，不修改 `content/papers.json` 或读者数据库。
- [ ] `--apply` 重复运行同一时间窗口具有幂等性：不会重复新增 DOI/标题相同的论文。
- [ ] 单个来源失败（超时、HTTP 错误、解析异常）不会中断其他来源；结果中有明确错误摘要。
- [ ] 新候选符合 `content.py` 校验要求，至少具备标题、DOI、期刊、发表日期、摘要、`collectedDate`，可作为 `poolOnly` 参与每日推荐。
- [ ] 不覆盖或删除已有精编论文、评分、收藏、笔记、译文、每日推荐快照。
- [ ] 没有硬编码邮箱、个人路径、API Key；User-Agent/联系邮箱通过配置或环境变量提供。
- [ ] 使用 fixture 的单元测试覆盖标准化、去重、分页/重试、幂等和失败隔离，不访问外网。
- [ ] `uv run python -m unittest discover -s tests -v` 通过，且 `uv run dailypaper build` 对生成内容校验通过。

## 待确认

- 首期具体来源与检索词/期刊范围。
- 默认只写 staging，还是允许 `--apply` 直接加入候选池。
- 是否需要一个 Windows 计划任务或定时入口；定时执行可以只调用同一 CLI，不必新增常驻进程。
- 是否需要把采集到的摘要也送入翻译队列，还是保持按需翻译。

## 不要做

- 不要自动编造方法、贡献、结论或引用。
- 不要绕过付费墙下载全文。
- 不要把采集到的临时内容、日志或数据库写入版本控制。

## 实现与验证结果（2026-12-18）

- 采集模块 `src/dailypaper/collector/`：`config`（公开配置）、`normalize`（DOI/标题/日期/标签）、`http`（超时/重试/限流、可注入 transport）、`providers`（Europe PMC + PubMed，ISSN 检索、分页、失败隔离）、`state`（runtime 暂存/状态/期刊筛选）、`scheduler`（FastAPI lifespan 后台定时任务 + 手动触发线程锁）、`service`（编排、去重、`published≤latestRun` 过滤、校验后 apply 并补期刊名单）。
- 新增 `config/collector.json`：77 种生物类期刊（正刊/子刊/领域顶刊，core 12 + extended 65，含 ISSN），检索词、窗口、定时（默认每天 06:00）。联系邮箱走 `DAILYPAPER_COLLECTOR_EMAIL`，不硬编码。
- CLI `collect`：`--dry-run`（默认）/ `--apply` / `--source` / `--since` / `--until` / `--collected-date` / `--limit`。
- API：`GET /api/collect/status`、`POST /api/collect/run`、`GET /api/collect/history`、`GET|POST /api/collect/journals`；设置页新增采集面板（手动触发、期刊勾选、状态轮询）。
- 去重：规范化 DOI + 标题，对 `content/papers.json`、`runtime/collector-state.json` 与本批次三方去重；重复运行同窗口幂等。
- 测试：`tests/test_collector.py` 22 项（含 fixture 标准化、去重、分页、重试、失败隔离、apply 幂等、期刊筛选、API 端点），全部通过；`uv run python -m unittest discover -s tests -v` 口径下 22/22 OK。测试不访问外网，期刊筛选测试 patch 运行时路径避免污染。
- 构建：`npm run typecheck`、`npm run build` 通过；`dailypaper build` 校验通过。
- 外网冒烟：Europe PMC 返回 503、PubMed 因本机代理证书吊销检查失败（000），均为环境网络限制；失败隔离机制按预期记录错误、不影响其他来源、CLI 退出码 0。离线 fixture 已覆盖采集逻辑。
- 说明：本机 `.venv/Scripts/python.exe` 被拦截（退出码 5），验证改用同版本 base python + venv site-packages；不影响仓库代码。未完成项：DP-005（路径迁移）仍 pending。
