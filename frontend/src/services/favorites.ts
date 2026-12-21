import type {
  FavoriteMutationResponse,
  FavoritePdfResponse,
  FavoritesPageResponse,
} from "../types/api";
import { isTauri } from "@tauri-apps/api/core";
import {
  exportDesktopFavoritesMarkdown,
  findDesktopFavoritePdf,
  saveDesktopFavoriteNote,
  setDesktopFavorite,
} from "./desktop";
import { request } from "./http";

export function setFavoriteApi(paperId: string, favorite: boolean): Promise<FavoriteMutationResponse> {
  if (isTauri()) return setDesktopFavorite(paperId, favorite);
  return request<FavoriteMutationResponse>("/api/favorites", {
    method: "POST",
    body: JSON.stringify({ paperId, favorite }),
  });
}

export function saveFavoriteNoteApi(paperId: string, note: string): Promise<FavoriteMutationResponse> {
  if (isTauri()) return saveDesktopFavoriteNote(paperId, note);
  return request<FavoriteMutationResponse>("/api/favorites/note", {
    method: "POST",
    body: JSON.stringify({ paperId, note }),
  });
}

export function lookupFavoritePdfApi(paperId: string): Promise<FavoritePdfResponse> {
  if (isTauri()) return findDesktopFavoritePdf(paperId);
  return request<FavoritePdfResponse>("/api/favorites/pdf", {
    method: "POST",
    body: JSON.stringify({ paperId }),
  });
}

export function fetchFavoritesPageApi(options: {
  page: number;
  pageSize: number;
  showHidden: boolean;
}): Promise<FavoritesPageResponse> {
  const params = new URLSearchParams();
  params.set("page", String(options.page));
  params.set("pageSize", String(options.pageSize));
  params.set("showHidden", options.showHidden ? "true" : "false");
  return request<FavoritesPageResponse>(`/api/favorites/page?${params.toString()}`);
}

export async function exportFavoritesMarkdownApi(): Promise<string> {
  if (isTauri()) return exportDesktopFavoritesMarkdown();
  const response = await fetch("/api/favorites/export", { cache: "no-store" });
  if (!response.ok) {
    let message = `导出失败（HTTP ${response.status}）`;
    try {
      const payload = await response.json() as { error?: string };
      if (payload?.error) message = payload.error;
    } catch {
      // keep default message
    }
    throw new Error(message);
  }
  return response.text();
}
