import { isTauri } from "@tauri-apps/api/core";
import type { InsightField, InsightResponse } from "../types/api";
import { interpretDesktopPaper } from "./desktop";
import { request } from "./http";

/** On-demand Chinese methods/contribution interpretation from the paper's full text. */
export function generateInsightApi(
  paperId: string,
  field: InsightField,
): Promise<InsightResponse> {
  if (isTauri()) return interpretDesktopPaper(paperId, field);
  return request<InsightResponse>("/api/interpret", {
    method: "POST",
    body: JSON.stringify({ paperId, field }),
  });
}
