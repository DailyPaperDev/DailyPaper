import { defineStore } from "pinia";
import { reactive, ref } from "vue";
import type { ToastState } from "../types/api";

export const useUiStore = defineStore("ui", () => {
  const toast = reactive<ToastState>({ message: "", isError: false, visible: false });
  const showHidden = ref(false);
  const currentPage = ref("recommend");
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

  return { toast, showHidden, currentPage, showToast };
});
