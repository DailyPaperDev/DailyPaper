import type {
  ProfileSaveResponse,
  RecommendationPageResponse,
} from "../types/api";
import {
  getDesktopRecommendationsPage,
  saveDesktopRecommendationProfile,
} from "./desktop";

export interface RecommendationProfileInput {
  keywords: string[];
  description: string;
  aiEnabled: boolean;
}

export function saveRecommendationProfileApi(
  payload: RecommendationProfileInput,
): Promise<ProfileSaveResponse> {
  return saveDesktopRecommendationProfile(
    payload.keywords,
    payload.description,
    payload.aiEnabled,
  );
}

export function fetchRecommendationPageApi(options: {
  date?: string | null;
  page: number;
  pageSize: number;
  showHidden: boolean;
}): Promise<RecommendationPageResponse> {
  return getDesktopRecommendationsPage(options);
}
