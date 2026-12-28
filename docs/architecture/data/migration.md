# 数据目录迁移与缓存策略

## 迁移流程

- 显式在线迁移由 storage `migrate_data_dir*` 执行：`VACUUM INTO` 生成数据库快照、表计数校验、递归复制并校验 `pdfs/`（含 `pdfs/library/`）、复制 Agent `agent/`（JSONL 与 artifacts）和私有配置，先写同父级暂存目录，成功后原子安装并清理失败残留。
- 迁移前由 `dailypaper-storage::validate_data_dir_migration` 校验源目录与目标目录的位置关系及资源覆盖；校验通过前不创建目标目录。失败保持原数据目录与目标不变。
- 设置页迁移需连续两次确认；迁移中采集被拒绝；完成后更新 `<OS app-data>/data-location.json` 与运行时路径。
- 空库首次引导目录切换只允许当前库无用户数据且无环境变量路径覆盖；拒绝非空目标、非目录或已有数据库/PDF 的目标。

## 缓存与复制边界

- 永久数据：`radar.db`、`pdfs/`（含 Library 附件）、`agent/`、私有配置/状态文件随迁移复制。
- 可重建缓存：`pdf-index/`、`agent-citations/`、`fulltext-cache/` 不复制，迁移后按需重建；`collector-state.json`、`collector-journals.json`、`collector-arxiv-categories.json`、`collector-biorxiv-categories.json` 等采集私有文件随配置迁移。
- 迁移与备份实现位于 `dailypaper-storage/src/migration.rs`、`fs_util.rs`、`private_files.rs`；IPC 位于 `dailypaper-api` 的 paths/onboarding 模块。

