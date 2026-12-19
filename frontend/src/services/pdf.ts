import type { PdfDownloadResponse, PdfSettingsResponse } from "../types/api";
import { request } from "./http";

export function pdfFileUrl(paperId: string): string {
  return `/api/papers/${encodeURIComponent(paperId)}/pdf`;
}

export function getPdfSettingsApi(): Promise<PdfSettingsResponse> {
  return request<PdfSettingsResponse>("/api/pdf/settings");
}

export function savePdfSettingsApi(autoDownload: boolean): Promise<PdfSettingsResponse> {
  return request<PdfSettingsResponse>("/api/pdf/settings", {
    method: "POST",
    body: JSON.stringify({ autoDownload }),
  });
}

export function downloadPaperPdfApi(paperId: string): Promise<PdfDownloadResponse> {
  return request<PdfDownloadResponse>(`/api/papers/${encodeURIComponent(paperId)}/pdf/download`, {
    method: "POST",
    body: "{}",
  });
}
