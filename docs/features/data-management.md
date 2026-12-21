# 本地数据管理、备份与迁移

全部数据由 `src-tauri/crates/dailypaper-storage/` 管理，默认数据目录见 [README.md](../../README.md) 与 [data.md](../architecture/data.md)。

## 显式数据目录迁移

- 设置页/引导调用 `migrate_data_dir(dataDir)` 启动后台迁移，`get_path_migration_status` 轮询阶段/百分比/结果；迁移期间采集触发被拒绝。
- 迁移步骤：校验源/目标路径与环境变量覆盖；对 SQLite 使用 `VACUUM INTO` 生成一致快照；校验表计数；复制 PDF（按文件校验 SHA-1）；复制可迁移的本地配置（采集配置/状态/期刊选择/`paths.json`）；在目标暂存目录安装并最终更新数据库/PDF/数据目录热切换与位置指针。失败时保留原数据目录/原库并清理目标暂存，源目录作为回滚备份。
- 已有用户数据不允许通过“切换空目录”隐式移动，必须显式迁移；迁移前建议退出应用并备份。

## 旧数据导入

`inspect_legacy_data(sourceDir)` 只读检查旧数据目录并返回表/论文/评分/收藏/标注/PDF 与配置摘要；`import_legacy_data` 将数据库快照、PDF 与本地配置校验后写入目标，使用暂存安装，失败回滚，不覆盖非空目标且不改动/不删除源目录；历史进度通过 `legacy-import-progress` 事件上报。

## 校验型 ZIP 备份与恢复 API

storage crate 提供 `create_backup`、`inspect_backup`、`restore_backup`（CLI/UI 入口可按需接入）：

- 备份包含 WAL 一致数据库快照、递归 PDF 文件与 manifest（文件大小/SHA-256）；生成后校验数据库完整性与必需表。
- 检查备份验证 manifest 与内容；恢复默认拒绝覆盖现有数据，显式覆盖前创建 `.rollback.zip` 回滚备份，失败恢复原目标；支持 dry-run。
- 备份含私有数据库（可能包含 API Key），需保存在受保护位置。

## 私有文件与环境

- 数据目录内私有 JSON/文本通过受控相对路径原子写入；拒绝绝对路径、`..`、反斜杠与符号链接读取；POSIX 权限 0600/0700。
- 环境变量：`DAILYPAPER_DATA_DIR`、`DAILYPAPER_DB_PATH`、`DAILYPAPER_PDF_DIR`、`DAILYPAPER_PATHS_CONFIG`、`DAILYPAPER_COLLECTOR_CONFIG`、`DAILYPAPER_COLLECTOR_EMAIL`。存在 `DAILYPAPER_DB_PATH`/`DAILYPAPER_PDF_DIR` 覆盖时拒绝空库切换/在线迁移。
- 不提交或外泄数据库、PDF、日志、缓存、备份与 API Key；测试仅用临时数据库与合成数据，不读取 `runtime/`。
