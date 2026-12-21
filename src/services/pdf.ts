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

export function getPdfSettingsApi(): Promise<PdfSettingsResponse> {
  return getDesktopPdfSettings();
}

export function savePdfSettingsApi(autoDownload: boolean): Promise<PdfSettingsResponse> {
  return saveDesktopPdfSettings(autoDownload);
}

export function downloadPaperPdfApi(paperId: string, url?: string): Promise<PdfDownloadResponse> {
  return downloadDesktopPaperPdf(paperId, url ?? null);
}

export async function readLocalPdfBytes(
  paperId: string,
  signal?: AbortSignal,
): Promise<Uint8Array> {
  const buffer = await readDesktopLocalPdf(paperId);
  if (signal?.aborted) {
    const error = new Error("Aborted");
    error.name = "AbortError";
    throw error;
  }
  return new Uint8Array(buffer);
}

export function listAnnotationsApi(paperId: string): Promise<PdfAnnotationsResponse> {
  return listDesktopAnnotations(paperId);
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
