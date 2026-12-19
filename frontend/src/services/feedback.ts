import type { FeedbackMutationResponse } from "../types/api";
import { request } from "./http";

export function saveFeedbackApi(paperId: string, rating: number | null): Promise<FeedbackMutationResponse> {
  return request<FeedbackMutationResponse>("/api/feedback", {
    method: "POST",
    body: JSON.stringify({ paperId, rating }),
  });
}

export function resetFeedbackApi(): Promise<FeedbackMutationResponse> {
  return request<FeedbackMutationResponse>("/api/feedback/reset", {
    method: "POST",
    body: "{}",
  });
}

export function archiveFeedbackApi(label?: string): Promise<FeedbackMutationResponse> {
  return request<FeedbackMutationResponse>("/api/feedback/archives", {
    method: "POST",
    body: JSON.stringify({ label, clear: true }),
  });
}

export function restoreFeedbackArchiveApi(archiveId: string): Promise<FeedbackMutationResponse> {
  return request<FeedbackMutationResponse>(`/api/feedback/archives/${encodeURIComponent(archiveId)}/restore`, {
    method: "POST",
    body: "{}",
  });
}

export function deleteFeedbackArchiveApi(archiveId: string): Promise<FeedbackMutationResponse> {
  return request<FeedbackMutationResponse>(`/api/feedback/archives/${encodeURIComponent(archiveId)}`, {
    method: "DELETE",
  });
}
