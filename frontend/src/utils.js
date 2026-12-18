export const RATE_BUTTON_LABELS = { 1: "不感兴趣", 2: "较少关注", 3: "一般", 4: "感兴趣", 5: "很感兴趣" };
export const AVAILABILITY = { verified: "已公开核实", partial: "部分公开", unverified: "未核实" };

const HTML_ESCAPES = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" };

export function esc(value) {
  return String(value ?? "").replace(/[&<>"']/g, (ch) => HTML_ESCAPES[ch]);
}

function escapeRegExp(value) {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

export function normalize(value) {
  return String(value ?? "").normalize("NFKC").toLowerCase();
}

export function parseQuery(raw) {
  const tokens = [];
  const pattern = /"([^"]+)"|“([^”]+)”|(\S+)/g;
  let match;
  while ((match = pattern.exec(String(raw || ""))) !== null) {
    const token = (match[1] || match[2] || match[3] || "").trim();
    if (token) tokens.push(token);
  }
  return tokens;
}

export function highlightText(text, tokens) {
  const source = String(text ?? "");
  const active = [...new Set(tokens.map((token) => token.trim()).filter(Boolean))]
    .sort((a, b) => b.length - a.length);
  if (!active.length) return esc(source);
  const pattern = new RegExp("(" + active.map(escapeRegExp).join("|") + ")", "gi");
  return source.split(pattern)
    .map((part, index) => index % 2 === 1 ? `<mark>${esc(part)}</mark>` : esc(part))
    .join("");
}

export function shortTitleOf(paper) {
  if (paper.shortTitle) return paper.shortTitle;
  return paper.title.length > 32 ? `${paper.title.slice(0, 30)}…` : paper.title;
}

export function allJournals(data) {
  const groups = data?.journals || {};
  return [...new Set([...(groups.core || []), ...(groups.extended || []), ...(groups.flagship || [])])];
}

export function paperText(paper) {
  return normalize([
    paper.title,
    paper.journal,
    paper.journalGroup === "core" ? "核心期刊" : "扩展期刊",
    paper.doi,
    `https://doi.org/${paper.doi}`,
    paper.published,
    paper.runDate,
    paper.method,
    paper.contribution,
    paper.dataCode,
    (paper.tags || []).join(" "),
    (paper.links || []).map((link) => `${link.label} ${link.url}`).join(" "),
    AVAILABILITY[paper.availability] || "",
  ].join(" "));
}

export function matchesQuery(paper, tokens) {
  if (!tokens.length) return true;
  const haystack = paperText(paper);
  return tokens.every((token) => haystack.includes(normalize(token)));
}

export function runForDate(data, date) {
  return data.runs.find((run) => run.date === date) || data.runs[0];
}

export function runRecordCount(run) {
  return (run?.checkedJournals || []).reduce((sum, item) => sum + Number(item.records || 0), 0);
}

export function fmtDateTime(value) {
  return String(value || "").slice(0, 16).replace("T", " ");
}

export function compareCurated(a, b) {
  return b.runDate.localeCompare(a.runDate) || a._order - b._order;
}

export function interestTier(paper, state) {
  const rating = Number(state.data.feedback.ratings[paper.id] || 0);
  if (rating >= 1 && rating <= 5) return rating;
  return 3.5;
}

export function compareInterest(a, b, state) {
  const tierA = interestTier(a, state);
  const tierB = interestTier(b, state);
  if (tierA !== tierB) return tierB - tierA;
  if (tierA === 3.5 && state.data.recommendation.hasSignal) {
    const scoreA = state.data.recommendation.scores[a.id]?.score || 0;
    const scoreB = state.data.recommendation.scores[b.id]?.score || 0;
    const diff = scoreB - scoreA;
    if (Math.abs(diff) > 1e-12) return diff;
  }
  return compareCurated(a, b);
}

export function sortByInterest(scopePapers, state) {
  const hasSignal = state.data.recommendation.hasSignal;
  return scopePapers
    .map((paper, index) => ({ ...paper, _order: index }))
    .sort((a, b) => {
      const tierA = interestTier(a, state);
      const tierB = interestTier(b, state);
      if (tierA !== tierB) return tierB - tierA;
      if (tierA === 3.5 && hasSignal) {
        const scoreA = state.data.recommendation.scores[a.id]?.score || 0;
        const scoreB = state.data.recommendation.scores[b.id]?.score || 0;
        const diff = scoreB - scoreA;
        if (Math.abs(diff) > 1e-12) return diff;
      }
      return a._order - b._order;
    });
}

export function sortedAndFiltered(basePapers, tokens, state) {
  const list = basePapers
    .map((paper, index) => ({ ...paper, _order: index }))
    .filter((paper) => matchesQuery(paper, tokens))
    .filter((paper) => state.journal === "all" || paper.journal === state.journal)
    .filter((paper) => state.availability === "all" || paper.availability === state.availability);

  if (state.sort === "interest") return list.sort((a, b) => compareInterest(a, b, state));
  if (state.sort === "curated") return list.sort(compareCurated);
  if (state.sort === "published") {
    return list.sort((a, b) => b.published.localeCompare(a.published) || a._order - b._order);
  }
  return list.sort((a, b) => a.journal.localeCompare(b.journal, "en") || compareCurated(a, b));
}

export function computeFit(paper, currentRating, state) {
  const rec = state.data.recommendation;
  const info = rec.scores[paper.id];
  if (!rec.hasSignal || currentRating || !info || !info.signal || info.tone === "neutral") return null;
  const nameOf = (id) => {
    const target = state.data.papers.find((item) => item.id === id);
    return target ? shortTitleOf(target) : "已评论文";
  };
  const labels = state.data.feedback.ratingsLabels || {};
  let reason = "";
  if (info.tone === "positive" && info.topPositive) {
    const source = info.topPositive;
    reason = `因为你将《${nameOf(source.paperId)}》评为“${labels[String(source.rating)] || ""}”（${source.rating} 档）`;
  } else if (info.tone === "negative" && info.topNegative) {
    const source = info.topNegative;
    reason = `因为你将《${nameOf(source.paperId)}》评为“${labels[String(source.rating)] || ""}”（${source.rating} 档），相似主题被下调`;
  } else {
    return null;
  }
  return { tone: info.tone, match: info.match, reason };
}

export function buildAiPrompt(paper) {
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

export function contentSignature(data) {
  return [
    data.meta?.latestRun || "",
    data.meta?.updatedAt || "",
    data.meta?.lastSyncAt || "",
    data.runs?.length || 0,
    data.papers?.length || 0,
    data.feedback?.updatedAt || "",
    (data.dailyRecommendations || []).map((record) => (
      `${record.date}:${record.recommendedIds === null ? "-" : record.recommendedIds.length}:${record.completed ? 1 : 0}`
    )).join(","),
    data.favorites?.length || 0,
    (data.favorites || []).reduce((total, item) => total + (item.note || "").length, 0),
  ].join("|");
}
