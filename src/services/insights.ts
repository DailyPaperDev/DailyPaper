import type { InsightField, InsightResponse } from "../types/api";
import { interpretDesktopPaper } from "./desktop";

/** On-demand Chinese methods/contribution interpretation from the paper's full text. */
export function generateInsightApi(
  paperId: string,
  field: InsightField,
): Promise<InsightResponse> {
  return interpretDesktopPaper(paperId, field);
}
