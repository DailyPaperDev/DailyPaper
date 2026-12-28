import { flushPromises } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const hoisted = vi.hoisted(() => ({
  getStatus: null as any,
  onProgress: null as any,
  triggerCollect: null as any,
  getJournals: null as any,
  saveJournals: null as any,
  getArxivCategories: null as any,
  saveArxivCategories: null as any,
  getBiorxivCategories: null as any,
  saveBiorxivCategories: null as any,
  saveSchedule: null as any,
  checkForUpdates: null as any,
  progressHandler: null as ((progress: any) => void) | null,
  unlisten: null as any,
}));

vi.mock("../../../src/services/collector", () => ({
  getCollectorStatusApi: (...args: unknown[]) => hoisted.getStatus(...args),
  onCollectorProgressApi: (...args: unknown[]) => hoisted.onProgress(...args),
  triggerCollectApi: (...args: unknown[]) => hoisted.triggerCollect(...args),
  getCollectorJournalsApi: (...args: unknown[]) => hoisted.getJournals(...args),
  saveCollectorJournalsApi: (...args: unknown[]) => hoisted.saveJournals(...args),
  getCollectorArxivCategoriesApi: (...args: unknown[]) => hoisted.getArxivCategories(...args),
  saveCollectorArxivCategoriesApi: (...args: unknown[]) => hoisted.saveArxivCategories(...args),
  getCollectorBiorxivCategoriesApi: (...args: unknown[]) => hoisted.getBiorxivCategories(...args),
  saveCollectorBiorxivCategoriesApi: (...args: unknown[]) => hoisted.saveBiorxivCategories(...args),
  saveCollectorScheduleApi: (...args: unknown[]) => hoisted.saveSchedule(...args),
}));

vi.mock("../../../src/stores/app", () => ({
  useAppStore: () => ({
    checkForUpdates: (...args: unknown[]) => hoisted.checkForUpdates(...args),
  }),
}));

import { translate as t } from "../../../src/i18n";
import { useCollectorStore } from "../../../src/stores/collector";
import { useUiStore } from "../../../src/stores/ui";
import type { CollectorProgress } from "../../../src/types/api";
import {
  deferred,
  makeCollectorArxivCategories,
  makeCollectorBiorxivCategories,
  makeCollectorJournals,
  makeCollectorStatus,
} from "../helpers";

function progress(overrides: Partial<CollectorProgress> = {}): CollectorProgress {
  return {
    active: false,
    message: "",
    percent: 0,
    sources: [],
    ...overrides,
  };
}

async function flushMicro(): Promise<void> {
  for (let index = 0; index < 8; index += 1) await Promise.resolve();
}

beforeEach(() => {
  window.localStorage.clear();
  setActivePinia(createPinia());
  hoisted.getStatus = vi.fn().mockResolvedValue(makeCollectorStatus());
  hoisted.unlisten = vi.fn();
  hoisted.progressHandler = null;
  hoisted.onProgress = vi.fn(async (handler: (value: CollectorProgress) => void) => {
    hoisted.progressHandler = handler;
    return hoisted.unlisten;
  });
  hoisted.triggerCollect = vi.fn();
  hoisted.getJournals = vi.fn();
  hoisted.saveJournals = vi.fn();
  hoisted.getArxivCategories = vi.fn();
  hoisted.saveArxivCategories = vi.fn();
  hoisted.getBiorxivCategories = vi.fn();
  hoisted.saveBiorxivCategories = vi.fn();
  hoisted.saveSchedule = vi.fn();
  hoisted.checkForUpdates = vi.fn().mockResolvedValue(undefined);
});

afterEach(() => {
  vi.useRealTimers();
});

describe("useCollectorStore listener and status refresh", () => {
  it("subscribes to progress events once and unsubscribes when disposed", async () => {
    const store = useCollectorStore();
    await flushPromises();
    expect(hoisted.onProgress).toHaveBeenCalledTimes(1);
    expect(hoisted.progressHandler).toBeTypeOf("function");

    await store.refresh();
    expect(hoisted.onProgress).toHaveBeenCalledTimes(1);
    expect(hoisted.getStatus).toHaveBeenCalledTimes(1);

    store.$dispose();
    expect(hoisted.unlisten).toHaveBeenCalledTimes(1);
  });

  it("falls back gracefully when the progress listener cannot be registered", async () => {
    hoisted.onProgress.mockRejectedValueOnce(new Error("event bridge unavailable"));
    hoisted.getStatus.mockResolvedValueOnce(makeCollectorStatus({ running: false }));
    const store = useCollectorStore();
    await flushPromises();

    await store.refresh();
    expect(hoisted.getStatus).toHaveBeenCalledTimes(1);
    expect(store.status?.running).toBe(false);
  });

  it("applies status, progress, failure lists and localized schedule summaries", async () => {
    hoisted.getStatus.mockResolvedValueOnce(makeCollectorStatus({
      running: true,
      progress: progress({ active: true, message: "Collecting papers", percent: 40 }),
      lastReport: {
        sources: [
          { source: "europepmc", ok: true, error: null },
          { source: "pubmed", ok: false, error: "timeout" },
        ],
      },
    }));
    const store = useCollectorStore();
    await store.refresh();

    expect(store.running).toBe(true);
    expect(store.progress?.percent).toBe(40);
    expect(store.percent).toBe(40);
    expect(store.progressMessage).toBe("Collecting papers");
    expect(store.failedSources.map((source) => source.source)).toEqual(["pubmed"]);
    expect(store.scheduleSummary).toBe(t("stores.collector.scheduleDaily", { times: "06:00" }));
    expect(store.schedule).toEqual({
      enabled: true,
      times: ["06:00"],
      scheduledHour: 6,
      nextRunAt: null,
    });
  });

  it("computes percent and messages for idle and completed states", async () => {
    const store = useCollectorStore();
    expect(store.percent).toBe(0);
    expect(store.progressMessage).toBe("");

    hoisted.getStatus.mockResolvedValueOnce(makeCollectorStatus({
      running: false,
      progress: null,
      lastReport: { sources: [] },
    }));
    await store.refresh();
    expect(store.percent).toBe(100);
    expect(store.progressMessage).toBe("");

    hoisted.getStatus.mockResolvedValueOnce(makeCollectorStatus({
      running: true,
      progress: null,
    }));
    await store.refresh();
    expect(store.percent).toBe(0);
    expect(store.progressMessage).toBe(t("stores.collector.collecting"));
  });

  it("uses configured schedules and summary edge cases", async () => {
    const store = useCollectorStore();
    hoisted.getStatus.mockResolvedValueOnce(makeCollectorStatus({
      enabled: false,
      schedule: { enabled: false, times: ["06:00", "18:00"], nextRunAt: null },
    }));
    await store.refresh();
    expect(store.scheduleSummary).toBe(t("stores.collector.scheduleOff"));

    hoisted.getStatus.mockResolvedValueOnce(makeCollectorStatus({
      enabled: true,
      schedule: { enabled: true, times: ["06:00", "18:00"], nextRunAt: null },
    }));
    await store.refresh();
    expect(store.scheduleSummary).toBe(t("stores.collector.scheduleDaily", { times: "06:00、18:00" }));

    hoisted.getStatus.mockResolvedValueOnce(makeCollectorStatus({
      enabled: true,
      schedule: { enabled: true, times: [], nextRunAt: null },
    }));
    await store.refresh();
    expect(store.scheduleSummary).toBe(t("stores.collector.scheduleUnset"));
  });

  it("reports status read failures only for non-silent refreshes", async () => {
    hoisted.getStatus.mockRejectedValue(new Error("backend offline"));
    const store = useCollectorStore();
    const ui = useUiStore();

    await store.refresh(true);
    expect(ui.toast.visible).toBe(false);
    expect(store.status).toBeNull();

    await store.refresh();
    expect(ui.toast).toMatchObject({
      visible: true,
      isError: true,
      message: t("stores.collector.readStatusFailed", { error: "backend offline" }),
    });
  });

  it("uses schedule defaults from config when the backend omits them", async () => {
    hoisted.getStatus.mockResolvedValueOnce(makeCollectorStatus({
      enabled: true,
      schedule: undefined,
      nextRunAt: "2026-03-02T06:00:00Z",
    }));
    const store = useCollectorStore();
    await store.refresh();
    expect(store.schedule).toEqual({
      enabled: true,
      times: ["06:00"],
      nextRunAt: "2026-03-02T06:00:00Z",
    });
  });
});

describe("useCollectorStore journals", () => {
  it("loads available journals and selection helpers", async () => {
    hoisted.getJournals.mockResolvedValueOnce(makeCollectorJournals());
    const store = useCollectorStore();
    await store.refreshJournals();
    expect(store.availableJournals).toEqual(["Nature", "Science", "Cell"]);
    expect(store.selectedJournals).toEqual(["Nature"]);
    expect(store.journalGroups).toEqual({ core: ["Nature", "Science"], extended: ["Cell"] });

    store.selectAll();
    expect(store.selectedJournals).toEqual(["Nature", "Science", "Cell"]);
    store.selectCore();
    expect(store.selectedJournals).toEqual(["Nature", "Science"]);
    store.clearJournals();
    expect(store.selectedJournals).toEqual([]);
  });

  it("falls back to the full available list when groups are missing", async () => {
    hoisted.getJournals.mockResolvedValueOnce(makeCollectorJournals({ groups: undefined }));
    const store = useCollectorStore();
    await store.refreshJournals();
    expect(store.journalGroups).toEqual({
      core: ["Nature", "Science", "Cell"],
      extended: [],
    });
  });

  it("reports journal read failures", async () => {
    hoisted.getJournals.mockRejectedValueOnce(new Error("read failed"));
    const store = useCollectorStore();
    const ui = useUiStore();
    await store.refreshJournals();
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("stores.collector.readJournalsFailed", { error: "read failed" }),
    });
  });

  it("requires at least one selected journal and saves the selection", async () => {
    const store = useCollectorStore();
    const ui = useUiStore();
    store.clearJournals();
    await expect(store.saveJournals()).resolves.toBe(false);
    expect(hoisted.saveJournals).not.toHaveBeenCalled();
    expect(ui.toast).toMatchObject({ isError: true, message: t("stores.collector.atLeastOneJournal") });

    store.selectedJournals = ["Nature", "Cell"];
    hoisted.saveJournals.mockResolvedValueOnce(makeCollectorJournals({
      selected: ["Nature", "Cell"],
      groups: { core: ["Nature"], extended: ["Cell"] },
    }));
    ui.hideToast();
    await expect(store.saveJournals()).resolves.toBe(true);
    expect(hoisted.saveJournals).toHaveBeenCalledWith(["Nature", "Cell"]);
    expect(store.selectedJournals).toEqual(["Nature", "Cell"]);
    expect(store.journalGroups).toEqual({ core: ["Nature"], extended: ["Cell"] });
    expect(ui.toast).toMatchObject({
      isError: false,
      message: t("stores.collector.journalsSaved", { count: 2 }),
    });

    ui.hideToast();
    hoisted.saveJournals.mockResolvedValueOnce(makeCollectorJournals({ selected: ["Nature"] }));
    await expect(store.saveJournals(true)).resolves.toBe(true);
    expect(ui.toast.visible).toBe(false);
  });

  it("reports journal save failures", async () => {
    hoisted.saveJournals.mockRejectedValueOnce(new Error("write failed"));
    const store = useCollectorStore();
    const ui = useUiStore();
    store.selectedJournals = ["Nature"];
    await expect(store.saveJournals()).resolves.toBe(false);
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("stores.collector.saveJournalsFailed", { error: "write failed" }),
    });
  });
});

describe("useCollectorStore arXiv categories", () => {
  it("loads groups, supports fallback grouping and restores defaults", async () => {
    hoisted.getArxivCategories.mockResolvedValueOnce(makeCollectorArxivCategories());
    const store = useCollectorStore();
    await store.refreshArxivCategories();
    expect(store.availableArxivCategories).toEqual([
      "cs.LG", "cs.CV", "stat.ML", "q-bio.GN",
    ]);
    expect(store.selectedArxivCategories).toEqual(["cs.LG", "q-bio.GN"]);
    expect(store.arxivCategoryGroups).toEqual([
      { id: "cs", categories: ["cs.LG", "cs.CV"] },
      { id: "stat", categories: ["stat.ML"] },
      { id: "q-bio", categories: ["q-bio.GN"] },
    ]);
    expect(store.maxSelectedArxivCategories).toBe(20);

    store.selectedArxivCategories = ["cs.CV"];
    store.restoreDefaultArxivCategories();
    expect(store.selectedArxivCategories).toEqual(["cs.LG", "q-bio.GN"]);

    hoisted.getArxivCategories.mockResolvedValueOnce(makeCollectorArxivCategories({
      groups: [],
    }));
    await store.refreshArxivCategories();
    expect(store.arxivCategoryGroups).toEqual([
      { id: "all", categories: ["cs.LG", "cs.CV", "stat.ML", "q-bio.GN"] },
    ]);
  });

  it("requires at least one selected category and saves the selection", async () => {
    const store = useCollectorStore();
    const ui = useUiStore();
    store.selectedArxivCategories = [];
    await expect(store.saveArxivCategories()).resolves.toBe(false);
    expect(hoisted.saveArxivCategories).not.toHaveBeenCalled();
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("stores.collector.atLeastOneArxivCategory"),
    });

    store.selectedArxivCategories = ["cs.CV", "stat.ML"];
    hoisted.saveArxivCategories.mockResolvedValueOnce(makeCollectorArxivCategories({
      selected: ["cs.CV", "stat.ML"],
      modified: true,
    }));
    ui.hideToast();
    await expect(store.saveArxivCategories()).resolves.toBe(true);
    expect(hoisted.saveArxivCategories).toHaveBeenCalledWith(["cs.CV", "stat.ML"]);
    expect(store.selectedArxivCategories).toEqual(["cs.CV", "stat.ML"]);
    expect(ui.toast).toMatchObject({
      isError: false,
      message: t("stores.collector.arxivCategoriesSaved", { count: 2 }),
    });

    ui.hideToast();
    hoisted.saveArxivCategories.mockResolvedValueOnce(makeCollectorArxivCategories({
      selected: ["cs.CV", "stat.ML"],
      modified: true,
    }));
    await expect(store.saveArxivCategories(true)).resolves.toBe(true);
    expect(ui.toast.visible).toBe(false);
  });

  it("reports read and save failures", async () => {
    const store = useCollectorStore();
    const ui = useUiStore();
    hoisted.getArxivCategories.mockRejectedValueOnce(new Error("read failed"));
    await store.refreshArxivCategories();
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("stores.collector.readArxivCategoriesFailed", { error: "read failed" }),
    });

    ui.hideToast();
    store.selectedArxivCategories = ["cs.LG"];
    hoisted.saveArxivCategories.mockRejectedValueOnce(new Error("write failed"));
    await expect(store.saveArxivCategories()).resolves.toBe(false);
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("stores.collector.saveArxivCategoriesFailed", { error: "write failed" }),
    });
  });
});

describe("useCollectorStore bioRxiv categories", () => {
  const defaults = [
    "Bioinformatics",
    "Genomics",
    "Genetics",
    "Molecular Biology",
    "Cell Biology",
  ];

  it("loads subject areas, supports fallback grouping and restores defaults", async () => {
    hoisted.getBiorxivCategories.mockResolvedValueOnce(makeCollectorBiorxivCategories());
    const store = useCollectorStore();
    await store.refreshBiorxivCategories();
    expect(store.availableBiorxivCategories).toEqual(defaults);
    expect(store.selectedBiorxivCategories).toEqual(defaults);
    expect(store.biorxivCategoryGroups).toEqual([
      { id: "all", categories: defaults },
    ]);
    expect(store.maxSelectedBiorxivCategories).toBe(27);

    store.selectedBiorxivCategories = ["Cell Biology"];
    store.restoreDefaultBiorxivCategories();
    expect(store.selectedBiorxivCategories).toEqual(defaults);

    hoisted.getBiorxivCategories.mockResolvedValueOnce(makeCollectorBiorxivCategories({
      groups: [],
    }));
    await store.refreshBiorxivCategories();
    expect(store.biorxivCategoryGroups).toEqual([
      { id: "all", categories: defaults },
    ]);
  });

  it("requires at least one selected category and saves the selection", async () => {
    const store = useCollectorStore();
    const ui = useUiStore();
    store.selectedBiorxivCategories = [];
    await expect(store.saveBiorxivCategories()).resolves.toBe(false);
    expect(hoisted.saveBiorxivCategories).not.toHaveBeenCalled();
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("stores.collector.atLeastOneBiorxivCategory"),
    });

    store.selectedBiorxivCategories = ["Genomics", "Cell Biology"];
    hoisted.saveBiorxivCategories.mockResolvedValueOnce(makeCollectorBiorxivCategories({
      selected: ["Genomics", "Cell Biology"],
      modified: true,
    }));
    ui.hideToast();
    await expect(store.saveBiorxivCategories()).resolves.toBe(true);
    expect(hoisted.saveBiorxivCategories).toHaveBeenCalledWith(["Genomics", "Cell Biology"]);
    expect(store.selectedBiorxivCategories).toEqual(["Genomics", "Cell Biology"]);
    expect(ui.toast).toMatchObject({
      isError: false,
      message: t("stores.collector.biorxivCategoriesSaved", { count: 2 }),
    });

    ui.hideToast();
    hoisted.saveBiorxivCategories.mockResolvedValueOnce(makeCollectorBiorxivCategories({
      selected: ["Genomics", "Cell Biology"],
      modified: true,
    }));
    await expect(store.saveBiorxivCategories(true)).resolves.toBe(true);
    expect(ui.toast.visible).toBe(false);
  });

  it("reports read and save failures", async () => {
    const store = useCollectorStore();
    const ui = useUiStore();
    hoisted.getBiorxivCategories.mockRejectedValueOnce(new Error("read failed"));
    await store.refreshBiorxivCategories();
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("stores.collector.readBiorxivCategoriesFailed", { error: "read failed" }),
    });

    ui.hideToast();
    store.selectedBiorxivCategories = ["Genomics"];
    hoisted.saveBiorxivCategories.mockRejectedValueOnce(new Error("write failed"));
    await expect(store.saveBiorxivCategories()).resolves.toBe(false);
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("stores.collector.saveBiorxivCategoriesFailed", { error: "write failed" }),
    });
  });
});

describe("useCollectorStore schedule", () => {
  it("saves schedule changes into an existing status", async () => {
    hoisted.getStatus.mockResolvedValueOnce(makeCollectorStatus());
    hoisted.saveSchedule.mockResolvedValueOnce({
      ok: true,
      enabled: true,
      times: ["07:30", "19:00"],
      scheduledHour: 7,
      nextRunAt: "2026-03-02T07:30:00Z",
    });
    const store = useCollectorStore();
    await store.refresh();
    const ui = useUiStore();

    await expect(store.saveSchedule(["07:30", "19:00"], true)).resolves.toBe(true);
    expect(hoisted.saveSchedule).toHaveBeenCalledWith(["07:30", "19:00"], true);
    expect(store.status).toMatchObject({
      enabled: true,
      scheduledHour: 7,
      nextRunAt: "2026-03-02T07:30:00Z",
      schedule: {
        enabled: true,
        times: ["07:30", "19:00"],
        scheduledHour: 7,
        nextRunAt: "2026-03-02T07:30:00Z",
      },
    });
    expect(ui.toast).toMatchObject({
      isError: false,
      message: t("stores.collector.scheduleSaved", { times: "07:30、19:00" }),
    });
  });

  it("refreshes status when saving a schedule before status is loaded", async () => {
    hoisted.saveSchedule.mockResolvedValueOnce({
      ok: true,
      enabled: false,
      times: ["06:00"],
      scheduledHour: 6,
      nextRunAt: null,
    });
    hoisted.getStatus.mockResolvedValueOnce(makeCollectorStatus({ enabled: false }));
    const store = useCollectorStore();
    const ui = useUiStore();

    await expect(store.saveSchedule(["06:00"], false, true)).resolves.toBe(true);
    expect(hoisted.getStatus).toHaveBeenCalledTimes(1);
    expect(store.status?.enabled).toBe(false);
    expect(ui.toast.visible).toBe(false);
  });

  it("reports schedule save failures", async () => {
    hoisted.saveSchedule.mockRejectedValueOnce(new Error("invalid time"));
    hoisted.getStatus.mockResolvedValueOnce(makeCollectorStatus());
    const store = useCollectorStore();
    await store.refresh();
    const ui = useUiStore();
    await expect(store.saveSchedule(["25:00"], true)).resolves.toBe(false);
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("stores.collector.saveScheduleFailed", { error: "invalid time" }),
    });
  });
});

describe("useCollectorStore trigger and progress handling", () => {
  it("starts collection with a range and shows the apply/preview toast", async () => {
    hoisted.getStatus.mockResolvedValueOnce(makeCollectorStatus());
    hoisted.triggerCollect.mockResolvedValueOnce({ running: true });
    const store = useCollectorStore();
    await store.refresh();
    const ui = useUiStore();
    const range = { days: 7 };

    await expect(store.trigger(true, range)).resolves.toBe(true);
    expect(hoisted.triggerCollect).toHaveBeenCalledWith(true, null, range);
    expect(store.status?.running).toBe(true);
    expect(ui.toast).toMatchObject({ isError: false, message: t("stores.collector.started") });
  });

  it("shows the preview toast and forwards custom date ranges", async () => {
    hoisted.getStatus.mockResolvedValueOnce(makeCollectorStatus());
    hoisted.triggerCollect.mockResolvedValueOnce({ running: true });
    const store = useCollectorStore();
    await store.refresh();
    const ui = useUiStore();

    const range = { since: "2026-01-01", until: "2026-01-07" };
    await expect(store.trigger(false, range)).resolves.toBe(true);
    expect(hoisted.triggerCollect).toHaveBeenCalledWith(false, null, range);
    expect(ui.toast).toMatchObject({ isError: false, message: t("stores.collector.startedPreview") });
  });

  it("refreshes status after triggering when status or run state is missing", async () => {
    hoisted.triggerCollect.mockResolvedValueOnce({ running: true });
    hoisted.getStatus.mockResolvedValueOnce(makeCollectorStatus({ running: true }));
    const store = useCollectorStore();

    await expect(store.trigger(true)).resolves.toBe(true);
    expect(hoisted.getStatus).toHaveBeenCalledTimes(1);
    expect(store.status?.running).toBe(true);

    hoisted.getStatus.mockResolvedValueOnce(makeCollectorStatus({ running: false }));
    await store.refresh();
    expect(hoisted.getStatus).toHaveBeenCalledTimes(2);

    hoisted.triggerCollect.mockResolvedValueOnce({ running: false });
    hoisted.getStatus.mockResolvedValueOnce(makeCollectorStatus({ running: false }));
    await expect(store.trigger(true)).resolves.toBe(true);
    expect(hoisted.getStatus).toHaveBeenCalledTimes(3);
  });

  it("refuses to trigger while a collection is already running", async () => {
    hoisted.getStatus.mockResolvedValueOnce(makeCollectorStatus({ running: true }));
    const store = useCollectorStore();
    await store.refresh();
    const ui = useUiStore();

    await expect(store.trigger(true)).resolves.toBe(false);
    expect(hoisted.triggerCollect).not.toHaveBeenCalled();
    expect(ui.toast).toMatchObject({ isError: true, message: t("stores.collector.alreadyRunning") });
  });

  it("reports trigger failures", async () => {
    hoisted.getStatus.mockResolvedValueOnce(makeCollectorStatus());
    hoisted.triggerCollect.mockRejectedValueOnce(new Error("backend busy"));
    const store = useCollectorStore();
    await store.refresh();
    const ui = useUiStore();

    await expect(store.trigger(true)).resolves.toBe(false);
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("stores.collector.startFailed", { error: "backend busy" }),
    });
  });

  it("merges active progress events into an existing status", async () => {
    hoisted.getStatus.mockResolvedValueOnce(makeCollectorStatus({ running: false }));
    const store = useCollectorStore();
    await store.refresh();
    expect(hoisted.progressHandler).toBeTypeOf("function");

    hoisted.progressHandler?.(progress({ active: true, message: "Fetching", percent: 30 }));
    expect(store.status).toMatchObject({
      running: true,
      progress: { active: true, message: "Fetching", percent: 30 },
    });
    expect(store.running).toBe(true);
    expect(store.percent).toBe(30);
  });

  it("refreshes status when an active event arrives before status is loaded", async () => {
    hoisted.getStatus.mockResolvedValueOnce(makeCollectorStatus({ running: true }));
    const store = useCollectorStore();
    await flushPromises();
    expect(store.status).toBeNull();

    hoisted.progressHandler?.(progress({ active: true, message: "Starting", percent: 5 }));
    await flushPromises();
    expect(hoisted.getStatus).toHaveBeenCalledTimes(1);
    expect(store.status?.running).toBe(true);
  });

  it("finalizes an inactive run after 120ms and checks for updates once", async () => {
    hoisted.getStatus.mockResolvedValue(makeCollectorStatus({ running: false }));
    const store = useCollectorStore();
    await store.refresh();
    expect(hoisted.progressHandler).toBeTypeOf("function");
    vi.useFakeTimers();

    hoisted.progressHandler?.(progress({ active: false, message: "Done", percent: 100 }));
    expect(store.running).toBe(false);
    await flushMicro();
    expect(hoisted.getStatus).toHaveBeenCalledTimes(1);

    await vi.advanceTimersByTimeAsync(119);
    expect(hoisted.getStatus).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(1);
    await flushMicro();
    expect(hoisted.getStatus).toHaveBeenCalledTimes(2);
    expect(hoisted.checkForUpdates).toHaveBeenCalledTimes(1);
    expect(hoisted.checkForUpdates).toHaveBeenCalledWith(true);

    // A second inactive event in the same run does not re-check updates.
    hoisted.progressHandler?.(progress({ active: false, message: "Done again" }));
    await vi.advanceTimersByTimeAsync(120);
    await flushMicro();
    expect(hoisted.checkForUpdates).toHaveBeenCalledTimes(1);

    // An active event resets the finalized guard for the next run.
    hoisted.progressHandler?.(progress({ active: true, message: "Next", percent: 10 }));
    hoisted.progressHandler?.(progress({ active: false, message: "Done", percent: 100 }));
    await vi.advanceTimersByTimeAsync(120);
    await flushMicro();
    expect(hoisted.checkForUpdates).toHaveBeenCalledTimes(2);
  });

  it("cancels a pending finalize timer when a new active event arrives", async () => {
    hoisted.getStatus.mockResolvedValue(makeCollectorStatus({ running: false }));
    const store = useCollectorStore();
    await store.refresh();
    vi.useFakeTimers();

    hoisted.progressHandler?.(progress({ active: false }));
    await vi.advanceTimersByTimeAsync(60);
    hoisted.progressHandler?.(progress({ active: true, message: "Resumed", percent: 50 }));
    await vi.advanceTimersByTimeAsync(200);
    await flushMicro();
    expect(hoisted.getStatus).toHaveBeenCalledTimes(1);
    expect(hoisted.checkForUpdates).not.toHaveBeenCalled();
  });

  it("polls status when the event listener is unavailable and checks updates when a run ends", async () => {
    hoisted.onProgress.mockRejectedValueOnce(new Error("no events"));
    hoisted.getStatus
      .mockResolvedValueOnce(makeCollectorStatus({ running: true }))
      .mockResolvedValueOnce(makeCollectorStatus({ running: false }));
    hoisted.triggerCollect.mockResolvedValueOnce({ running: true });
    const store = useCollectorStore();
    await flushPromises();
    vi.useFakeTimers();

    await expect(store.trigger(true)).resolves.toBe(true);
    await flushMicro();
    expect(store.running).toBe(true);

    await vi.advanceTimersByTimeAsync(800);
    await flushMicro();
    expect(hoisted.getStatus).toHaveBeenCalledTimes(2);
    expect(store.running).toBe(false);
    expect(hoisted.checkForUpdates).toHaveBeenCalledWith(true);

    await vi.advanceTimersByTimeAsync(1600);
    await flushMicro();
    expect(hoisted.getStatus).toHaveBeenCalledTimes(2);
  });

  it("clears pending timers and unsubscribes on dispose", async () => {
    hoisted.getStatus.mockResolvedValue(makeCollectorStatus({ running: false }));
    const store = useCollectorStore();
    await store.refresh();
    vi.useFakeTimers();
    hoisted.progressHandler?.(progress({ active: false }));
    store.$dispose();
    await vi.advanceTimersByTimeAsync(200);
    await flushMicro();
    expect(hoisted.getStatus).toHaveBeenCalledTimes(1);
    expect(hoisted.checkForUpdates).not.toHaveBeenCalled();
    expect(hoisted.unlisten).toHaveBeenCalledTimes(1);
  });

  it("triggers a status refresh when finalizing while still running without events", async () => {
    hoisted.getStatus
      .mockResolvedValueOnce(makeCollectorStatus({ running: false }))
      .mockResolvedValueOnce(makeCollectorStatus({ running: true }))
      .mockResolvedValueOnce(makeCollectorStatus({ running: false }));
    const store = useCollectorStore();
    await store.refresh();
    vi.useFakeTimers();

    hoisted.progressHandler?.(progress({ active: false }));
    await vi.advanceTimersByTimeAsync(120);
    await flushMicro();
    // Status still reports running, so updates are not checked yet.
    expect(hoisted.checkForUpdates).not.toHaveBeenCalled();
    expect(hoisted.getStatus).toHaveBeenCalledTimes(2);
  });
});

describe("useCollectorStore async status sequencing", () => {
  it("handles a slow status request during refresh", async () => {
    const pending = deferred<ReturnType<typeof makeCollectorStatus>>();
    hoisted.getStatus.mockReturnValueOnce(pending.promise);
    const store = useCollectorStore();
    const promise = store.refresh();
    pending.resolve(makeCollectorStatus({ running: true }));
    await promise;
    expect(store.running).toBe(true);
  });
});
