import type { RecommendationProfile, StateResponse } from "../types/api";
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
): Promise<StateResponse> {
  return request<StateResponse>("/api/recommendation/profile", {
    method: "POST",
    body: JSON.stringify(payload),
  });
}
