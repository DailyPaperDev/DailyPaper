# 前端分层：数据目录与迁移界面

覆盖设置页数据分区、引导页目录步骤、`domain/format.ts` 的 `formatDataDir` 与 `services/system.ts` 的系统目录选择器；数据层规则见 [数据架构](../data.md) 与 [data-management.md](../../features/data-management.md)。

- 设置页与引导页不提供手动路径输入：只读显示当前目录 + “选择文件夹”按钮，经 `@tauri-apps/plugin-dialog` 的 `open({ directory: true })` 选择绝对路径。
- 设置页每次进入数据分区重新调用 `get_local_paths`；读取/迁移期间离开则忽略过期响应，避免旧结果覆盖新状态。目录显示统一经 `formatDataDir` 简化 Windows 盘符与 UNC 路径，但 IPC 仍传原始路径。
- 迁移前连续两次 `ConfirmDialog`（目标路径与备份说明、不可逆确认），任一取消不修改状态；迁移中禁用重复触发并显示进度，完成后用后端返回目录更新路径。
- 引导页目录步骤仅在空库允许切换，选目录后立即显示已选择的数据目录；取消系统选择器保留上次选择，“撤销选择”恢复当前目录。
- 数据迁移的校验、快照、复制与缓存排除在后端与数据架构实现，前端不自行复制文件。
- 测试入口：`tests/pages/settings.test.ts`、`tests/pages/onboarding.test.ts`、`tests/unit/domain/format.test.ts` 与 `tests/unit/stores/onboarding.test.ts`。
