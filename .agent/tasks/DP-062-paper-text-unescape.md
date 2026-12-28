---
id: DP-062
title: 清洗采集论文文本中的转义字符与实体
status: done
priority: P1
area: collector/normalize
created: 2026-12-28
owner: dwpeng
branch: task/DP-060-062-collector-sources
claimed_at: 2026-12-28
---

# DP-062 清洗采集论文文本中的转义字符与实体

## 目标

采集得到的论文 title、abstract 及其他可读元信息必须直接可用于展示与推荐，不残留反斜杠转义、Unicode 转义、HTML/XML 实体、双重编码标记或 HTML/JATS 标签。

## 当前基线

- `text.rs::clean_text` 原先只折叠空白；`html_to_text` 只解码 7 个命名实体一次，未处理反斜杠/Unicode 转义、多层实体嵌套和 `jats:` 命名空间块级标签。
- `providers/mod.rs::build_candidate_inner` 仅对标题做空白折叠，作者、期刊、关键词与 `extra` 可读字符串没有统一清洗；各来源容易残留 `\n`、`&amp;`、`&#39;`、`&lt;b&gt;` 等内容。
- 需要避免误删 `x < y`、`p < 0.05` 等数学比较符，以及 `\alpha`、`\beta`、`\nabla`、`\frac`、`\theta` 等 LaTeX 命令。

## 范围与验收标准

- `text.rs` 支持反斜杠转义（`\n`/`\r`/`\t`/引号/斜杠/`\uXXXX`/`\u{...}`/`\xXX`）、Unicode 代理对、常见 HTML/XML 命名实体与数字实体、多层实体嵌套，并进行有界解码与空白折叠。
- `html_to_text` 在解码后保守剥离 HTML/JATS 标签，识别 `jats:` 等命名空间及块级边界；`x < y`、`p < 0.05` 与 LaTeX 命令不被破坏。
- `build_candidate_inner` 统一清洗所有来源的标题、摘要、作者、期刊、关键词/标签、来源 ID/ISSN 以及 `extra` 中可读字符串；关键词过滤、去重键和摘要最小长度使用清洗后的文本。
- 补充 `text.rs` 单元测试与 arXiv、bioRxiv、Europe PMC、PubMed 四来源候选回归测试，更新功能、架构、验证文档与任务索引。

## 实现记录

- `src-tauri/crates/dailypaper-collector/src/text.rs`：新增 `decode_layers`、`decode_backslash_escapes`、`decode_unicode_escape`、`decode_entities`、`decode_entities_once`、`decode_entity` 与 `named_entity`；扩展常见命名/数字实体、多层实体和 Unicode 代理对解码，过滤控制字符，并保留常见 LaTeX 命令。
- `html_to_text` 收紧 `is_markup_tag` 识别（要求属性形如 `=`，避免误删 `x < y and z > w`），`is_block_tag` 支持 `jats:p` 等命名空间本地名，块级边界恢复正常。
- `providers/mod.rs::build_candidate_inner` 使用 `html_to_text` 清洗标题、摘要、作者、期刊、关键词和 `extra` 递归字符串；`resolve_journal` 同样使用清洗后的期刊名；来源 ID/ISSN 使用 `clean_text`，其内部会解码转义与实体。
- `tests/text.rs` 新增转义、Unicode、实体、多层编码、标签、比较符与 LaTeX 回归；`tests/providers.rs` 及四来源测试新增最终候选字段与 `extra` 清洗断言；`tests/normalize.rs` 补充摘要转义断言。

## 验证结果

- 前端：`npm run typecheck`、`npm test`（81 文件 / 1165 项）、`npm run test:css`（8 文件 / 139 项）、`npm run build` 通过。
- Rust：`cargo fmt --all -- --check`、`cargo check --workspace --all-targets --offline`、`cargo clippy --workspace --all-targets --offline -- -D warnings`、`cargo test -p dailypaper-collector --tests --offline -- --test-threads=1` 与 `cargo test --workspace --offline -- --test-threads=1` 通过。
- 已合入最新 `origin/main` 并解决文档合并冲突；`git diff --check` 通过，工作位于任务分支 `task/DP-060-062-collector-sources`。

## 待确认项

无。
