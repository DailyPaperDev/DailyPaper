import { isTauri } from "@tauri-apps/api/core";
import type {
  PdfAnnotationCreate,
  PdfAnnotationDeleteResponse,
  PdfAnnotationMutationResponse,
  PdfAnnotationsResponse,
  PdfDownloadResponse,
  PdfSettingsResponse,
} from "../types/api";
import {
  createDesktopAnnotation,
  deleteDesktopAnnotation,
  downloadDesktopPaperPdf,
  getDesktopPdfSettings,
  listDesktopAnnotations,
  readDesktopLocalPdf,
  saveDesktopPdfSettings,
  updateDesktopAnnotation,
} from "./desktop";
import { request } from "./http";

export function pdfFileUrl(paperId: string): string {
  return `/api/papers/${encodeURIComponent(paperId)}/pdf`;
}

export function getPdfSettingsApi(): Promise<PdfSettingsResponse> {
  if (isTauri()) return getDesktopPdfSettings();
  return request<PdfSettingsResponse>("/api/pdf/settings");
}

export function savePdfSettingsApi(autoDownload: boolean): Promise<PdfSettingsResponse> {
  if (isTauri()) return saveDesktopPdfSettings(autoDownload);
  return request<PdfSettingsResponse>("/api/pdf/settings", {
    method: "POST",
    body: JSON.stringify({ autoDownload }),
  });
}

export function downloadPaperPdfApi(paperId: string, url?: string): Promise<PdfDownloadResponse> {
  if (isTauri()) return downloadDesktopPaperPdf(paperId, url ?? null);
  return request<PdfDownloadResponse>(`/api/papers/${encodeURIComponent(paperId)}/pdf/download`, {
    method: "POST",
    body: "{}",
  });
}

export async function readLocalPdfBytes(
  paperId: string,
  signal?: AbortSignal,
): Promise<Uint8Array> {
  if (isTauri()) {
    const buffer = await readDesktopLocalPdf(paperId);
    if (signal?.aborted) {
      const error = new Error("Aborted");
      error.name = "AbortError";
      throw error;
    }
    return new Uint8Array(buffer);
  }
  const response = await fetch(pdfFileUrl(paperId), { signal, cache: "no-store" });
  if (!response.ok) {
    if (response.status === 404) {
      throw new Error("本地 PDF 不存在，可先下载开放获取 PDF");
    }
    throw new Error(`加载 PDF 失败（HTTP ${response.status}）`);
  }
  return new Uint8Array(await response.arrayBuffer());
}

export function listAnnotationsApi(paperId: string): Promise<PdfAnnotationsResponse> {
  if (isTauri()) return listDesktopAnnotations(paperId);
  return request<PdfAnnotationsResponse>(`/api/papers/${encodeURIComponent(paperId)}/annotations`);
}

export function createAnnotationApi(
  paperId: string,
  payload: PdfAnnotationCreate,
): Promise<PdfAnnotationMutationResponse> {
  if (isTauri()) return createDesktopAnnotation(paperId, payload);
  return request<PdfAnnotationMutationResponse>(`/api/papers/${encodeURIComponent(paperId)}/annotations`, {
    method: "POST",
    body: JSON.stringify(payload),
  });
}

export function updateAnnotationApi(
  paperId: string,
  annotationId: string,
  patch: { note?: string; color?: string },
): Promise<PdfAnnotationMutationResponse> {
  if (isTauri()) return updateDesktopAnnotation(paperId, annotationId, patch);
  return request<PdfAnnotationMutationResponse>(
    `/api/papers/${encodeURIComponent(paperId)}/annotations/${encodeURIComponent(annotationId)}`,
    {
      method: "PATCH",
      body: JSON.stringify(patch),
    },
  );
}

export function deleteAnnotationApi(
  paperId: string,
  annotationId: string,
): Promise<PdfAnnotationDeleteResponse> {
  if (isTauri()) return deleteDesktopAnnotation(paperId, annotationId);
  return request<PdfAnnotationDeleteResponse>(
    `/api/papers/${encodeURIComponent(paperId)}/annotations/${encodeURIComponent(annotationId)}`,
    { method: "DELETE" },
  );
}
