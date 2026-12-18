import type { StateResponse } from "../types/api";
import { request } from "./http";

export function saveFeedbackApi(paperId: string, rating: number | null): Promise<StateResponse> {
  return request<StateResponse>("/api/feedback", {
    method: "POST",
    body: JSON.stringify({ paperId, rating }),
  });
}

export function resetFeedbackApi(): Promise<StateResponse> {
  return request<StateResponse>("/api/feedback/reset", {
    method: "POST",
    body: "{}",
  });
}
