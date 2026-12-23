import type {
  FitDimension,
  FitInfo,
  Paper,
  RecommendationInfo,
} from "../types/api";
import { translate as t } from "../i18n";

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
  const reasons = (info.reasons || []).filter((item) => Boolean(item));
  const nameOfSource = (source: { paperId: string; title?: string; shortTitle?: string }): string => {
    const target = context.papers.find((item) => item.id === source.paperId);
    if (target) return target.shortTitle || target.title.slice(0, 30);
    if (source.shortTitle) return source.shortTitle;
    if (source.title) return source.title.length > 30 ? `${source.title.slice(0, 30)}…` : source.title;
    return t("fit.ratedPaper");
  };
  let reason = info.reason || reasons[0] || "";
  if (!reason && info.tone === "positive" && info.topPositive) {
    const source = info.topPositive;
    reason = t("fit.positiveReason", { name: nameOfSource(source), rating: source.rating });
  } else if (!reason && info.tone === "negative" && info.topNegative) {
    const source = info.topNegative;
    reason = t("fit.negativeReason", { name: nameOfSource(source), rating: source.rating });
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
