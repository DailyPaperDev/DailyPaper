import { defineStore } from "pinia";
import { nextTick, reactive, ref } from "vue";
import { errorMessage, paperAnchorTop, restorePaperAnchor } from "../domain";
import { sortAnnotations } from "../domain/pdfAnnotations";
import {
  createAnnotationApi,
  deleteAnnotationApi,
  downloadPaperPdfApi,
  getPdfSettingsApi,
  listAnnotationsApi,
  savePdfSettingsApi,
  updateAnnotationApi,
} from "../services/pdf";
import type { LocalPdf, PdfAnnotation, PdfAnnotationCreate } from "../types/api";
import { useContentStore } from "./content";
import { useUiStore } from "./ui";
import { translate as t } from "../i18n";

interface AnnotationCacheEntry {
  items: PdfAnnotation[];
  loading: boolean;
  error: string;
  seq: number;
}

export const usePdfStore = defineStore("pdf", () => {
  const content = useContentStore();
  const ui = useUiStore();

  const autoDownload = ref(true);
  const dir = ref("");
  const downloadingIds = reactive(new Set<string>());

  const annotationCache = reactive<Record<string, AnnotationCacheEntry>>({});

  function annotationEntry(paperId: string): AnnotationCacheEntry {
    if (!annotationCache[paperId]) {
      annotationCache[paperId] = { items: [], loading: false, error: "", seq: 0 };
    }
    return annotationCache[paperId];
  }

  function annotationsFor(
    paperId: string | null | undefined,
    attachmentId?: string | null,
  ): PdfAnnotation[] {
    if (!paperId) return [];
    const items = annotationCache[paperId]?.items ?? [];
    if (attachmentId === undefined) return items;
    if (attachmentId === null) return items.filter((item) => !item.attachmentId);
    return items.filter((item) => !item.attachmentId || item.attachmentId === attachmentId);
  }

  function annotationsLoadingFor(paperId: string | null | undefined): boolean {
    return paperId ? annotationCache[paperId]?.loading ?? false : false;
  }

  function annotationsErrorFor(paperId: string | null | undefined): string {
    return paperId ? annotationCache[paperId]?.error ?? "" : "";
  }

  function localPdf(paperId: string): LocalPdf | null {
    return content.localPdf(paperId);
  }

  function open(paperId: string): void {
    ui.setPdfAttachment(paperId, null);
    ui.openPdfViewer(paperId);
  }

  async function refresh(): Promise<void> {
    try {
      const settings = await getPdfSettingsApi();
      autoDownload.value = settings.autoDownload;
      dir.value = settings.dir;
    } catch (error) {
      ui.showToast(t("stores.pdf.readFailed", { error: errorMessage(error) }), true);
    }
  }

  async function setAutoDownload(enabled: boolean): Promise<void> {
    try {
      const settings = await savePdfSettingsApi(enabled);
      autoDownload.value = settings.autoDownload;
      dir.value = settings.dir;
      ui.showToast(t(settings.autoDownload ? "stores.pdf.autoEnabled" : "stores.pdf.autoDisabled"));
    } catch (error) {
      ui.showToast(t("stores.pdf.saveFailed", { error: errorMessage(error) }), true);
    }
  }

  async function download(paperId: string): Promise<void> {
    if (downloadingIds.has(paperId)) return;
    downloadingIds.add(paperId);
    const anchorTop = paperAnchorTop(paperId);
    try {
      const result = await downloadPaperPdfApi(paperId);
      if (result.localPdf) content.setLocalPdf(paperId, result.localPdf);
      await nextTick();
      restorePaperAnchor(paperId, anchorTop);
      ui.showToast(result.cached ? t("stores.pdf.alreadyLocal") : t("stores.pdf.downloaded"));
      if (result.localPdf) {
        ui.setPdfAttachment(paperId, null);
        ui.openPdfViewer(paperId);
      }
    } catch (error) {
      await nextTick();
      restorePaperAnchor(paperId, anchorTop);
      ui.showToast(t("stores.pdf.downloadFailed", { error: errorMessage(error) }), true);
    } finally {
      downloadingIds.delete(paperId);
    }
  }

  async function loadAnnotations(paperId: string): Promise<void> {
    const entry = annotationEntry(paperId);
    const seq = ++entry.seq;
    entry.error = "";
    entry.loading = true;
    try {
      const result = await listAnnotationsApi(paperId);
      if (entry.seq !== seq) return;
      entry.items = sortAnnotations(result.annotations);
    } catch (error) {
      if (entry.seq !== seq) return;
      entry.error = errorMessage(error);
      ui.showToast(t("stores.pdf.annotationsReadFailed", { error: entry.error }), true);
    } finally {
      if (entry.seq === seq) entry.loading = false;
    }
  }

  function mergeAnnotation(paperId: string, annotation: PdfAnnotation, upsert: boolean): void {
    const entry = annotationCache[paperId];
    if (!entry) return;
    entry.items = sortAnnotations(upsert
      ? [...entry.items.filter((item) => item.id !== annotation.id), annotation]
      : entry.items.map((item) => (item.id === annotation.id ? annotation : item)));
  }

  async function createAnnotation(paperId: string, payload: PdfAnnotationCreate): Promise<PdfAnnotation> {
    const result = await createAnnotationApi(paperId, payload);
    mergeAnnotation(paperId, result.annotation, true);
    return result.annotation;
  }

  async function updateAnnotation(
    paperId: string,
    annotationId: string,
    patch: { note?: string; color?: string },
  ): Promise<PdfAnnotation> {
    const result = await updateAnnotationApi(paperId, annotationId, patch);
    mergeAnnotation(paperId, result.annotation, false);
    return result.annotation;
  }

  async function deleteAnnotation(paperId: string, annotationId: string): Promise<void> {
    await deleteAnnotationApi(paperId, annotationId);
    const entry = annotationCache[paperId];
    if (entry) entry.items = entry.items.filter((item) => item.id !== annotationId);
  }

  function clearAnnotations(paperId?: string): void {
    if (paperId) {
      delete annotationCache[paperId];
      return;
    }
    for (const key of Object.keys(annotationCache)) delete annotationCache[key];
  }

  return {
    autoDownload,
    downloadingIds,
    annotationsFor,
    annotationsLoadingFor,
    annotationsErrorFor,
    localPdf,
    open,
    refresh,
    setAutoDownload,
    download,
    loadAnnotations,
    createAnnotation,
    updateAnnotation,
    deleteAnnotation,
    clearAnnotations,
  };
});
