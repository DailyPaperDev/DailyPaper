# 数据目录、路径解析与运行时布局

## 数据目录解析

- debug 构建默认数据目录为仓库 `runtime/`；release 默认 `<OS app-data>/data`。运行时初始化创建数据/日志目录并设置私有权限。
- 当前数据目录位置保存在 `<OS app-data>/data-location.json`，启动时恢复；显式切换/迁移后更新该指针。
- Windows 规范化路径可能带 `\\?\` 前缀。位置指针、`paths.json` 与运行时路径保留原格式，常规盘符与 UNC 共享路径仅在界面显示时简化（`domain/format.formatDataDir`）。
- 路径优先级：资源级 CLI/API 覆盖 > 资源环境变量（`DAILYPAPER_DB_PATH` / `DAILYPAPER_PDF_DIR`）> `paths.json`/`DAILYPAPER_PATHS_CONFIG` > 数据目录默认值（`radar.db` / `pdfs/`）。`DAILYPAPER_DATA_DIR` 指定数据目录；没有显式覆盖时沿用保存的位置指针。
- 迁移/空库切换在存在 `DAILYPAPER_DB_PATH` / `DAILYPAPER_PDF_DIR` 或已解析资源覆盖时拒绝执行，并提示先移除环境变量。

## 运行时数据布局

| 路径 | 用途 |
| --- | --- |
| `radar.db`（及临时 SQLite WAL/事务文件） | 全部论文与读者状态、配置、缓存元数据 |
| `pdfs/` | 下载的开放获取 PDF；`pdfs/library/` 保存 Library 上传与自动下载附件 |
| `pdf-index/` | PDF 预解析逐页索引缓存（`<source>/<pdfSha1>/manifest.json`、`pages/`、`markdown/`、`images/`），可重建 |
| `agent/` | Agent 对话 `conversations/`（活动 `<conversationId>.jsonl` 与封存 `<conversationId>.part-NNNNNN.jsonl.zst` 分段）及内容寻址 `artifacts/<conversationId>/` |
| `agent-citations/` | 被引论文按需下载的隔离 PDF 缓存与索引记录，不进入 Library/论文池，可重建 |
| `fulltext-cache/` | `pdf_oxide` 全文 Markdown、图片与校验 meta |
| `config/collector.json` | 采集配置本地副本（首次启动写入默认配置） |
| `config/app.json` | 应用配置中心持久化（general/appearance/collector） |
| `collector-state.json` | 采集运行历史与去重状态 |
| `collector-journals.json` | 期刊选择 |
| `collector-arxiv-categories.json` | arXiv 学科分区选择 |
| `collector-biorxiv-categories.json` | bioRxiv 学科分区选择 |
| `analytics/client.json` | GA4 持久化 `client_id`（用于避免 repeated `first_visit` 误报，仅在启用 Analytics 后生成） |
| `paths.json` | 可选的显式路径配置 |

日志输出到操作系统 app log 目录。迁移时保留原数据目录作为回滚保护。

