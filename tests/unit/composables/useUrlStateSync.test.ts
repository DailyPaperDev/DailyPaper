import { flushPromises, mount } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import { defineComponent, h, nextTick } from "vue";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const hoisted = vi.hoisted(() => {
  const state = {
    route: null as any,
    calls: [] as any[],
    onboarding: null as any,
    reading: null as any,
    onboardingOpenCalls: [] as Array<[number, boolean]>,
    closeReplayCalls: 0,
    setExpandedCalls: [] as string[][],
    setChineseCalls: [] as string[][],
    currentRoute: null as any,
    router: null as any,
    fullPathFor(target: Record<string, any>): string {
      const path = target.path || state.route?.path || "/";
      const entries = Object.entries(target.query || {}).filter(([, value]) => value !== undefined && value !== null);
      if (!entries.length) return path;
      const query = entries.map(([key, value]) => (
        `${encodeURIComponent(key)}=${encodeURIComponent(Array.isArray(value) ? String(value[0]) : String(value))}`
      )).join("&");
      return `${path}?${query}`;
    },
    applyTarget(target: Record<string, any>): void {
      const route = state.route;
      if (!route) return;
      if (target.name !== undefined) route.name = target.name;
      if (target.params !== undefined) route.params = { ...target.params };
      if (target.path !== undefined) route.path = target.path;
      if (target.hash !== undefined) route.hash = target.hash;
      route.query = { ...(target.query || {}) };
      route.fullPath = state.fullPathFor({ ...target, path: target.path || route.path });
    },
  };
  const currentRoute = {
    get value() {
      return state.route;
    },
  };
  state.currentRoute = currentRoute;
  state.router = {
    currentRoute,
    resolve: (target: Record<string, any>) => ({ fullPath: state.fullPathFor(target) }),
    replace: (target: Record<string, any>) => {
      state.calls.push(target);
      state.applyTarget(target);
      return Promise.resolve();
    },
  };
  return state;
});

vi.mock("vue-router", async () => {
  const { reactive } = await import("vue");
  const route = reactive({
    name: "recommend",
    path: "/recommend",
    params: {},
    query: {},
    hash: "",
    fullPath: "/recommend",
  });
  hoisted.route = route;
  return { useRoute: () => route };
});

vi.mock("../../../src/router", () => ({ router: hoisted.router }));

vi.mock("../../../src/stores/onboarding", async () => {
  const { reactive } = await import("vue");
  const onboarding = reactive({
    loaded: false,
    active: false,
    step: 1,
    collectionStarted: false,
    open: (step = 1, started = false) => {
      hoisted.onboardingOpenCalls.push([step, started]);
      onboarding.active = true;
      onboarding.step = Math.max(1, Math.min(5, step));
      onboarding.collectionStarted = started;
    },
    closeReplay: () => {
      hoisted.closeReplayCalls += 1;
      if (onboarding.active) {
        onboarding.active = false;
        onboarding.step = 1;
        onboarding.collectionStarted = false;
      }
    },
  });
  hoisted.onboarding = onboarding;
  return { useOnboardingStore: () => onboarding };
});

vi.mock("../../../src/stores/reading", async () => {
  const { reactive } = await import("vue");
  function replaceSet(target: Set<string>, keys: string[]): void {
    target.clear();
    for (const key of keys) target.add(key);
  }
  const reading = reactive({
    expandedFields: new Set<string>(),
    chineseFields: new Set<string>(),
    setExpandedKeys: (keys: string[]) => {
      hoisted.setExpandedCalls.push([...keys]);
      replaceSet(reading.expandedFields, keys);
    },
    setChineseKeys: (keys: string[]) => {
      hoisted.setChineseCalls.push([...keys]);
      replaceSet(reading.chineseFields, keys);
    },
  });
  hoisted.reading = reading;
  return { useReadingStore: () => reading };
});

import { useUrlStateSync } from "../../../src/composables/useUrlStateSync";
import { useUiStore } from "../../../src/stores/ui";

const mounted: Array<ReturnType<typeof mount>> = [];

function setRoute(overrides: Record<string, any> = {}): void {
  const route = hoisted.route;
  Object.assign(route, {
    name: "recommend",
    path: "/recommend",
    params: {},
    query: {},
    hash: "",
    ...overrides,
  });
  route.fullPath = hoisted.fullPathFor({ path: route.path, query: route.query });
}

function mountSync() {
  const Wrapper = defineComponent({
    setup() {
      useUrlStateSync();
      return () => h("div");
    },
  });
  const wrapper = mount(Wrapper);
  mounted.push(wrapper);
  return wrapper;
}

async function settle(): Promise<void> {
  for (let index = 0; index < 6; index += 1) {
    await flushPromises();
    await nextTick();
  }
}

beforeEach(() => {
  window.localStorage.clear();
  setActivePinia(createPinia());
  hoisted.calls.length = 0;
  hoisted.onboardingOpenCalls.length = 0;
  hoisted.closeReplayCalls = 0;
  hoisted.setExpandedCalls.length = 0;
  hoisted.setChineseCalls.length = 0;
  hoisted.onboarding.loaded = false;
  hoisted.onboarding.active = false;
  hoisted.onboarding.step = 1;
  hoisted.onboarding.collectionStarted = false;
  hoisted.reading.expandedFields.clear();
  hoisted.reading.chineseFields.clear();
  setRoute();
});

afterEach(async () => {
  for (const wrapper of mounted.splice(0)) wrapper.unmount();
  await settle();
});

describe("useUrlStateSync hidden papers", () => {
  it("hydrates showHidden from the route and writes changes back", async () => {
    setRoute({ query: { hidden: "1" } });
    mountSync();
    const ui = useUiStore();
    await settle();
    expect(ui.showHidden).toBe(true);

    setRoute({ query: { hidden: "0" } });
    await settle();
    expect(ui.showHidden).toBe(false);
    expect(hoisted.route.query.hidden).toBeUndefined();

    ui.showHidden = true;
    await settle();
    expect(hoisted.route.query.hidden).toBe("1");

    // Navigating to a query without the flag keeps the in-memory state and re-adds it.
    setRoute({});
    await settle();
    expect(ui.showHidden).toBe(true);
    expect(hoisted.route.query.hidden).toBe("1");
  });

  it("removes the hidden flag when hiding is turned off", async () => {
    setRoute({ query: { hidden: "1", q: "keep" } });
    mountSync();
    const ui = useUiStore();
    await settle();
    expect(ui.showHidden).toBe(true);

    ui.showHidden = false;
    await settle();
    expect(hoisted.route.query).toEqual({ q: "keep" });
  });
});

describe("useUrlStateSync card expansion and translation", () => {
  it("hydrates expanded fields and Chinese ids on card routes and canonicalizes the url", async () => {
    setRoute({ query: { open: "p1.abstract,p2.method", zh: "p1,p1" } });
    mountSync();
    await settle();

    expect([...hoisted.reading.expandedFields]).toEqual(["p1::abstract", "p2::method"]);
    expect([...hoisted.reading.chineseFields]).toEqual(["p1::abstract"]);
    expect(hoisted.route.query.open).toBe("p1.abstract,p2.method");
    expect(hoisted.route.query.zh).toBe("p1");
  });

  it("applies card tokens on favorites and library routes", async () => {
    setRoute({ name: "favorites", path: "/favorites", query: { open: "p1.method", zh: "p1" } });
    mountSync();
    await settle();
    expect([...hoisted.reading.expandedFields]).toEqual(["p1::method"]);
    expect([...hoisted.reading.chineseFields]).toEqual(["p1::abstract"]);
    expect(hoisted.route.query).toMatchObject({ open: "p1.method", zh: "p1" });
  });

  it("clears card state and removes query params on non-card routes", async () => {
    setRoute({
      name: "settings",
      path: "/settings",
      query: { open: "p1.abstract", zh: "p1", section: "ai" },
    });
    mountSync();
    await settle();

    expect(hoisted.setExpandedCalls.at(-1)).toEqual([]);
    expect(hoisted.setChineseCalls.at(-1)).toEqual([]);
    expect(hoisted.reading.expandedFields.size).toBe(0);
    expect(hoisted.reading.chineseFields.size).toBe(0);
    expect(hoisted.route.query).toEqual({ section: "ai" });
    expect(hoisted.route.name).toBe("settings");
  });

  it("writes sorted valid tokens back to the route when card state changes", async () => {
    mountSync();
    await settle();

    hoisted.reading.expandedFields.add("p2::method");
    hoisted.reading.expandedFields.add("p1::abstract");
    hoisted.reading.expandedFields.add("invalid");
    hoisted.reading.expandedFields.add("p3::");
    hoisted.reading.chineseFields.add("p2::abstract");
    hoisted.reading.chineseFields.add("p1::abstract");
    hoisted.reading.chineseFields.add("p2::method");
    hoisted.reading.chineseFields.add("nokey");
    await settle();

    expect(hoisted.route.query).toEqual({
      open: "p1.abstract,p2.method",
      zh: "p1,p2",
    });
  });

  it("applies external route token changes to reading state", async () => {
    mountSync();
    await settle();

    setRoute({ query: { open: "p3.contribution", zh: "p3" } });
    await settle();
    expect([...hoisted.reading.expandedFields]).toEqual(["p3::contribution"]);
    expect([...hoisted.reading.chineseFields]).toEqual(["p3::abstract"]);
  });
});

describe("useUrlStateSync PDF viewer", () => {
  it("opens the PDF viewer from route params including attachment selection", async () => {
    setRoute({ query: { pdf: "p1", pdfAttachment: "att9" } });
    mountSync();
    const ui = useUiStore();
    await settle();

    expect(ui.pdfViewerId).toBe("p1");
    expect(ui.pdfViewerVisible).toBe(true);
    expect(ui.pdfTabIds).toEqual(["p1"]);
    expect(ui.pdfAttachmentFor("p1")).toBe("att9");
    expect(hoisted.route.query).toEqual({ pdf: "p1", pdfAttachment: "att9" });
  });

  it("preserves extra PDF view params when opening from the route", async () => {
    setRoute({ query: { pdf: "p1", pdfPage: "3", pdfZoom: "150" } });
    mountSync();
    const ui = useUiStore();
    await settle();
    expect(ui.pdfViewerId).toBe("p1");
    expect(hoisted.route.query).toEqual({ pdf: "p1", pdfPage: "3", pdfZoom: "150" });
  });

  it("writes viewer id and attachment changes to the route and clears them on close", async () => {
    mountSync();
    const ui = useUiStore();
    await settle();

    ui.openPdfViewer("p2");
    await settle();
    expect(hoisted.route.query.pdf).toBe("p2");

    ui.setPdfAttachment("p2", "att2");
    await settle();
    expect(hoisted.route.query).toEqual({ pdf: "p2", pdfAttachment: "att2" });

    ui.closePdfViewer();
    await settle();
    expect(ui.pdfViewerVisible).toBe(false);
    expect(hoisted.route.query.pdf).toBeUndefined();
    expect(hoisted.route.query.pdfAttachment).toBeUndefined();
  });

  it("closes the viewer when the route no longer has a pdf param", async () => {
    setRoute({ query: { pdf: "p2", pdfAttachment: "att2" } });
    mountSync();
    const ui = useUiStore();
    await settle();
    expect(ui.pdfViewerVisible).toBe(true);

    setRoute({ query: {} });
    await settle();
    expect(ui.pdfViewerVisible).toBe(false);
    expect(hoisted.route.query).toEqual({});
  });

  it("removes orphaned PDF params when no valid paper id is present", async () => {
    setRoute({ query: { pdfPage: "2", pdfZoom: "150", q: "keep" } });
    mountSync();
    const ui = useUiStore();
    await settle();

    expect(ui.pdfViewerVisible).toBe(false);
    expect(hoisted.route.query).toEqual({ q: "keep" });
  });
});

describe("useUrlStateSync onboarding", () => {
  it("hydrates replay state from the route once onboarding has loaded", async () => {
    setRoute({ query: { onboarding: "5", collect: "1" } });
    mountSync();
    await settle();
    expect(hoisted.onboardingOpenCalls).toEqual([]);

    hoisted.onboarding.loaded = true;
    await settle();
    expect(hoisted.onboardingOpenCalls[0]).toEqual([5, true]);
    expect(hoisted.onboarding.active).toBe(true);
    expect(hoisted.onboarding.step).toBe(5);
    expect(hoisted.onboarding.collectionStarted).toBe(true);
    expect(hoisted.route.query).toEqual({ onboarding: "5", collect: "1" });
  });

  it("writes active onboarding steps, collect flag and closure to the route", async () => {
    hoisted.onboarding.loaded = true;
    mountSync();
    await settle();
    expect(hoisted.route.query).toEqual({});

    hoisted.onboarding.active = true;
    hoisted.onboarding.step = 2;
    hoisted.onboarding.collectionStarted = false;
    await settle();
    expect(hoisted.route.query).toEqual({ onboarding: "2" });

    hoisted.onboarding.step = 4;
    hoisted.onboarding.collectionStarted = true;
    await settle();
    expect(hoisted.route.query).toEqual({ onboarding: "4" });

    hoisted.onboarding.step = 5;
    hoisted.onboarding.collectionStarted = true;
    await settle();
    expect(hoisted.route.query).toEqual({ onboarding: "5", collect: "1" });

    hoisted.onboarding.active = false;
    hoisted.onboarding.step = 1;
    hoisted.onboarding.collectionStarted = false;
    await settle();
    expect(hoisted.route.query).toEqual({});
  });

  it("opens replay from external route changes and closes it when removed", async () => {
    hoisted.onboarding.loaded = true;
    mountSync();
    await settle();

    setRoute({ query: { onboarding: "3" } });
    await settle();
    expect(hoisted.onboardingOpenCalls).toContainEqual([3, false]);
    expect(hoisted.onboarding.active).toBe(true);
    expect(hoisted.onboarding.step).toBe(3);
    expect(hoisted.route.query).toEqual({ onboarding: "3" });

    setRoute({ query: {} });
    await settle();
    expect(hoisted.closeReplayCalls).toBeGreaterThanOrEqual(1);
    expect(hoisted.onboarding.active).toBe(false);
    expect(hoisted.route.query).toEqual({});

    setRoute({ query: { onboarding: "1" } });
    await settle();
    expect(hoisted.onboardingOpenCalls).toContainEqual([1, false]);
    expect(hoisted.onboarding.active).toBe(true);
    expect(hoisted.onboarding.step).toBe(1);
  });

  it("does not write onboarding params while onboarding state is still loading", async () => {
    mountSync();
    await settle();
    hoisted.onboarding.active = true;
    hoisted.onboarding.step = 2;
    await settle();
    expect(hoisted.route.query).toEqual({});
    expect(hoisted.calls).toHaveLength(0);
  });
});
