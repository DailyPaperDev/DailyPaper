---
id: DP-010
title: 采集时间配置与设置页数据目录迁移
status: done
priority: P1
area: frontend/settings/backend/collector/migration
created: 2026-12-19
dependencies:
  - DP-005
  - DP-009
owner: Claude
branch: task/DP-010-schedule-and-data-migration
claimed_at: 2026-12-19
---

# DP-010 采集时间配置与设置页数据目录迁移

## 目标

在精简设置页中允许用户配置多个每日自动采集时间，并允许用户填写新的数据目录、校验后在线迁移数据库、PDF 与本地配置到新目录并切换运行路径。

## 范围

1. 采集配置支持 `schedule.times`（多个 `HH:MM`，北京时间）；兼容旧的 `schedule.hour`；设置页可按需展开时间编辑并保存。
2. 调度器在多个时间点触发、正确去重并计算下次运行时间；`/api/collect/schedule` 提供读取与保存，`/api/collect/status` 同步暴露配置。
3. 新增 `POST /api/paths/migrate` 与 `GET /api/paths/migrate/status`：校验绝对路径、空目录、非嵌套、环境变量覆盖与采集运行状态；后台复制 SQLite、PDF 与本地配置，校验后切换运行中服务的数据库/PDF/配置路径，保留旧目录作为备份，并持续上报阶段与百分比进度。
4. 设置页“本地数据”提供路径编辑与迁移操作，显示校验/迁移错误，迁移完成后刷新路径与 PDF 状态。
5. 更新测试、README、`docs/architecture.md`、`AGENTS.md` 与任务索引。
6. 设置页“论文采集”移除“仅预览”按钮，保留“立即采集”。

## 验收标准

- [x] 可保存一个或多个 `HH:MM` 采集时间并持久化；非法时间、重复、空列表、超过上限被校验拒绝或规范化。
- [x] 调度器按多个时间触发，同一天多次触发不重复；下次运行时间正确。
- [x] 设置页可新增/移除/保存多个采集时间，桌面与 390px 移动布局正常。
- [x] 设置页可输入新数据目录并迁移并显示实时进度条；数据库、PDF、配置复制并校验，旧目录保留；运行中 API 立即切换到新数据。
- [x] 相对路径、空路径、非空目标、嵌套路径、当前目录、环境覆盖、采集中等非法情况被拒绝且原数据不变。
- [x] 后端测试、前端 typecheck/build 与真实浏览器检查通过。
