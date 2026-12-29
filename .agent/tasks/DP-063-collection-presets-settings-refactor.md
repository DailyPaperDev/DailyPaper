---
id: DP-063
title: 期刊与分区预设、arXiv 可读名称及设置页重构
status: done
priority: P1
area: collector/settings
created: 2026-12-29
owner: dwpeng
branch: task/DP-063-journal-presets-settings
claimed_at: 2026-12-29
---

# DP-063 期刊与分区预设、arXiv 可读名称及设置页重构

## 目标

降低期刊与预印本分区选择成本：按读者专业提供可快速应用的预置方案，支持在此基础上逐项调整期刊和分区；将 arXiv 分区展示为直白学科名称；同时重构设置页信息架构，让通用、采集、AI/推荐与数据设置更清晰。

## 当前基线

- 期刊选择器一次性平铺固定 `core`/`extended` 两组共 97 本期刊，缺少面向物理、数学、化学、计算机等专业的预置；期刊库对非生命科学方向覆盖不足。
- arXiv 分区直接显示 `cs.LG`、`q-bio.GN`、`physics.flu-dyn` 等官方缩写 ID，读者难以快速识别。
- bioRxiv 分区显示英文官方名称，中文界面无本地化标签。
- 设置页目录为应用、外观、论文采集、AI、数据、推荐六个平级分区，采集页混放参数、来源、分区、范围、调度与期刊，信息层级较平。

## 范围与验收标准

- 新增按专业组织的内置预设（生命科学、物理学、数学、计算机与 AI、化学、工程、经济与金融等），细分到动物/植物/微生物、力学/电磁与光学/凝聚态/天体物理等方向；应用预设会更新匹配的期刊与 arXiv/bioRxiv 分区选择。
- 期刊与分区选择器增加搜索、专业预设入口、已选摘要和分组折叠，用户可继续逐项勾选/取消某个期刊或分区，变更继续按设置页即时保存规范落盘。
- 扩充内置追踪期刊库并保持配置迁移兼容，使物理、数学、化学、计算机等预设具有可用的期刊覆盖。
- arXiv 155 个分区全部提供中英文直白名称，界面不再以官方缩写作为主显示文本，同时保留官方 ID 作为查询/持久化值；bioRxiv 分区补充中文可读名称。
- 重构设置页目录与卡片层级：将通用外观/启动/项目信息、采集内容与调度执行、推荐与 AI、数据与 PDF 等选项按功能重新分组，保留旧 URL `section` 及 `journals`/`schedule`/`paths`/`provider`/`advanced`/`tech` 兼容。
- 保持引导页复用同一预设/选择器体验，补齐组件、页面、store 与 Rust 配置迁移测试，并同步 README、功能/架构/UI 文档与前后端索引。

## 实现记录

- 新增 `src/domain/collectorPresets.ts`，提供生命科学、物理学、数学、计算机与 AI、化学、工程、经济与金融 7 个方向共 31 组预设，覆盖植物、动物/生态、力学、电磁/光学、凝聚态、天体物理、机器学习、计算机视觉、自然语言处理与机器人等细分方向；支持按可用配置过滤、当前预设识别与手动修改后的自定义状态。
- 新增 `src/domain/collectorCategories.ts`，为 arXiv 8 个大类、155 个分区与 bioRxiv 27 个分区提供中英文直白名称与搜索文本；界面以可读名称为主，官方 ID 继续用于查询、持久化和 `title`。
- 新增 `CollectorPresetPicker.vue` 与 `CollectorSettingsPanel.vue`；重写 `JournalPicker.vue`/`CollectorCategoryPicker.vue`，增加搜索、仅看已选、分组计数、折叠、空态与预设入口，保留 arXiv/bioRxiv 上下限与恢复默认。
- `SettingsPage.vue` 左侧目录按“应用与外观 / 内容与智能 / 数据与存储”三组组织六个分区，采集面板按“采集范围 / 采集执行”分组，保留旧 URL 参数与 DOM ID；`OnboardingPage.vue` 在期刊与分区步骤复用预设并维持显式保存。
- 引导页调整为 5 步：数据目录 → AI 设置 → 采集来源 → 专业预设 → 确认采集范围；移除重复的“选择期刊”步骤，采集流程拆为来源、预设、确认期刊三步，每步保持最少信息。
- 引导确认三步支持期刊与分区多选，已选分区再次点击即可取消；期刊确认页默认聚焦预设已选期刊，支持搜索全部期刊并手动添加，空选择时阻止继续采集并显示错误提示。
- 设置页期刊卡片固定展示已选数与完整期刊库总数（`已选 X / 共 193 本`），分区选择同样支持多选与取消，空选择时阻止“立即采集”。
- 切换专业预设时整体替换期刊与两类分区选择，避免旧预设未覆盖的分区残留；设置页只对非空项立即保存，引导页延迟到确认采集时显式保存。
- 引导第 4 步预设支持跨方向多选、并集去重与再次点击取消，移除卡片背景与头部摘要，仅保留无边框专业方向页签及带期刊/分区数量的预设项，保持扁平简洁。
- 引导第 5 步不再区分核心/扩展期刊；期刊、arXiv 与 bioRxiv 列表统一为相同三列列宽，移除各列表内部滚动容器，改由确认页提供单一滚动条。
- 引导第 4 步改为固定高度的纵向布局：专业方向页签固定在顶部，页面不再因分类预设数量不同而上下移动，仅下方预设网格在内容超出时独立滚动。
- 预设项适当放大并恢复期刊/arXiv/bioRxiv 数量显示；未选预设 hover 使用较浅边框，已选预设 hover 保持选中边框不被覆盖。
- 设置页预设区与引导页对齐：`#collection-preset-settings` 改为无外层卡片的 `.collection-preset-section`（标题 + 共用选择器），移除摘要与“当前预设/已自定义”徽标，页签无边框固定、预设网格限高 `240px` 滚动、预设项放大居中并保留数量与 hover 规则；支持跨方向多选与再次点击取消，按并集去重后对非空项立即保存，手动编辑期刊/分区清空预设选中态，打开设置时高亮与当前选择完全匹配的单一预设。
- `CollectorPresetPicker.vue` 收敛为设置页/引导页共用的多选组件，移除未使用的 `scope`/`multiple`/当前选择 props 及摘要/徽标文案；两页面统一使用 `selectedPresetIds` 与 `apply` 并集回调。
- `config/collector.json` 升级至 v5，期刊由 97 本扩充至 193 本（core 12 / extended 181）并补齐 ISSN；Rust 迁移在 v5 合并缺失刊名与 ISSN，保留用户来源、配置与未知字段。影响因子数据覆盖 193 本，其中 96 本已核验数值、eLife 与新增 96 本为 `null`/`N/A`，新增项统一标记 `source: "unverified"`，不伪造数值。
- 新增/更新前端组件、页面、domain、IF 与 Rust 配置迁移测试，并同步 README、功能/架构/UI 文档、前后端索引与任务索引。

## 验证结果

- 前端：`npm run typecheck`、`npm run build`、`npm test`（83 文件 / 1192 项）、`npm run test:css`（8 文件 / 140 项）、`git diff --check` 均通过。
- Rust：`cargo fmt --all -- --check`、`cargo check --workspace --all-targets --offline`、`cargo clippy --workspace --all-targets --offline -- -D warnings`、`env -u ALL_PROXY -u HTTP_PROXY -u HTTPS_PROXY -u http_proxy -u https_proxy -u all_proxy cargo test --workspace --offline -- --test-threads=1` 均通过；`dailypaper-collector` 共 106 项测试通过，含显式 v4→v5 期刊/ISSN 迁移回归。
- 说明：首次全量 Rust 测试曾在未改动的 `dailypaper-agent` 测试中出现一次瞬时 SQLite `PoolTimedOut`，隔离复跑通过后完整 workspace 复跑全部通过。

## 待确认项

无。
