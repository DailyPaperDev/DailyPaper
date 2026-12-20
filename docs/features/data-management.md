# 备份、恢复与显式迁移

数据目录布局、路径解析优先级与私有数据约束见 [data.md](../architecture/data.md)。

## 本地备份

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
