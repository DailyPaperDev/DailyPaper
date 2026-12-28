# 本地数据管理与迁移

全部数据由 `src-tauri/crates/dailypaper-storage/` 管理，默认数据目录见 [README.md](../../README.md) 与 [data.md](../architecture/data.md)。

## 显式数据目录迁移

- [首次引导](onboarding-settings.md)仅允许切换空库。设置页调用 `migrate_data_dir(dataDir)` 启动后台迁移，通过 `get_path_migration_status` 轮询阶段、百分比与结果。迁移期间禁止触发采集。
- 新目录与当前目录不能相同或互相包含。目标尚未创建时也会检查最近的可解析父目录，避免 Windows 扩展路径和普通路径混用时漏判子目录。
- 迁移步骤：校验源/目标路径与环境变量覆盖；对 SQLite 使用 `VACUUM INTO` 生成一致快照；校验表计数；递归复制 `pdfs/`（含 `pdfs/library/`，按文件校验 SHA-1）；复制 Agent `agent/`（活动 JSONL、zstd 分段与 artifacts）；复制可迁移的本地配置（采集配置/状态/期刊选择/`paths.json`）；在目标暂存目录安装并最终更新数据库/PDF/数据目录热切换与位置指针。失败时保留原数据目录/原库并清理目标暂存，源目录保持不动。`pdf-index/`、`agent-citations/` 与 `fulltext-cache/` 是可重建缓存，不随迁移复制。
- 已有用户数据不允许通过“切换空目录”隐式移动，必须显式迁移；迁移前建议退出应用。

## 私有文件与环境

- 数据目录内私有 JSON/文本通过受控相对路径原子写入；拒绝绝对路径、`..`、反斜杠与符号链接读取；POSIX 权限 0600/0700。
- 环境变量：`DAILYPAPER_DATA_DIR`、`DAILYPAPER_DB_PATH`、`DAILYPAPER_PDF_DIR`、`DAILYPAPER_PATHS_CONFIG`、`DAILYPAPER_COLLECTOR_CONFIG`、`DAILYPAPER_COLLECTOR_EMAIL`。存在 `DAILYPAPER_DB_PATH`/`DAILYPAPER_PDF_DIR` 覆盖时拒绝空库切换/在线迁移。
- 不提交或外泄数据库、PDF、日志、缓存与 API Key；测试仅用临时数据库与合成数据，不读取 `runtime/`。
