import type { FeedbackMutationResponse } from "../types/api";
import {
  archiveDesktopFeedback,
  deleteDesktopFeedbackArchive,
  restoreDesktopFeedbackArchive,
  saveDesktopFeedback,
} from "./desktop";

export function saveFeedbackApi(paperId: string, rating: number | null): Promise<FeedbackMutationResponse> {
  return saveDesktopFeedback(paperId, rating);
}

export function archiveFeedbackApi(label?: string): Promise<FeedbackMutationResponse> {
  return archiveDesktopFeedback(label);
}

export function restoreFeedbackArchiveApi(archiveId: string): Promise<FeedbackMutationResponse> {
  return restoreDesktopFeedbackArchive(archiveId);
}

export function deleteFeedbackArchiveApi(archiveId: string): Promise<FeedbackMutationResponse> {
  return deleteDesktopFeedbackArchive(archiveId);
}
