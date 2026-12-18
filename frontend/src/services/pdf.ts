import type { PdfSettingsResponse, StateResponse } from "../types/api";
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

export function downloadPaperPdfApi(paperId: string): Promise<StateResponse> {
  return request<StateResponse>(`/api/papers/${encodeURIComponent(paperId)}/pdf/download`, {
    method: "POST",
    body: "{}",
  });
}
