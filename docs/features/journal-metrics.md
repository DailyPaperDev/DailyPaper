# 期刊影响因子（2026 JCR release）

## 口径与数据

DailyPaper 的“2026 IF”指 2026 年发布的 JCR 最新影响因子，数据年份为 **2025 Journal Impact Factor（JIF）**（`JOURNAL_IMPACT_FACTOR_META.jifYear = 2025`、`releaseYear = 2026`），核验日期为 2026-12-28。该数值仅作期刊参考，不参与推荐评分、排序或隐藏。

数据位于 `src/domain/journalImpactFactors.ts` 的 `JOURNAL_IMPACT_FACTORS`，覆盖 `config/collector.json` 的全部 **97 本追踪期刊**（core 12 本 + extended 85 本）。每条记录含 `value`、`source`，eLife 还带 `note`。`journalImpactFactorFor(name)` 对刊名做 NFKC、去首尾/折叠空白、忽略大小写与前导 `The` 的匹配；未知期刊（包括 bioRxiv 等预印本）返回 `null`，界面不显示 IF。`formatJournalImpactFactor` 固定输出一位小数，无值的已知期刊返回 `N/A`。

- **eLife**：AILatest 的 2026 数据包返回 `if: null`（JCR N/A，ESCI 索引），未提供可核验的 2025 JIF。因此 `value` 为 `null`，界面显示 `IF N/A`；不使用旧的 2023 值（7.7），也不推测数值。
- **2026-12-28 新增的 20 本**（来自用户提供的 `journal(1).txt`，全部追加到 `journals.extended`）：Plant Phenomics、Artificial Intelligence in Agriculture、Computers and Electronics in Agriculture、Remote Sensing、Information Processing in Agriculture、The Plant Phenome Journal、Plant Methods、Journal of Experimental Botany、Frontiers in Plant Science、Biosystems Engineering、Precision Agriculture、Smart Agricultural Technology、Sensors、Journal of Field Robotics、Robotics and Autonomous Systems、Robotics、IEEE Robotics and Automation Letters、ISPRS Journal of Photogrammetry and Remote Sensing、IEEE Transactions on Robotics、The International Journal of Robotics Research。

## 数据来源与核验

- **AILatest Journal 公开 Skill search**（`POST https://journal.ailatest.org/api/skill/search`，匿名配额 20 次/日）：按刊名/ISSN 匹配，采纳 `metrics.if_year == 2025` 且 `jcr.release_year == 2026` 的 `metrics.if`。覆盖 60 条（59 个数值 + eLife 的 null）。`The International Journal of Robotics Research` 用 AILatest 期刊详情页确认 **7.7**（ISSN 0278-3649 / 1741-3176）；`The Plant Phenome Journal` 确认 ISSN 2578-2703、**4.3**。
- **Agents365-ai/journal-if 的 `journals_if.csv`**（<https://github.com/Agents365-ai/journal-if>）：用于 AILatest 搜索未返回的其余 37 条；仅取 `year == 2025` 的记录，不取 legacy eLife 行。两来源重叠的期刊数值全部一致，无冲突。
- 两个来源都是第三方公开汇总；正式引用 IF 前仍应在 Clarivate JCR 官方数据库核对。`source` 按条目记录来源；界面 tooltip 标注“2026 年影响因子：…（2025 JIF · JCR 2026 发布）”。

## 界面展示

- `PaperCard` 的期刊名后显示 `.entry-impact-factor`：如 `IF 56.1`，tooltip 说明 2026 年影响因子/2025 JIF/JCR 2026 发布；eLife 显示 `IF N/A` 并给出无可核验 JIF 的提示；bioRxiv/未知期刊不显示徽标。
- `JournalPicker`（设置页与首次引导复用）在每本期刊名后显示同样的 `IF …` 小标；结构上使用独立的 `<small class="collector-journal-if">`，不改变原有刊名文本。
- 新刊加入后，设置页期刊列表可勾选；`collector-journals.json` 已有的显式选择保持不变，没有保存过选择的安装默认全选全部可用期刊。

## 配置迁移

`config/collector.json` 当前为 `version: 4`（v4 补齐 arXiv/bioRxiv 来源与默认分区，不改期刊/ISSN 数据）。v3 迁移把 `journals.extended` 追加 20 本，并在 `journalIssns` 追加它们的 ISSN（同一期刊的 print/electronic ISSN 均列入，供 Europe PMC 分批查询与 ISSN→刊名匹配）。`config_store.rs` 的 `CURRENT_CONFIG_VERSION = 4` 保留 v2→v3 的期刊/ISSN 合并逻辑，再补齐 v4 的 arXiv/bioRxiv 来源与默认分区；用户已有的 `keywords`、`sources`、计划时间、已有期刊及未知字段均保留。旧 `version < 2` 的 bioRxiv 来源补齐逻辑保留。

## 验证

- `tests/unit/journal-impact-factors.test.ts`：精确 97 个键与 `collector.json` 一致；96 个正数、eLife 为 null/N/A；验证 Nature 56.1、新增 Plant Phenomics 8.2、Sensors 4.0、IJRR 7.7、The Plant Phenome Journal 4.3；bioRxiv 返回 null。
- `dailypaper-collector::tests::config_store::upgrades_v2_user_config_with_new_tracked_journals_and_issn`：v2 配置升级至当前 v4 时补齐刊名、ISSN 与 arXiv/bioRxiv 来源/默认分区并保留用户设置。
