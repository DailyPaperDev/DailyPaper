import type { DailyMutationResponse } from "../types/api";
import { request } from "./http";

export function ensureDailyRecommendationApi(date: string): Promise<DailyMutationResponse> {
  return request<DailyMutationResponse>("/api/daily-recommendations/ensure", {
    method: "POST",
    body: JSON.stringify({ date }),
  });
}

export function rebuildDailyRecommendationApi(date: string): Promise<DailyMutationResponse> {
  return request<DailyMutationResponse>("/api/daily-recommendations/rebuild", {
    method: "POST",
    body: JSON.stringify({ date }),
  });
}
