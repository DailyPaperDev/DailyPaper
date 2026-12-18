import type { StateResponse } from "../types/api";
import { request } from "./http";

export function ensureDailyRecommendationApi(date: string): Promise<StateResponse> {
  return request<StateResponse>("/api/daily-recommendations/ensure", {
    method: "POST",
    body: JSON.stringify({ date }),
  });
}
