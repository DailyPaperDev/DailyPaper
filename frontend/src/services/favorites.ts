import type { StateResponse } from "../types/api";
import { request } from "./http";

export function setFavoriteApi(paperId: string, favorite: boolean): Promise<StateResponse> {
  return request<StateResponse>("/api/favorites", {
    method: "POST",
    body: JSON.stringify({ paperId, favorite }),
  });
}

export function saveFavoriteNoteApi(paperId: string, note: string): Promise<StateResponse> {
  return request<StateResponse>("/api/favorites/note", {
    method: "POST",
    body: JSON.stringify({ paperId, note }),
  });
}

export function lookupFavoritePdfApi(paperId: string): Promise<StateResponse> {
  return request<StateResponse>("/api/favorites/pdf", {
    method: "POST",
    body: JSON.stringify({ paperId }),
  });
}
