import { describe, expect, it } from "vitest";
import { nextTick } from "vue";
import ConfirmDialog from "../../src/components/ui/ConfirmDialog.vue";
import { useConfirmStore } from "../../src/stores/confirm";
import { keydown, mountWithPinia, pointerdown } from "./helpers";
import { translate as t } from "../../src/i18n";

async function settle(): Promise<void> {
  await nextTick();
  await nextTick();
  await nextTick();
}

function dialogEl(): HTMLElement {
  const el = document.body.querySelector<HTMLElement>(".app-modal-dialog");
  if (!el) throw new Error("confirm dialog not rendered");
  return el;
}

describe("ConfirmDialog + confirm store", () => {
  it("asks a question and resolves true on accept", async () => {
    const { pinia } = mountWithPinia(ConfirmDialog);
    const confirm = useConfirmStore(pinia);

    const pending = confirm.ask("确实继续吗？");
    await settle();

    const dialog = dialogEl();
    expect(dialog.getAttribute("role")).toBe("alertdialog");
    expect(dialog.classList.contains("confirm-dialog")).toBe(true);
    expect(document.body.querySelector(".confirm-overlay")).not.toBeNull();
    expect(dialog.querySelector("#confirm-dialog-title")?.textContent).toBe(t("common.confirmTitle"));
    expect(dialog.querySelector("#confirm-dialog-message")?.textContent).toBe("确实继续吗？");
    const accept = dialog.querySelector<HTMLButtonElement>(".confirm-dialog-accept")!;
    const cancel = dialog.querySelector<HTMLButtonElement>(".confirm-dialog-cancel")!;
    expect(cancel.textContent).toBe(t("common.cancel"));
    expect(accept.textContent).toBe(t("common.confirm"));
    expect(accept.classList.contains("is-danger")).toBe(false);
    expect(document.activeElement).toBe(cancel);

    accept.click();
    await settle();
    await expect(pending).resolves.toBe(true);
    expect(document.body.querySelector(".app-modal-overlay")).toBeNull();
    expect(confirm.current).toBeNull();
  });

  it("renders custom labels and danger class and resolves false on cancel", async () => {
    const { pinia } = mountWithPinia(ConfirmDialog);
    const confirm = useConfirmStore(pinia);

    const pending = confirm.ask({
      title: "删除档案",
      message: "删除后无法恢复",
      confirmLabel: "删除",
      cancelLabel: "保留",
      danger: true,
    });
    await settle();

    const dialog = dialogEl();
    expect(dialog.querySelector("#confirm-dialog-title")?.textContent).toBe("删除档案");
    const accept = dialog.querySelector<HTMLButtonElement>(".confirm-dialog-accept")!;
    const cancel = dialog.querySelector<HTMLButtonElement>(".confirm-dialog-cancel")!;
    expect(accept.textContent).toBe("删除");
    expect(accept.classList.contains("is-danger")).toBe(true);
    expect(cancel.textContent).toBe("保留");

    cancel.click();
    await expect(pending).resolves.toBe(false);
    expect(document.body.querySelector(".app-modal-overlay")).toBeNull();
  });

  it("resolves false on Escape, overlay pointerdown and close button", async () => {
    const { pinia } = mountWithPinia(ConfirmDialog);
    const confirm = useConfirmStore(pinia);

    for (const dismiss of ["escape", "overlay", "button"] as const) {
      const pending = confirm.ask("确认吗？");
      await settle();
      if (dismiss === "escape") keydown(dialogEl(), "Escape");
      if (dismiss === "overlay") pointerdown(document.body.querySelector(".app-modal-overlay")!);
      if (dismiss === "button") dialogEl().querySelector<HTMLButtonElement>(".confirm-dialog-close")!.click();
      await settle();
      await expect(pending).resolves.toBe(false);
      expect(confirm.current).toBeNull();
    }
  });

  it("resolves a previous pending ask as false when a new ask arrives", async () => {
    const { pinia } = mountWithPinia(ConfirmDialog);
    const confirm = useConfirmStore(pinia);

    const first = confirm.ask("第一个");
    const second = confirm.ask("第二个");
    await settle();
    await expect(first).resolves.toBe(false);
    expect(dialogEl().querySelector("#confirm-dialog-message")?.textContent).toBe("第二个");

    confirm.accept();
    await expect(second).resolves.toBe(true);
  });

  it("accept and cancel are no-ops without a pending confirm", () => {
    const { pinia } = mountWithPinia(ConfirmDialog);
    const confirm = useConfirmStore(pinia);
    expect(confirm.current).toBeNull();
    expect(() => confirm.accept()).not.toThrow();
    expect(() => confirm.cancel()).not.toThrow();
  });

  it("cancels pending confirm on unmount", async () => {
    const { wrapper, pinia } = mountWithPinia(ConfirmDialog);
    const confirm = useConfirmStore(pinia);

    const pending = confirm.ask("卸载时取消");
    await settle();
    wrapper.unmount();
    await expect(pending).resolves.toBe(false);
    expect(confirm.current).toBeNull();
  });
});
