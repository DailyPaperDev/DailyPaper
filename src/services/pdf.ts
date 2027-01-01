import type {
  PdfAnnotationCreate,
  PdfAnnotationDeleteResponse,
  PdfAnnotationMutationResponse,
  PdfAnnotationsResponse,
  PdfDownloadResponse,
  PdfMetadataResponse,
  PdfSettingsResponse,
  PdfWindowResponse,
  PdfWindowViewState,
} from "../types/api";
import {
  createDesktopAnnotation,
  deleteDesktopAnnotation,
  downloadDesktopPaperPdf,
  getDesktopPdfMetadata,
  getDesktopPdfSettings,
  getDesktopPdfSourceUrl,
  openDesktopPdfWindow,
  listDesktopAnnotations,
  restoreDesktopPdfWindow,
  saveDesktopPdfSettings,
  updateDesktopAnnotation,
} from "./desktop";
import { getLibraryAttachmentMetadata } from "./library";

export function getPdfSettingsApi(): Promise<PdfSettingsResponse> {
  return getDesktopPdfSettings();
}

export function savePdfSettingsApi(autoDownload: boolean): Promise<PdfSettingsResponse> {
  return saveDesktopPdfSettings(autoDownload);
}

export function downloadPaperPdfApi(paperId: string, url?: string): Promise<PdfDownloadResponse> {
  return downloadDesktopPaperPdf(paperId, url ?? null);
}

export function openPdfWindowApi(
  paperId: string,
  title: string,
  view: PdfWindowViewState,
): Promise<PdfWindowResponse> {
  return openDesktopPdfWindow(paperId, title, view);
}

export function restorePdfWindowApi(
  paperId: string,
  view: PdfWindowViewState,
): Promise<void> {
  return restoreDesktopPdfWindow(paperId, view);
}

export function getPdfMetadataApi(
  paperId: string,
  attachmentId?: string | null,
): Promise<PdfMetadataResponse> {
  return attachmentId
    ? getLibraryAttachmentMetadata(attachmentId)
    : getDesktopPdfMetadata(paperId);
}

export async function readLocalPdfBytes(
  paperId: string,
  signal?: AbortSignal,
  attachmentId?: string | null,
): Promise<Uint8Array> {
  const url = await getDesktopPdfSourceUrl(paperId, attachmentId);
  if (signal?.aborted) {
    const error = new Error("Aborted");
    error.name = "AbortError";
    throw error;
  }
  const response = await fetch(url, { method: "GET", cache: "no-store", signal });
  if (!response.ok) {
    const detail = await response.text().catch(() => "");
    throw new Error(detail.trim() || `PDF 加载失败（HTTP ${response.status}）`);
  }
  const buffer = await response.arrayBuffer();
  if (signal?.aborted) {
    const error = new Error("Aborted");
    error.name = "AbortError";
    throw error;
  }
  return new Uint8Array(buffer);
}

export function listAnnotationsApi(
  paperId: string,
  attachmentId?: string | null,
): Promise<PdfAnnotationsResponse> {
  return listDesktopAnnotations(paperId, attachmentId);
}

export function createAnnotationApi(
  paperId: string,
  payload: PdfAnnotationCreate,
): Promise<PdfAnnotationMutationResponse> {
  return createDesktopAnnotation(paperId, payload);
}

export function updateAnnotationApi(
  paperId: string,
  annotationId: string,
  patch: { note?: string; color?: string },
): Promise<PdfAnnotationMutationResponse> {
  return updateDesktopAnnotation(paperId, annotationId, patch);
}

export function deleteAnnotationApi(
  paperId: string,
  annotationId: string,
): Promise<PdfAnnotationDeleteResponse> {
  return deleteDesktopAnnotation(paperId, annotationId);
}
