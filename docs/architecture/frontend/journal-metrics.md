# 前端分层：期刊影响因子展示

覆盖 `src/domain/journalImpactFactors.ts`、`PaperCard.vue` 与 `JournalPicker.vue`。数据口径与来源见 [journal-metrics.md](../../features/journal-metrics.md)。

- `journalImpactFactors.ts` 提供 97 本追踪期刊的 2026 IF（2025 JIF）静态映射、来源元数据、规范化查询 `journalImpactFactorFor(name)` 与一位小数格式化 `formatJournalImpactFactor`；未知刊与 bioRxiv 返回 `null`，已知无 JIF 的 eLife 返回 `null` 并显示 `N/A`。
- `PaperCard.vue` 在期刊名后显示 `.entry-impact-factor`；`JournalPicker.vue` 使用独立 `.collector-journal-if` 小标；tooltip 说明“2026 年影响因子（2025 JIF · JCR 2026 发布）”。IF 不参与排序、评分或推荐。
- 数据为前端只读常量，不写入数据库、localStorage 或配置中心；`config/collector.json` 的 97 本期刊清单决定覆盖范围。
- 测试入口：`tests/unit/journal-impact-factors.test.ts` 校验键集合、正数/null、关键期刊数值与未知刊回退；`tests/components/paper-card.test.ts` 与 `journal-picker.test.ts` 校验展示契约。

