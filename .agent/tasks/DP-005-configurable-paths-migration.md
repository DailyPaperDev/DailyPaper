---
id: DP-005
title: 支持配置数据库位置、论文下载位置与迁移
status: done
owner: workbuddy
branch: task/DP-005-configurable-paths-migration
claimed_at: 2026-12-18
completed_at: 2026-12-18
priority: P1
area: backend/config storage migration
created: 2026-12-18
dependencies: []
---

# DP-005 支持配置数据库位置、论文下载位置与迁移

## 目标

允许用户把 DailyPaper 的 SQLite 数据库和论文下载目录放到自定义位置，并提供安全、可验证、可回滚的迁移流程，避免把读者数据或 PDF 继续绑定在仓库的 `runtime/` 目录下。

## 当前基线

- `src/dailypaper/config.py` 中 `DEFAULT_DB_PATH = RUNTIME_DIR / "radar.db"`，默认数据库固定在仓库的 `runtime/radar.db`。
- `src/dailypaper/cli.py` 已有全局 `--db` 参数，后端/存储层多数函数接收 `db_path`；但启动脚本、设置页和普通 `serve` 默认路径尚未形成统一的配置入口。
- 目前还没有本地 PDF 下载目录；DP-003 计划先使用 `runtime/pdfs/`，本任务负责把它变成可配置位置。
- `runtime/` 已被 `.gitignore` 排除，数据库、PDF 和日志都属于本地私有数据，不能进入版本控制。
- 当前没有面向用户的数据库/下载目录迁移命令。

## 建议范围

1. 统一路径配置入口（建议优先级：环境变量 > 本地配置文件 > 默认值）：
   - 数据库位置：`DAILYPAPER_DB_PATH` 或等价配置项。
   - PDF 下载位置：`DAILYPAPER_PDF_DIR` 或等价配置项。
   - 本地配置文件放在仓库外或 `runtime/` 等被忽略位置，不把个人绝对路径提交到仓库。
2. 后端所有 DB 访问继续通过 `db_path` 注入，不在模块内直接拼接全局默认路径；`serve`、`build`、`status`、`hints`、`collect` 等命令使用同一套路径解析逻辑。
3. 启动脚本支持读取同一配置；设置页至少展示当前数据库路径和下载目录，并提示需要重启或迁移才能改变路径（是否允许在页面直接切换路径待确认）。
4. 下载目录内只保存 PDF 文件；数据库记录相对于下载根目录的安全文件名/键，不记录机器相关的绝对路径，便于整体迁移目录。
5. 新增迁移命令（例如 `uv run dailypaper migrate --db-to ... --pdf-to ...`）：
   - 数据库迁移优先使用 SQLite 一致性备份或停服后安全复制，保留原文件备份并验证 schema/关键表计数。
   - PDF 目录迁移支持复制后校验，再原子切换；目标冲突、磁盘不足、文件缺失或中断时保留原数据并明确报错。
   - 迁移必须显式执行，不在修改路径配置时静默移动文件；执行前输出源/目标路径和影响范围，执行后给出验证结果与回滚提示。
6. 迁移后 `serve` 使用新数据库，论文卡片仍能打开迁移后的 PDF；旧路径不再被写入或依赖。
7. 补充迁移、配置优先级、缺失文件、冲突/回滚、WAL 数据库的测试，以及 `README.md`、`docs/architecture.md` 的路径/命令说明。

## 验收标准

- [ ] 可以通过环境变量或本地配置把数据库放到任意合法目录，重启后后端读写该数据库且保留全部读者数据。
- [ ] 可以通过同一套配置把 PDF 下载目录改到自定义位置；DB 中不依赖绝对路径，移动目录后 PDF 仍可打开。
- [ ] 未显式迁移时，仅修改配置不会偷偷移动或删除旧数据库/PDF；启动时会明确提示当前使用的路径。
- [ ] 迁移命令在服务停止时执行成功，输出源/目标、文件数量、数据库校验结果；重复执行不会覆盖已有目标。
- [ ] 迁移失败或中断不会损坏原数据库和原 PDF；存在可执行的恢复/回滚方式。
- [ ] 迁移后的数据库能通过 `uv run python -m unittest discover -s tests -v`，原有评分、收藏、笔记、译文、每日推荐快照保持不变。
- [ ] 配置路径不会进入 Git，非 ASCII 路径不作为仓库文件名；所有文档中的默认路径和示例准确。
- [ ] `uv run dailypaper build` 仍只校验并同步内容，不因为路径配置而改写或移动读者数据。

## 待确认

- 数据库/下载目录是否允许在设置页直接修改，还是只通过配置文件、环境变量和 CLI 指定。
- 迁移后是否保留旧文件备份、保留多久，以及是否提供 `--purge-old` 显式清理开关。
- 是否支持跨磁盘迁移（复制 + 校验 + 切换），以及同磁盘迁移是否优先原子重命名。
- PDF 下载功能（DP-003）尚未实现时，本任务可以先完成数据库路径部分，再在 DP-003 后补齐 PDF 目录迁移。

## 实现与验证结果（2026-12-18）

- 新增 `src/dailypaper/paths.py`：统一解析入口，`--db` 显式参数 > `DAILYPAPER_DB_PATH`/`DAILYPAPER_PDF_DIR` > `runtime/paths.json`（可用 `DAILYPAPER_PATHS_CONFIG` 改位置）> 默认 `runtime/radar.db` / `runtime/pdfs/`；`write_config` 原子写配置。`db.db_path_from(None)`、`cli._db_path`、`pdfstore.pdf_dir()`、`store.get_state()["db"]["path"]` 全部委托给它；`start.ps1` 读取同一配置并打印实际数据库路径。
- 新增 `src/dailypaper/migration.py` 与 `dailypaper migrate --db-to/--pdf-to/--purge-old`：先 `plan()` 打印源/目标与影响范围；数据库用 `sqlite3` 在线备份（WAL-safe，显式关闭连接）写到 `.migrating` 临时文件，用 SQLAlchemy `inspect` + ORM 计数校验 9 张关键表，再 `os.replace` 原子切换；PDF 目录复制到 `<target>.migrating`，逐文件校验 `%PDF-` 头与 SHA-256，再原子重命名；全部成功后才写配置并给出回滚提示。目标冲突、源缺失、非 PDF、磁盘/中断失败都清理临时目标并保留源数据。
- 设置页新增“本地数据位置”面板展示数据库、PDF 目录、来源与配置位置（`GET /api/paths`）；新增 `services/paths.ts` 与 `PathsResponse` 类型，未在页面直接写 API URL。
- 验证：67 项 Python 测试全绿（新增 10 项，覆盖配置优先级、非法配置、迁移计划、WAL 数据库计数一致、目标冲突、PDF 复制校验、`--purge-old`、配置写入后应用仍能打开迁移后的 PDF、API 路径端点）；`npm run typecheck`、`npm run build` 通过；真实 CLI 冒烟：`--db <临时> build` + `migrate --db-to ... --pdf-to ...` 成功输出源/目标、9 张表计数、PDF 校验、配置与环境变量优先级警告，冒烟数据已清理，用户 `runtime/paths.json` 未被创建；设置页已在预览面板核对。
- 修复：Windows 上 `sqlite3.Connection` 的 `with` 只提交事务不关闭句柄，导致 `os.replace` 报 WinError 32；改为显式 `close()` 并在校验后 `dispose_engine` 再切换。
- 决策（对应待确认项）：设置页只展示路径，不提供直接修改；默认保留原文件备份，`--purge-old` 显式清理；同盘/跨盘都用复制 + 校验 + 切换（暂存目录放在目标父目录），不做静默重命名；DP-003 已先实现 PDF 下载目录，本任务把它纳入同一配置与迁移。
