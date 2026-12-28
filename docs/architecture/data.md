# 数据架构

SQLite 数据库是论文与读者状态的唯一运行时来源，由 `dailypaper-storage` 管理；所有二进制文件、JSONL 对话、私有配置与缓存位于本地数据目录。前端与业务逻辑不直接访问数据库或文件系统，统一经 storage API 与 `dailypaper-api` IPC。

## 分层文档

| 文档 | 范围 |
| --- | --- |
| [sqlite.md](data/sqlite.md) | 增量 migrations、各数据域表结构、读模型与持久化职责 |
| [directories.md](data/directories.md) | 数据目录解析优先级、位置指针、Windows 路径与运行时目录布局 |
| [migration.md](data/migration.md) | 在线数据目录迁移、空库切换、暂存原子安装与缓存复制边界 |
| [security.md](data/security.md) | 私有文件权限/路径校验、密钥脱敏、数据目录与隐私边界 |

## 跨层约束

- 数据库结构只做向后兼容的增量 migrations，不重建或删除既有用户数据；迁移失败保持原库/原目标。
- 运行期支持通过共享 `Arc<RwLock<StorageState>>` 热切换数据库与数据目录，业务层通过 `Storage` 句柄访问。
- 实时数据与可重建缓存分离：`radar.db`、`pdfs/`、`agent/` 随迁移复制；`pdf-index/`、`agent-citations/`、`fulltext-cache/` 按需重建。
- 业务功能的数据读写说明位于对应 [功能文档](../README.md) 与 [后端分层文档](backend.md)。
