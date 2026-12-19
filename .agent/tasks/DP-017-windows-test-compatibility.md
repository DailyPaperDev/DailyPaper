---
id: DP-017
title: 修复 Windows 下 7 项既有测试失败
status: in_progress
priority: P2
area: windows/testing/backup/export
created: 2026-12-19
owner: lead
branch: task/DP-017-windows-test-compatibility
claimed_at: 2026-12-19
---

# DP-017 修复 Windows 下 7 项既有测试失败

## 目标

在 Windows 上运行完整测试套件时通过，且不弱化备份落盘、收藏夹导出和数据库权限的既有语义。

## 当前基线

`uv run python -m unittest discover -s tests` 在 Windows 上 125 项中有 7 项失败（`main` 基线 `f894725` 已同样复现，与 DP-016 无关）：

1. `tests/test_backup.py` 的 5 个用例在 `backup.py:102` 的 `os.fsync(handle.fileno())` 报 `OSError: [Errno 9] Bad file descriptor`；该处用 `staged_archive.open("rb")` 只读句柄，而 Windows 的 `os.fsync` 需要可写句柄。
2. `tests/test_page_data.py::test_favorites_page_preferences_and_slim_mutations` 在导出收藏夹时，`page_data.py:817` 先调用 Unix 专用的 `%-m`/`%-d` 日期格式抛 `ValueError: Invalid format string`；紧接着的跨平台格式化 try 块无法执行。
3. `tests/test_bootstrap.py::test_api_starts_with_fresh_schema_and_stable_empty_state` 无条件断言新数据库权限 `0o600`；`db.py` 只在 `os.name == "posix"` 时 chmod，Windows 默认模式是 `0o666`（438），该断言是 POSIX 专属语义。

## 验收标准

- [ ] `backup.create_backup` 用可写句柄完成 `fsync`，Windows 备份创建/校验/恢复测试通过；仍保留原子发布、失败不改原数据与现有归档校验。
- [ ] 收藏夹 Markdown 导出时间格式跨平台可用（`%Y/%m/%d %H:%M:%S`），不再存在 Windows 会抛异常的代码路径。
- [ ] 数据库 `0600` 断言仅在 POSIX 平台执行（与 `db.py` 的平台条件一致），Windows 仍覆盖新建数据库和轻量空状态断言。
- [ ] 修复后 Windows 完整测试套件通过；同步更新 `docs/workflows/verification.md` 的平台说明、任务记录与索引，运行 `git diff --check`。

## 实现与验证记录

待完成后补充。
