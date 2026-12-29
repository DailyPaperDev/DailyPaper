import { flushPromises } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import { beforeEach, describe, expect, it, vi } from "vitest";

const hoisted = vi.hoisted(() => ({
  getStatus: null as any,
  changeDir: null as any,
  complete: null as any,
}));

vi.mock("../../../src/services/setup", () => ({
  getSetupStatusApi: (...args: unknown[]) => hoisted.getStatus(...args),
  changeDataDirApi: (...args: unknown[]) => hoisted.changeDir(...args),
  completeOnboardingApi: (...args: unknown[]) => hoisted.complete(...args),
}));

import { translate as t } from "../../../src/i18n";
import { useOnboardingStore } from "../../../src/stores/onboarding";
import { useUiStore } from "../../../src/stores/ui";
import { deferred, makeSetupStatus } from "../helpers";

beforeEach(() => {
  window.localStorage.clear();
  setActivePinia(createPinia());
  hoisted.getStatus = vi.fn();
  hoisted.changeDir = vi.fn();
  hoisted.complete = vi.fn();
});

describe("useOnboardingStore load and refresh", () => {
  it("loads first-run status once and activates onboarding", async () => {
    hoisted.getStatus.mockResolvedValue(makeSetupStatus({ firstRun: true, dataDir: "/data" }));
    const store = useOnboardingStore();
    expect(store.loaded).toBe(false);
    expect(store.active).toBe(false);

    await store.load();
    expect(store.loaded).toBe(true);
    expect(store.active).toBe(true);
    expect(store.status).toEqual(makeSetupStatus({ firstRun: true, dataDir: "/data" }));
    expect(hoisted.getStatus).toHaveBeenCalledTimes(1);

    await store.load();
    expect(hoisted.getStatus).toHaveBeenCalledTimes(1);
  });

  it("does not activate onboarding on normal launches", async () => {
    hoisted.getStatus.mockResolvedValue(makeSetupStatus({ firstRun: false }));
    const store = useOnboardingStore();
    await store.load();
    expect(store.loaded).toBe(true);
    expect(store.active).toBe(false);
  });

  it("shares the in-flight load promise across concurrent calls", async () => {
    const pending = deferred<ReturnType<typeof makeSetupStatus>>();
    hoisted.getStatus.mockReturnValue(pending.promise);
    const store = useOnboardingStore();

    const first = store.load();
    const second = store.load();
    await flushPromises();
    expect(hoisted.getStatus).toHaveBeenCalledTimes(1);
    expect(store.loaded).toBe(false);

    pending.resolve(makeSetupStatus({ firstRun: true }));
    await Promise.all([first, second]);
    expect(store.loaded).toBe(true);
    expect(store.active).toBe(true);
  });

  it("reports refresh errors triggered by opening replay", async () => {
    hoisted.getStatus.mockRejectedValue(new Error("backend offline"));
    const store = useOnboardingStore();
    const ui = useUiStore();
    store.open(2);
    await flushPromises();

    const expected = t("stores.onboarding.readStateFailed", { error: "backend offline" });
    expect(store.lastError).toBe(expected);
    expect(ui.toast).toMatchObject({ visible: true, isError: true, message: expected });
  });

  it("clears the last error after a successful subsequent refresh", async () => {
    hoisted.getStatus.mockRejectedValueOnce(new Error("temporary"));
    const store = useOnboardingStore();
    await store.load();
    expect(store.lastError).not.toBe("");

    hoisted.getStatus.mockResolvedValueOnce(makeSetupStatus({ dataDir: "/fresh" }));
    store.open(1);
    await flushPromises();
    expect(store.lastError).toBe("");
    expect(store.status?.dataDir).toBe("/fresh");
  });

  it("still marks itself loaded when the initial status read fails", async () => {
    hoisted.getStatus.mockRejectedValue(new Error("offline"));
    const store = useOnboardingStore();
    await store.load();
    expect(store.loaded).toBe(true);
    expect(store.active).toBe(false);
    expect(store.lastError).not.toBe("");
  });
});

describe("useOnboardingStore step navigation and replay", () => {
  it("opens at a clamped step with collection state and refreshes status", async () => {
    hoisted.getStatus.mockResolvedValue(makeSetupStatus());
    const store = useOnboardingStore();
    store.open(2, true);
    expect(store.active).toBe(true);
    expect(store.step).toBe(2);
    expect(store.collectionStarted).toBe(true);
    await flushPromises();
    expect(hoisted.getStatus).toHaveBeenCalledTimes(1);

    store.open(0);
    expect(store.step).toBe(1);
    expect(store.collectionStarted).toBe(false);
    store.open(99, true);
    expect(store.step).toBe(5);
    expect(store.collectionStarted).toBe(true);
  });

  it("clamps go() to the valid step range and updates collection state", () => {
    const store = useOnboardingStore();
    store.go(0);
    expect(store.step).toBe(1);
    store.go(3);
    expect(store.step).toBe(3);
    store.go(10);
    expect(store.step).toBe(5);

    store.setCollectionStarted();
    expect(store.collectionStarted).toBe(true);
    store.setCollectionStarted(false);
    expect(store.collectionStarted).toBe(false);
  });

  it("closes replay and resets step state", async () => {
    hoisted.getStatus.mockResolvedValue(makeSetupStatus());
    const store = useOnboardingStore();
    store.open(3, true);
    await flushPromises();
    store.closeReplay();
    expect(store.active).toBe(false);
    expect(store.step).toBe(1);
    expect(store.collectionStarted).toBe(false);
  });

  it("does not close a first-run onboarding that was not a replay", async () => {
    hoisted.getStatus.mockResolvedValue(makeSetupStatus({ firstRun: true }));
    const store = useOnboardingStore();
    await store.load();
    expect(store.active).toBe(true);
    store.closeReplay();
    expect(store.active).toBe(true);
  });
});

describe("useOnboardingStore saveDataDir", () => {
  it("switches the data directory and shows a success toast", async () => {
    const pending = deferred<ReturnType<typeof makeSetupStatus> & { changed: boolean }>();
    hoisted.changeDir.mockReturnValue(pending.promise);
    const store = useOnboardingStore();
    const ui = useUiStore();

    const promise = store.saveDataDir("D:\\papers");
    expect(store.saving).toBe(true);
    pending.resolve({ ...makeSetupStatus({ dataDir: "\\\\?\\D:\\papers" }), changed: true });
    await expect(promise).resolves.toBe(true);
    expect(store.saving).toBe(false);
    expect(store.status?.dataDir).toBe("\\\\?\\D:\\papers");
    expect(ui.toast).toMatchObject({
      visible: true,
      isError: false,
      message: t("stores.onboarding.dataDirSwitched", { path: "D:\\papers" }),
    });
  });

  it("suppresses the toast for quiet or unchanged saves", async () => {
    hoisted.changeDir.mockResolvedValue({ ...makeSetupStatus({ dataDir: "/same" }), changed: false });
    const store = useOnboardingStore();
    const ui = useUiStore();
    await store.saveDataDir("/same");
    expect(ui.toast.visible).toBe(false);

    hoisted.changeDir.mockResolvedValue({ ...makeSetupStatus({ dataDir: "/quiet" }), changed: true });
    await store.saveDataDir("/quiet", true);
    expect(ui.toast.visible).toBe(false);
  });

  it("reports data directory migration failures", async () => {
    hoisted.changeDir.mockRejectedValue(new Error("permission denied"));
    const store = useOnboardingStore();
    const ui = useUiStore();

    await expect(store.saveDataDir("/root/data")).resolves.toBe(false);
    const expected = t("stores.onboarding.dataDirFailed", { error: "permission denied" });
    expect(store.lastError).toBe(expected);
    expect(store.saving).toBe(false);
    expect(ui.toast).toMatchObject({ visible: true, isError: true, message: expected });
  });
});

describe("useOnboardingStore complete", () => {
  it("completes onboarding and resets replay state", async () => {
    hoisted.getStatus.mockResolvedValue(makeSetupStatus());
    hoisted.complete.mockResolvedValue(makeSetupStatus({ firstRun: false, dataDir: "/done" }));
    const store = useOnboardingStore();
    store.open(3, true);
    await flushPromises();

    await store.complete(false);
    expect(hoisted.complete).toHaveBeenCalledWith(false);
    expect(store.active).toBe(false);
    expect(store.step).toBe(1);
    expect(store.collectionStarted).toBe(false);
    expect(store.status?.dataDir).toBe("/done");
    expect(store.saving).toBe(false);

    // A replay that was closed cannot be reopened by closeReplay.
    store.closeReplay();
    expect(store.active).toBe(false);
  });

  it("passes the skipped flag and reports failures", async () => {
    hoisted.complete.mockResolvedValueOnce(makeSetupStatus());
    const store = useOnboardingStore();
    await store.complete(true);
    expect(hoisted.complete).toHaveBeenLastCalledWith(true);

    hoisted.complete.mockRejectedValueOnce(new Error("write failed"));
    store.open(2, true);
    await store.complete(false);
    const expected = t("stores.onboarding.saveStateFailed", { error: "write failed" });
    expect(store.lastError).toBe(expected);
    expect(store.saving).toBe(false);
    expect(store.active).toBe(true);
  });
});
