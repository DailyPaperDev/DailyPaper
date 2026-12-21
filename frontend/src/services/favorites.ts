import type {
  FavoriteMutationResponse,
  FavoritePdfResponse,
  FavoritesPageResponse,
} from "../types/api";
import { isTauri } from "@tauri-apps/api/core";
import {
  exportDesktopFavoritesMarkdown,
  findDesktopFavoritePdf,
  listDesktopLocalPdfs,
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

export async function fetchFavoritesPageApi(options: {
  page: number;
  pageSize: number;
  showHidden: boolean;
}): Promise<FavoritesPageResponse> {
  const params = new URLSearchParams();
  params.set("page", String(options.page));
  params.set("pageSize", String(options.pageSize));
  params.set("showHidden", options.showHidden ? "true" : "false");
  const response = await request<FavoritesPageResponse>(`/api/favorites/page?${params.toString()}`);
  if (!isTauri()) return response;
  // 本地 PDF 下载记录由 Rust SQLite 权威维护，避免兼容 HTTP 页面响应覆盖刚下载的状态。
  try {
    const desktop = await listDesktopLocalPdfs();
    const localPdfs = { ...response.localPdfs };
    for (const paper of response.items) {
      delete localPdfs[paper.id];
      const record = desktop.localPdfs[paper.id];
      if (record) localPdfs[paper.id] = record;
    }
    return { ...response, localPdfs };
  } catch {
    return response;
  }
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
