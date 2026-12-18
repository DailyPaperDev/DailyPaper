import { defineStore } from "pinia";
import { reactive, ref } from "vue";
import type { ToastState } from "../types/api";

export const useUiStore = defineStore("ui", () => {
  const toast = reactive<ToastState>({ message: "", isError: false, visible: false });
  const showHidden = ref(false);
  const currentPage = ref("recommend");
  const pdfViewerId = ref<string | null>(null);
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
    pdfViewerId.value = paperId;
  }

  function closePdfViewer(): void {
    pdfViewerId.value = null;
  }

  return { toast, showHidden, currentPage, pdfViewerId, showToast, openPdfViewer, closePdfViewer };
});
