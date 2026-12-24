import { createPinia, setActivePinia } from "pinia";
import { beforeEach, describe, expect, it } from "vitest";
import { useConfirmStore } from "../../../src/stores/confirm";

beforeEach(() => {
  setActivePinia(createPinia());
});

describe("useConfirmStore", () => {
  it("normalizes string options and resolves true on accept", async () => {
    const store = useConfirmStore();
    const promise = store.ask("Delete this archive?");
    expect(store.current).toMatchObject({ message: "Delete this archive?", resolve: expect.any(Function) });
    expect(store.current?.title).toBeUndefined();

    store.accept();
    await expect(promise).resolves.toBe(true);
    expect(store.current).toBeNull();
  });

  it("preserves full options and resolves false on cancel", async () => {
    const store = useConfirmStore();
    const promise = store.ask({
      title: "Confirm",
      message: "Are you sure?",
      confirmLabel: "Yes",
      cancelLabel: "No",
      danger: true,
    });
    expect(store.current).toMatchObject({
      title: "Confirm",
      message: "Are you sure?",
      confirmLabel: "Yes",
      cancelLabel: "No",
      danger: true,
    });

    store.cancel();
    await expect(promise).resolves.toBe(false);
    expect(store.current).toBeNull();
  });

  it("resolves a pending confirmation as false when a new one opens", async () => {
    const store = useConfirmStore();
    const first = store.ask("First");
    const second = store.ask({ message: "Second" });
    await expect(first).resolves.toBe(false);
    expect(store.current?.message).toBe("Second");

    store.accept();
    await expect(second).resolves.toBe(true);
  });

  it("ignores accept and cancel when nothing is pending", () => {
    const store = useConfirmStore();
    expect(() => store.accept()).not.toThrow();
    expect(() => store.cancel()).not.toThrow();
    expect(store.current).toBeNull();
  });
});
