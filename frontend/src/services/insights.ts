import type { InsightField, InsightResponse } from "../types/api";
import { request } from "./http";

/** On-demand Chinese methods/contribution interpretation from the paper's title and abstract. */
export function generateInsightApi(
  paperId: string,
  field: InsightField,
): Promise<InsightResponse> {
  return request<InsightResponse>("/api/interpret", {
    method: "POST",
    body: JSON.stringify({ paperId, field }),
  });
}
