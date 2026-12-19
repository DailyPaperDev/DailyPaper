---
id: DP-018
title: 清洗摘要中的 HTML/JATS 标记与实体
status: in_progress
priority: P1
area: collector/normalize/paper-reading
created: 2026-12-19
owner: lead
branch: task/DP-018-abstract-html-cleanup
claimed_at: 2026-12-19
---

# DP-018 清洗摘要中的 HTML/JATS 标记与实体

## 目标

摘要提取结果必须是可直接阅读的纯文本（英文和中文译文都不能带 HTML/JATS 标签或遗留实体），并保留下标/上标文字、段落边界和科学比较符。

## 当前基线

- Europe PMC 返回的 `abstractText` 可含 JATS 内联/结构标记，例如第一篇文章 `<sup>1-3</sup>`、第二篇文章 `<h4>Background</h4>`；采集器目前只调用 `clean_text()` 折叠空白，标签被原样写入 `papers.abstract`。
- 摘要翻译会把未清洗的英文摘要复制到 `papers.abstract_zh`，导致中文译文里也出现 `<sup>` / `<h4>`；运行库现有 18 篇中有 2 篇受影响（`pool-b22ca557abe9`、`pool-0e918a1a9130`）。
- `require_abstract` 只在空白折叠后检查最小长度，没有执行标记清洗。

## 验收标准

- [ ] `collector/normalize.py` 新增保守的 HTML/JATS→纯文本清洗：解码实体、移除真实 HTML/JATS 标签；块级标签（`<h4>`/`<p>`/`<br>` 等）转为词边界避免粘连，内联标签（`<sup>`/`<i>` 等）保留文本不额外插入空格；不误删 `FPs + FNs`、`p < 0.05` 或 `x<y and z>w` 这类正文比较符。
- [ ] 摘要校验/采集（`require_abstract` → `make_paper`）在最小长度校验前使用清洗后的摘要；Europe PMC 与 PubMed 路径均覆盖；翻译源摘要与中文译文均可显示为干净文本。
- [ ] 启动时对已入库摘要执行幂等修复：同时清洗 `Paper.abstract` 与 `Paper.abstract_zh`；仅在文本确实变化时写回，不改译文时间戳、评分、收藏、PDF 或 AI 内容。
- [ ] 增加离线测试：`<sup>`/`<h4>`/`<i>`、`&nbsp;`/`&lt;`/`&amp;` 实体、块级间距、比较符保留、仅标签/过短摘要校验、provider 采集结果不含标签、旧摘要双字段清洗与幂等性。
- [ ] 更新受影响文档/任务记录与索引；运行完整后端测试（Windows 125 项基线 + 新增用例）与前端 typecheck/build，重启服务并在真实浏览器确认第一篇文章的摘要不再显示 `<sup>` 等标签（含中文译文）。

## 待确认

- 无。用户明确要求修复摘要提取中残留 HTML 的问题；允许在清洗后保留标签内文本（如引用编号 `1-3` 与 `Background` 标题词）。

## 实现与验证记录

待完成后补充。
