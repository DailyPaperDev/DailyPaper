import type { Paper } from "../types/api";

export function buildAiPrompt(paper: Paper): string {
  const content = paper.poolOnly
    ? `摘要：${paper.abstract || paper.method}`
    : `核心方法：${paper.method}\n方法学贡献：${paper.contribution}\n数据与代码：${paper.dataCode}`;
  return [
    "请用中文为下面这篇论文做一份面向基因组学方法研究者的精读解读。",
    `标题：${paper.title}`,
    `期刊与日期：${paper.journal}，${paper.published}；DOI：${paper.doi}`,
    content,
    `主题标签：${(paper.tags || []).join("、")}`,
    "如果我补充了 PDF 或全文，请优先依据原文；在只看到以上内容时要明确区分已知信息与推断，未核实的地方不要编造。",
    "请按以下结构输出：1）要解决的研究问题；2）核心方法与数据流程；3）关键结果与证据强度；4）局限性、假设与适用边界；5）与相邻方法的区别；6）是否值得精读及建议阅读顺序；7）关键术语解释。请提供具体 DOI/论文定位，不要编造实验或引用。",
  ].join("\n");
}
