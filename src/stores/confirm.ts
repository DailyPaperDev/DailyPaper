import { defineStore } from "pinia";
import { shallowRef } from "vue";

export interface ConfirmOptions {
  title?: string;
  message: string;
  confirmLabel?: string;
  cancelLabel?: string;
  danger?: boolean;
}

interface PendingConfirm extends ConfirmOptions {
  resolve: (value: boolean) => void;
}

export const useConfirmStore = defineStore("confirm", () => {
  const current = shallowRef<PendingConfirm | null>(null);

  function ask(options: ConfirmOptions | string): Promise<boolean> {
    const previous = current.value;
    if (previous) {
      current.value = null;
      previous.resolve(false);
    }
    const normalized: ConfirmOptions = typeof options === "string" ? { message: options } : options;
    return new Promise<boolean>((resolve) => {
      current.value = { ...normalized, resolve };
    });
  }

  function accept(): void {
    const pending = current.value;
    if (!pending) return;
    current.value = null;
    pending.resolve(true);
  }

  function cancel(): void {
    const pending = current.value;
    if (!pending) return;
    current.value = null;
    pending.resolve(false);
  }

  return { current, ask, accept, cancel };
});
