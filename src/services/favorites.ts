import type {
  FavoriteMutationResponse,
  FavoritePdfResponse,
  FavoritesPageResponse,
  ResumeFavoritePdfResponse,
} from "../types/api";
import {
  exportDesktopFavoritesMarkdown,
  findDesktopFavoritePdf,
  getDesktopFavoritesPage,
  resumeDesktopFavoritePdfDownloads,
  saveDesktopFavoriteNote,
  setDesktopFavorite,
} from "./desktop";

export function setFavoriteApi(paperId: string, favorite: boolean): Promise<FavoriteMutationResponse> {
  return setDesktopFavorite(paperId, favorite);
}

export function saveFavoriteNoteApi(paperId: string, note: string): Promise<FavoriteMutationResponse> {
  return saveDesktopFavoriteNote(paperId, note);
}

export function lookupFavoritePdfApi(paperId: string): Promise<FavoritePdfResponse> {
  return findDesktopFavoritePdf(paperId);
}

export function resumeFavoritePdfDownloadsApi(): Promise<ResumeFavoritePdfResponse> {
  return resumeDesktopFavoritePdfDownloads();
}

export function fetchFavoritesPageApi(options: {
  page: number;
  pageSize: number;
  showHidden: boolean;
}): Promise<FavoritesPageResponse> {
  return getDesktopFavoritesPage(options.page, options.pageSize, options.showHidden);
}

export function exportFavoritesMarkdownApi(): Promise<string> {
  return exportDesktopFavoritesMarkdown();
}
