import type { DailyMutationResponse } from "../types/api";
import {
  ensureDesktopDailyRecommendation,
  rebuildDesktopDailyRecommendation,
} from "./desktop";

export function ensureDailyRecommendationApi(date: string): Promise<DailyMutationResponse> {
  return ensureDesktopDailyRecommendation(date);
}

export function rebuildDailyRecommendationApi(date: string): Promise<DailyMutationResponse> {
  return rebuildDesktopDailyRecommendation(date);
}
