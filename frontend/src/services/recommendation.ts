import type {
  ProfileSaveResponse,
  RecommendationProfile,
  RecommendationPageResponse,
} from "../types/api";
import { request } from "./http";

export interface RecommendationProfileInput {
  keywords: string[];
  description: string;
  aiEnabled: boolean;
}

export function getRecommendationProfileApi(): Promise<{ ok: boolean; profile: RecommendationProfile }> {
  return request<{ ok: boolean; profile: RecommendationProfile }>("/api/recommendation/profile");
}

export function saveRecommendationProfileApi(
  payload: RecommendationProfileInput,
): Promise<ProfileSaveResponse> {
  return request<ProfileSaveResponse>("/api/recommendation/profile", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function fetchRecommendationPageApi(options: {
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
  return request<RecommendationPageResponse>(`/api/recommendations?${params.toString()}`);
}
