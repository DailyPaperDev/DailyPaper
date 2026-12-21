import { isTauri } from "@tauri-apps/api/core";
import type {
  ProfileSaveResponse,
  RecommendationPageResponse,
} from "../types/api";
import { saveDesktopRecommendationProfile } from "./desktop";
import { hydrateDesktopFavorites } from "./favorites";
import { request } from "./http";

export interface RecommendationProfileInput {
  keywords: string[];
  description: string;
  aiEnabled: boolean;
}

export function saveRecommendationProfileApi(
  payload: RecommendationProfileInput,
): Promise<ProfileSaveResponse> {
  if (isTauri()) {
    return saveDesktopRecommendationProfile(
      payload.keywords,
      payload.description,
      payload.aiEnabled,
    );
  }
  return request<ProfileSaveResponse>("/api/recommendation/profile", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export async function fetchRecommendationPageApi(options: {
  date?: string | null;
  page: number;
  pageSize: number;
  showHidden: boolean;
}): Promise<RecommendationPageResponse> {
  const params = new URLSearchParams();
  if (options.date) params.set("date", options.date);
  params.set("page", String(options.page));
  params.set("pageSize", String(options.pageSize));
  params.set("showHidden", options.showHidden ? "true" : "false");
  const response = await request<RecommendationPageResponse>(`/api/recommendations?${params.toString()}`);
  return hydrateDesktopFavorites(response);
}
