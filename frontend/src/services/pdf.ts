import type {
  PdfAnnotationCreate,
  PdfAnnotationDeleteResponse,
  PdfAnnotationMutationResponse,
  PdfAnnotationsResponse,
  PdfDownloadResponse,
  PdfSettingsResponse,
} from "../types/api";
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

export function listAnnotationsApi(paperId: string): Promise<PdfAnnotationsResponse> {
  return request<PdfAnnotationsResponse>(`/api/papers/${encodeURIComponent(paperId)}/annotations`);
}

export function createAnnotationApi(
  paperId: string,
  payload: PdfAnnotationCreate,
): Promise<PdfAnnotationMutationResponse> {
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
  return request<PdfAnnotationDeleteResponse>(
    `/api/papers/${encodeURIComponent(paperId)}/annotations/${encodeURIComponent(annotationId)}`,
    { method: "DELETE" },
  );
}
