import type { Favorite, Paper } from "../types/api";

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

export function buildFavoritesMarkdown(
  favorites: Favorite[],
  paperById: (paperId: string) => Paper | null,
  ratings: Record<string, number>,
  labels: Record<string, string>,
): string {
  const lines = [
    "# 论文收藏夹 · 待精读",
    "",
    `导出时间：${new Date().toLocaleString("zh-CN", { hour12: false })}`,
    "",
  ];
  favorites.forEach((favorite, index) => {
    const paper = paperById(favorite.paperId);
    if (!paper) return;
    const rating = ratings[paper.id];
    lines.push(`## ${index + 1}. ${paper.title}`, "");
    lines.push(`- 期刊：${paper.journal}｜在线发表：${paper.published}`);
    lines.push(`- DOI：[${paper.doi}](https://doi.org/${paper.doi})`);
    lines.push(`- 评分：${rating ? `${labels[String(rating)] || ""}（${rating} 档）` : "未评"}`);
    if (paper.tags?.length) lines.push(`- 主题：${paper.tags.join("、")}`);
    if (paper.poolOnly) {
      lines.push("", "### 摘要", "", paper.abstract || paper.method);
    } else {
      lines.push("", "### 核心方法", "", paper.method);
      lines.push("", "### 方法学贡献", "", paper.contribution);
      lines.push("", "### 数据与代码", "", paper.dataCode);
    }
    if (paper.links?.length) {
      lines.push("", "### 公开资源", "");
      paper.links.forEach((link) => lines.push(`- [${link.label}](${link.url})`));
    }
    lines.push("", "### 待读笔记 / AI 解读", "", favorite.note?.trim() || "（尚无笔记）");
    if (paper.pdfUrl) lines.push("", `PDF：${paper.pdfUrl}`);
    else if (paper.oaUrl) lines.push("", `开放获取全文：${paper.oaUrl}`);
    lines.push("", "---", "");
  });
  return lines.join("\n");
}
