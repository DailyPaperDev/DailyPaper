import { defineStore } from "pinia";
import { reactive, ref } from "vue";
import { readStorage, writeStorage } from "../domain";
import type { PdfWindowViewState, ToastState } from "../types/api";

const PAGE_SIZE_KEY = "dailypaper.pageSize";
export const PAGE_SIZE_OPTIONS = [10, 20, 50] as const;
export const DEFAULT_PAGE_SIZE = 10;

export interface PdfPendingRestore {
  paperId: string;
  page: number | null;
  zoomPercent: number | null;
  fitWidth: boolean;
  notesOpen: boolean | null;
  annotationId: string | null;
  anchorX: number | null;
  anchorY: number | null;
  token: number;
}

function loadPageSize(): number {
  const parsed = Number(readStorage(PAGE_SIZE_KEY));
  if (PAGE_SIZE_OPTIONS.includes(parsed as (typeof PAGE_SIZE_OPTIONS)[number])) return parsed;
  return DEFAULT_PAGE_SIZE;
}

function savePageSize(value: number): void {
  writeStorage(PAGE_SIZE_KEY, String(value));
}

export const useUiStore = defineStore("ui", () => {
  const toast = reactive<ToastState>({ message: "", isError: false, visible: false });
  const showHidden = ref(false);
  const currentPage = ref("recommend");
  const pdfViewerId = ref<string | null>(null);
  const pdfViewerVisible = ref(false);
  const pdfTabIds = ref<string[]>([]);
  const pdfAttachmentByPaper = reactive<Record<string, string>>({});
  const pendingPdfRestore = ref<PdfPendingRestore | null>(null);
  const pageSize = ref<number>(loadPageSize());
  let toastTimer: number | undefined;
  let pdfRestoreToken = 0;

  function showToast(message: string, isError = false): void {
    toast.message = message;
    toast.isError = isError;
    toast.visible = true;
    window.clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => {
      toast.visible = false;
    }, 2600);
  }

  function hideToast(): void {
    window.clearTimeout(toastTimer);
    toast.visible = false;
  }

  function setPdfAttachment(paperId: string, attachmentId: string | null | undefined): void {
    if (!paperId) return;
    if (attachmentId) pdfAttachmentByPaper[paperId] = attachmentId;
    else delete pdfAttachmentByPaper[paperId];
  }

  function pdfAttachmentFor(paperId: string): string | null {
    return pdfAttachmentByPaper[paperId] || null;
  }

  function openPdfViewer(paperId: string): void {
    if (!pdfTabIds.value.includes(paperId)) {
      pdfTabIds.value = [...pdfTabIds.value, paperId];
    }
    pdfViewerId.value = paperId;
    pdfViewerVisible.value = true;
  }

  function activatePdfTab(paperId: string): void {
    if (!pdfTabIds.value.includes(paperId)) return;
    pdfViewerId.value = paperId;
    pdfViewerVisible.value = true;
  }

  function openPdfViewerWithRestore(paperId: string, view: PdfWindowViewState): void {
    if (typeof view.attachmentId === "string" && view.attachmentId) {
      setPdfAttachment(paperId, view.attachmentId);
    } else if (view.attachmentId === null) {
      setPdfAttachment(paperId, null);
    }
    pendingPdfRestore.value = {
      paperId,
      page: typeof view.page === "number" ? view.page : null,
      zoomPercent: typeof view.zoomPercent === "number" ? view.zoomPercent : null,
      fitWidth: Boolean(view.fitWidth),
      notesOpen: typeof view.notesOpen === "boolean" ? view.notesOpen : null,
      annotationId: typeof view.annotationId === "string" ? view.annotationId : null,
      anchorX: typeof view.anchorX === "number" ? view.anchorX : null,
      anchorY: typeof view.anchorY === "number" ? view.anchorY : null,
      token: ++pdfRestoreToken,
    };
    if (pdfViewerId.value !== paperId || !pdfViewerVisible.value) openPdfViewer(paperId);
  }

  function takePendingPdfRestore(paperId: string): PdfPendingRestore | null {
    const pending = pendingPdfRestore.value;
    if (!pending || pending.paperId !== paperId) return null;
    pendingPdfRestore.value = null;
    return pending;
  }

  function closePdfTab(paperId: string): void {
    const index = pdfTabIds.value.indexOf(paperId);
    if (index < 0) return;
    delete pdfAttachmentByPaper[paperId];
    const remaining = pdfTabIds.value.filter((id) => id !== paperId);
    pdfTabIds.value = remaining;
    if (pdfViewerId.value === paperId) {
      if (remaining.length) {
        pdfViewerId.value = remaining[Math.min(index, remaining.length - 1)];
      } else {
        pdfViewerId.value = null;
        pdfViewerVisible.value = false;
      }
    }
  }

  function closePdfViewer(): void {
    // 隐藏覆盖层但保留活动 PDF 与查看器实例，切换页面返回后不重新加载。
    pdfViewerVisible.value = false;
  }

  function setPageSize(value: number): void {
    if (!PAGE_SIZE_OPTIONS.includes(value as (typeof PAGE_SIZE_OPTIONS)[number])) return;
    pageSize.value = value;
    savePageSize(value);
  }

  return {
    toast,
    showHidden,
    currentPage,
    pdfViewerId,
    pdfViewerVisible,
    pdfTabIds,
    pdfAttachmentByPaper,
    pendingPdfRestore,
    pageSize,
    showToast,
    hideToast,
    setPdfAttachment,
    pdfAttachmentFor,
    openPdfViewer,
    openPdfViewerWithRestore,
    takePendingPdfRestore,
    activatePdfTab,
    closePdfTab,
    closePdfViewer,
    setPageSize,
  };
});
