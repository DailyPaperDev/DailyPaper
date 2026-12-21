import { isTauri } from "@tauri-apps/api/core";
import type { FeedbackMutationResponse } from "../types/api";
import {
  archiveDesktopFeedback,
  deleteDesktopFeedbackArchive,
  restoreDesktopFeedbackArchive,
  saveDesktopFeedback,
} from "./desktop";
import { request } from "./http";

export function saveFeedbackApi(paperId: string, rating: number | null): Promise<FeedbackMutationResponse> {
  if (isTauri()) return saveDesktopFeedback(paperId, rating);
  return request<FeedbackMutationResponse>("/api/feedback", {
    method: "POST",
    body: JSON.stringify({ paperId, rating }),
  });
}

export function archiveFeedbackApi(label?: string): Promise<FeedbackMutationResponse> {
  if (isTauri()) return archiveDesktopFeedback(label);
  return request<FeedbackMutationResponse>("/api/feedback/archives", {
    method: "POST",
    body: JSON.stringify({ label, clear: true }),
  });
}

export function restoreFeedbackArchiveApi(archiveId: string): Promise<FeedbackMutationResponse> {
  if (isTauri()) return restoreDesktopFeedbackArchive(archiveId);
  return request<FeedbackMutationResponse>(`/api/feedback/archives/${encodeURIComponent(archiveId)}/restore`, {
    method: "POST",
    body: "{}",
  });
}

export function deleteFeedbackArchiveApi(archiveId: string): Promise<FeedbackMutationResponse> {
  if (isTauri()) return deleteDesktopFeedbackArchive(archiveId);
  return request<FeedbackMutationResponse>(`/api/feedback/archives/${encodeURIComponent(archiveId)}`, {
    method: "DELETE",
  });
}
