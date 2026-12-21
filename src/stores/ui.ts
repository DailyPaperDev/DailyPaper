import { defineStore } from "pinia";
import { reactive, ref } from "vue";
import type { ToastState } from "../types/api";

const PAGE_SIZE_KEY = "dailypaper.pageSize";
export const PAGE_SIZE_OPTIONS = [10, 20, 50] as const;
export const DEFAULT_PAGE_SIZE = 10;

function loadPageSize(): number {
  try {
    const raw = window.localStorage.getItem(PAGE_SIZE_KEY);
    const parsed = Number(raw);
    if (PAGE_SIZE_OPTIONS.includes(parsed as (typeof PAGE_SIZE_OPTIONS)[number])) return parsed;
  } catch {
    // localStorage may be unavailable in private contexts.
  }
  return DEFAULT_PAGE_SIZE;
}

function savePageSize(value: number): void {
  try {
    window.localStorage.setItem(PAGE_SIZE_KEY, String(value));
  } catch {
    // ignore storage failures
  }
}

export const useUiStore = defineStore("ui", () => {
  const toast = reactive<ToastState>({ message: "", isError: false, visible: false });
  const showHidden = ref(false);
  const currentPage = ref("recommend");
  const pdfViewerId = ref<string | null>(null);
  const pdfViewerVisible = ref(false);
  const pdfTabIds = ref<string[]>([]);
  const pageSize = ref<number>(loadPageSize());
  let toastTimer: number | undefined;

  function showToast(message: string, isError = false): void {
    toast.message = message;
    toast.isError = isError;
    toast.visible = true;
    window.clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => {
      toast.visible = false;
    }, 2600);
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

  function closePdfTab(paperId: string): void {
    const index = pdfTabIds.value.indexOf(paperId);
    if (index < 0) return;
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
    pageSize,
    showToast,
    openPdfViewer,
    activatePdfTab,
    closePdfTab,
    closePdfViewer,
    setPageSize,
  };
});
