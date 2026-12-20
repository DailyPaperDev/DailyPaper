import { defineStore } from "pinia";
import { computed, nextTick, reactive, ref } from "vue";
import { paperAnchorTop, restorePaperAnchor } from "../domain";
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

export const usePdfStore = defineStore("pdf", () => {
  const content = useContentStore();
  const ui = useUiStore();

  const autoDownload = ref(true);
  const dir = ref("");
  const downloadingIds = reactive(new Set<string>());
  const statusText = computed(() => (
    `自动下载${autoDownload.value ? "已开启" : "已关闭"} · ${dir.value || "默认目录"}`
  ));
  const annotationPaperId = ref<string | null>(null);
  const annotations = ref<PdfAnnotation[]>([]);
  const annotationsLoading = ref(false);
  const annotationsError = ref("");
  let annotationsSeq = 0;

  function localPdf(paperId: string): LocalPdf | null {
    return content.localPdf(paperId);
  }

  function open(paperId: string): void {
    ui.openPdfViewer(paperId);
  }

  async function refresh(): Promise<void> {
    try {
      const settings = await getPdfSettingsApi();
      autoDownload.value = settings.autoDownload;
      dir.value = settings.dir;
    } catch (error) {
      ui.showToast(`读取 PDF 设置失败：${error instanceof Error ? error.message : String(error)}`, true);
    }
  }

  async function setAutoDownload(enabled: boolean): Promise<void> {
    try {
      const settings = await savePdfSettingsApi(enabled);
      autoDownload.value = settings.autoDownload;
      dir.value = settings.dir;
      ui.showToast(settings.autoDownload ? "已开启自动下载 PDF" : "已关闭自动下载 PDF");
    } catch (error) {
      ui.showToast(`保存 PDF 设置失败：${error instanceof Error ? error.message : String(error)}`, true);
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
      ui.showToast(result.cached ? "本地 PDF 已存在" : "PDF 已下载到本地");
      if (result.localPdf) ui.openPdfViewer(paperId);
    } catch (error) {
      await nextTick();
      restorePaperAnchor(paperId, anchorTop);
      ui.showToast(`PDF 下载失败：${error instanceof Error ? error.message : String(error)}`, true);
    } finally {
      downloadingIds.delete(paperId);
    }
  }

  async function loadAnnotations(paperId: string): Promise<void> {
    const seq = ++annotationsSeq;
    annotationPaperId.value = paperId;
    annotations.value = [];
    annotationsError.value = "";
    annotationsLoading.value = true;
    try {
      const result = await listAnnotationsApi(paperId);
      if (seq !== annotationsSeq || annotationPaperId.value !== paperId) return;
      annotations.value = sortAnnotations(result.annotations);
    } catch (error) {
      if (seq !== annotationsSeq || annotationPaperId.value !== paperId) return;
      annotationsError.value = error instanceof Error ? error.message : String(error);
      ui.showToast(`读取标注失败：${annotationsError.value}`, true);
    } finally {
      if (seq === annotationsSeq) annotationsLoading.value = false;
    }
  }

  async function createAnnotation(paperId: string, payload: PdfAnnotationCreate): Promise<PdfAnnotation> {
    const result = await createAnnotationApi(paperId, payload);
    if (annotationPaperId.value === paperId) {
      annotations.value = sortAnnotations([
        ...annotations.value.filter((item) => item.id !== result.annotation.id),
        result.annotation,
      ]);
    }
    return result.annotation;
  }

  async function updateAnnotation(
    paperId: string,
    annotationId: string,
    patch: { note?: string; color?: string },
  ): Promise<PdfAnnotation> {
    const result = await updateAnnotationApi(paperId, annotationId, patch);
    if (annotationPaperId.value === paperId) {
      annotations.value = sortAnnotations(
        annotations.value.map((item) => (item.id === annotationId ? result.annotation : item)),
      );
    }
    return result.annotation;
  }

  async function deleteAnnotation(paperId: string, annotationId: string): Promise<void> {
    await deleteAnnotationApi(paperId, annotationId);
    if (annotationPaperId.value === paperId) {
      annotations.value = annotations.value.filter((item) => item.id !== annotationId);
    }
  }

  function clearAnnotations(paperId?: string): void {
    if (paperId && annotationPaperId.value !== paperId) return;
    annotationsSeq += 1;
    annotationPaperId.value = null;
    annotations.value = [];
    annotationsLoading.value = false;
    annotationsError.value = "";
  }

  return {
    autoDownload,
    downloadingIds,
    statusText,
    annotationPaperId,
    annotations,
    annotationsLoading,
    annotationsError,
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
