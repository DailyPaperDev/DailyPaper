import type {
  ArchiveSort,
  FitDimension,
  FitInfo,
  Paper,
  RankingContext,
  RecommendationInfo,
} from "../types/api";
import { matchesQuery } from "./format";

type OrderedPaper = Paper & { _order: number };

export function compareCurated(a: Paper & { _order?: number }, b: Paper & { _order?: number }): number {
  return b.runDate.localeCompare(a.runDate) || (a._order ?? 0) - (b._order ?? 0);
}

export function interestTier(paper: Paper, context: RankingContext): number {
  const rating = Number(context.ratings[paper.id] || 0);
  if (rating >= 1 && rating <= 5) return rating;
  return 3.5;
}

export function compareInterest(
  a: Paper & { _order?: number },
  b: Paper & { _order?: number },
  context: RankingContext,
): number {
  const tierA = interestTier(a, context);
  const tierB = interestTier(b, context);
  if (tierA !== tierB) return tierB - tierA;
  if (tierA === 3.5 && context.recommendation.hasSignal) {
    const scoreA = context.recommendation.scores[a.id]?.score || 0;
    const scoreB = context.recommendation.scores[b.id]?.score || 0;
    const diff = scoreB - scoreA;
    if (Math.abs(diff) > 1e-12) return diff;
  }
  return compareCurated(a, b);
}

export function sortByInterest(scopePapers: Paper[], context: RankingContext): Paper[] {
  const list: OrderedPaper[] = scopePapers.map((paper, index) => ({ ...paper, _order: index }));
  return list.sort((a, b) => {
    const tierA = interestTier(a, context);
    const tierB = interestTier(b, context);
    if (tierA !== tierB) return tierB - tierA;
    if (tierA === 3.5 && context.recommendation.hasSignal) {
      const scoreA = context.recommendation.scores[a.id]?.score || 0;
      const scoreB = context.recommendation.scores[b.id]?.score || 0;
      const diff = scoreB - scoreA;
      if (Math.abs(diff) > 1e-12) return diff;
    }
    return a._order - b._order;
  });
}

export interface FilterOptions {
  journal: string;
  availability: string;
  sort: ArchiveSort;
  context: RankingContext;
}

export function sortedAndFiltered(basePapers: Paper[], tokens: string[], options: FilterOptions): Paper[] {
  const list: OrderedPaper[] = basePapers
    .map((paper, index) => ({ ...paper, _order: index }))
    .filter((paper) => matchesQuery(paper, tokens))
    .filter((paper) => options.journal === "all" || paper.journal === options.journal)
    .filter((paper) => options.availability === "all" || paper.availability === options.availability);

  if (options.sort === "interest") {
    return list.sort((a, b) => compareInterest(a, b, options.context));
  }
  if (options.sort === "curated") return list.sort(compareCurated);
  if (options.sort === "published") {
    return list.sort((a, b) => b.published.localeCompare(a.published) || a._order - b._order);
  }
  if (options.sort === "published_asc") {
    return list.sort((a, b) => {
      if (!a.published !== !b.published) return a.published ? -1 : 1;
      return a.published.localeCompare(b.published) || a._order - b._order;
    });
  }
  if (options.sort === "collected") {
    return list.sort((a, b) => (
      (b.collectedDate || b.runDate).localeCompare(a.collectedDate || a.runDate) || a._order - b._order
    ));
  }
  return list.sort((a, b) => a.journal.localeCompare(b.journal, "en") || compareCurated(a, b));
}

export interface FitContext {
  recommendation: RecommendationInfo;
  papers: Paper[];
  ratingsLabels: Record<string, string>;
}

function visibleDimensions(dimensions: FitDimension[] | undefined): FitDimension[] {
  if (!dimensions || !dimensions.length) return [];
  const meaningful = dimensions.filter((dim) => dim.percent >= 10);
  return meaningful.length ? meaningful.slice(0, 6) : dimensions.slice(0, 3);
}

export function computeFit(paper: Paper, currentRating: number | null, context: FitContext): FitInfo | null {
  const rec = context.recommendation;
  const info = rec.scores[paper.id];
  if (!rec.hasSignal || currentRating || !info || !info.signal || info.tone === "neutral") return null;
  const labels = context.ratingsLabels;
  const reasons = (info.reasons || []).filter((item) => Boolean(item));
  const nameOfSource = (source: { paperId: string; title?: string; shortTitle?: string }): string => {
    const target = context.papers.find((item) => item.id === source.paperId);
    if (target) return target.shortTitle || target.title.slice(0, 30);
    if (source.shortTitle) return source.shortTitle;
    if (source.title) return source.title.length > 30 ? `${source.title.slice(0, 30)}…` : source.title;
    return "已评论文";
  };
  let reason = info.reason || reasons[0] || "";
  if (!reason && info.tone === "positive" && info.topPositive) {
    const source = info.topPositive;
    reason = `与《${nameOfSource(source)}》方向相近（你评为${source.rating}档）`;
  } else if (!reason && info.tone === "negative" && info.topNegative) {
    const source = info.topNegative;
    reason = `与《${nameOfSource(source)}》方向相近，但你评为${source.rating}档`;
  }
  if (!reason) return null;
  if (!reasons.length) reasons.push(reason);
  return {
    tone: info.tone,
    match: info.match,
    reason: reasons.slice(0, 2).join("；"),
    reasons,
    dimensions: visibleDimensions(info.dimensions),
  };
}

export function hiddenCountIn(papers: Paper[], ratings: Record<string, number>): number {
  return papers.filter((paper) => ratings[paper.id] === 1).length;
}
