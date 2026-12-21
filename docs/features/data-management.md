# 备份、恢复与显式迁移

数据目录布局、路径解析优先级与私有数据约束见 [data.md](../architecture/data.md)。

## Tauri 数据目录启动定位（迁移中）

- Tauri 在 OS app-data 中维护私有 `data-location.json`，保存当前绝对数据目录。首次启动选择 debug `runtime/` 或 release `<app-data>/data`，初始化目录并原子写入位置；后续启动先读该位置，再解析 SQLite/PDF/config 路径。
- 显式 `DAILYPAPER_DATA_DIR` 优先于已保存位置，legacy `paths.json:dataDir` 仅在没有位置记录时作为兼容回退。损坏/不支持版本的位置记录会显式报错，不会静默切换到空数据库。
- 位置记录不复制或迁移数据库/PDF。Tauri 启动时会在该位置初始化 SQLite schema，或对已有数据库运行完整性检查与只增量补表；不会重建/删除表。
- Tauri 在线迁移经由 `dailypaper-api` 的 `get_local_paths`/`migrate_data_dir`/`get_path_migration_status` IPC 与 `dailypaper-storage` 的 `migrate_data_dir_with_progress`：校验目标为空且不与当前目录重叠、无环境变量覆盖，以 `VACUUM INTO` 快照并校验关键表计数、逐文件校验 `%PDF-`/SHA-1 复制 PDF、复制本地配置并写入目标 `paths.json`，在 `<target>.migrating` 暂存后原子安装并切换运行路径；失败保留源目录与回滚说明，成功后 `Storage::swap_to`/`PdfService::set_pdf_dir`/`RuntimePaths`/位置记录/采集配置同步更新。
- 显式旧数据导入的 Tauri IPC 由 `dailypaper-api` 提供：`inspect_legacy_data({ sourceDir })`、`import_legacy_data({ request: { sourceDir, targetDir } })`，导入进度通过 `legacy-import-progress` 事件推送；前端 `services/desktop.ts` 已提供类型化 adapter（UI 尚未接入）。
- 显式旧数据导入由 `dailypaper-storage` 提供：`inspect_legacy_data(sourceDir)` 返回只读摘要（表计数、论文/评分/收藏/标注数量、PDF 文件数与字节、可选配置文件、跳过目录）；`import_legacy_data({sourceDir, targetDir})` 与带进度回调版本将旧目录复制到新的空目录或不存在目录，绝不覆盖非空目标。导入先通过 `VACUUM INTO` 获取 WAL 一致的数据库快照并校验完整性与增量 schema（保留既有数据、新增缺失表），再逐文件验证 `%PDF-` 头并流式复制 PDF（常规 `pdfs/*.pdf` 扁平文件，拒绝符号链接/子目录/非 PDF）与 `config/collector.json`、`collector-journals.json`、`collector-state.json`（合法 JSON 对象），跳过可重建的 `fulltext-cache/` 与 `logs/`，并写入目标 `paths.json`。全部暂存在 `<targetDir>.importing`，校验通过后原子安装；任一步失败清理暂存并保持目标为空/不存在，源目录不被修改。目标必须为空或不存在；已有数据的目录仍需走后续显式迁移/备份恢复流程。

## 本地备份

- Rust `dailypaper-storage` 已提供可独立测试的校验型备份 API：`create_backup(archive, db_path, pdf_dir)`、`inspect_backup(archive)`、`restore_backup(archive, db_path, pdf_dir, overwrite, dry_run)`；当前 Python CLI `dailypaper backup` / `backup-check` / `restore` 仍是用户兼容入口。
- `create_backup` 返回归档/数据库路径、PDF 数量、字节数与 `containsSecrets: true`，不覆盖已存在的归档；只读 `VACUUM INTO` 快照包含未检查点的已提交 WAL 数据，递归包含非符号链接 PDF。
- `inspect_backup` 不修改用户数据：在临时目录解压校验 ZIP 路径安全、重复名、manifest 1 MiB 上限、版本/schemaVersion、条目集合/大小/SHA-256、PDF 数量，以及 SQLite 完整性和当前必需表（兼容旧库缺少新增 `paper_sources` 表）。
- `restore_backup` 默认拒绝覆盖已有数据库或非空 PDF 目录；`overwrite` 时先生成数据库旁的 `.rollback.zip`，再原子切换数据库（含 `-wal`/`-shm`）与 PDF 目录，失败恢复原内容并返回安全错误；目标 PDF 非空但数据库缺失时拒绝生成不完整回滚；`dry_run` 只校验并返回目标信息。

`dailypaper backup --output PATH`：

- 创建包含 SQLite 在线备份快照（包含已提交 WAL 数据，含读者评分、收藏、笔记与 PDF 标注/备注）和本地 PDF 文件的 ZIP。
- 清单 `manifest.json` 记录备份/ schema 格式版本、源数据库路径、PDF 数量、每个文件的相对路径、大小与 SHA-256。
- 归档创建采用临时目录与 fsync（用可写句柄，兼容 Windows），目标已存在时拒绝覆盖；输出私密文件权限（POSIX）。

## 备份检查与恢复

- `dailypaper backup-check ARCHIVE`：在不改动应用数据的前提下校验所有条目、清单一致性、SQLite 完整性与当前版本所需数据表。
- `dailypaper restore ARCHIVE`：
  - 先解压/校验到临时 staging 区域（校验路径安全、文件名不重复、大小与 SHA-256、SQLite 完整性/schema）。
  - 默认拒绝覆盖已有数据；`--dry-run` 只检查不安装；显式 `--overwrite` 前在当前数据库目录生成 `.rollback.zip` 回滚备份。
  - 恢复数据库与 PDF 后同步本地配置/路径状态；失败不破坏原数据。
  - **恢复前必须停止服务**；备份包含私有数据（可能含 API Key），需安全保管，不提交仓库。
- 相关实现：`src/dailypaper/backup.py`。

## 显式 CLI 迁移

`dailypaper migrate --db-to ... --pdf-to ...`：

- 显式迁移数据库与/或 PDF 目录；先计划并校验源/目标、环境变量覆盖情况与影响范围。
- 复制后校验数据库表计数/完整性与文件，再原子切换路径配置；原数据默认保留作为回滚备份；`--purge-old` 为显式危险选项。
- 与首次引导空库路径切换、设置页在线迁移共享相同路径解析与安全原则：
  - 首次引导只允许空库切换（见 [onboarding-settings.md](onboarding-settings.md)）。
  - 设置页迁移会校验并复制数据库/PDF/本地配置，保留旧目录，显示实时进度（见 [onboarding-settings.md](onboarding-settings.md)）。

## 环境变量与配置

- `DAILYPAPER_DATA_DIR` 指定共享数据目录（默认 `runtime/`）；`DAILYPAPER_DB_PATH` / `DAILYPAPER_PDF_DIR` 覆盖单个资源路径。
- `DAILYPAPER_PATHS_CONFIG` 覆盖路径配置文件；`DAILYPAPER_COLLECTOR_CONFIG` 覆盖采集配置；`DAILYPAPER_COLLECTOR_EMAIL` 提供可选联系邮箱。
- 启动脚本读取 `runtime/paths.json` 的 `dataDir`（在未显式设置 `DAILYPAPER_DATA_DIR` 时），并为后端/前端/日志/PID 使用一致数据目录。
- 新增/修改环境变量时需同步更新 `README.md` 与本文件/相关功能文档。

## 相关测试与验证

- `tests/test_backup.py`：备份清单/校验、损坏检测、恢复、拒绝覆盖与回滚备份。
- `tests/test_paths_migration.py`：路径解析优先级、显式数据库/PDF 迁移与校验。
- `tests/test_schedule_and_migration.py`：设置页数据目录迁移校验、复制校验、实时进度与运行中保护。
- Rust `crates/dailypaper-storage/tests/migration.rs` 与 `crates/dailypaper-paths/tests/paths.rs`：迁移暂存/校验/清理、路径配置描述与运行期更新。
