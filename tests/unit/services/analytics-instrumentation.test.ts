import { createApp, nextTick, ref } from "vue";
import { createPinia, defineStore } from "pinia";
import { createMemoryHistory, createRouter } from "vue-router";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { AnalyticsEvent } from "../../../src/types/api";
import {
  createAnalyticsInstrumentation,
  type AnalyticsInstrumentation,
  type AnalyticsWindow,
} from "../../../src/services/analytics-instrumentation";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));

const controllers: AnalyticsInstrumentation[] = [];
const EmptyPage = { render: () => null };

function createTestRouter() {
  return createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: "/", redirect: { name: "recommend" } },
      { path: "/recommend", name: "recommend", component: EmptyPage },
      { path: "/favorites", name: "favorites", component: EmptyPage },
      { path: "/library", name: "library", component: EmptyPage },
      { path: "/settings", name: "settings", component: EmptyPage },
      { path: "/pdf-window", name: "pdf-window", component: EmptyPage },
    ],
  });
}

async function setupInstrumentation(options: {
  path?: string;
  windowLabel?: AnalyticsWindow;
  enabled?: boolean;
  start?: boolean;
  maxBurstEvents?: number;
  minBatchIntervalMs?: number;
  dedupeWindowMs?: number;
} = {}) {
  const pinia = createPinia();
  const app = createApp({ render: () => null });
  app.use(pinia);
  const router = createTestRouter();
  await router.push(options.path ?? "/recommend");
  await router.isReady();
  const send = vi.fn(async (_events: AnalyticsEvent[]) => undefined);
  const analytics = createAnalyticsInstrumentation({
    pinia,
    router,
    windowLabel: options.windowLabel ?? "main",
    enabled: options.enabled ?? true,
    send,
    batchDelayMs: 600,
    maxBurstEvents: options.maxBurstEvents,
    minBatchIntervalMs: options.minBatchIntervalMs ?? 0,
    dedupeWindowMs: options.dedupeWindowMs ?? 0,
  });
  controllers.push(analytics);
  if (options.start !== false) analytics.start();
  return { pinia, router, send, analytics };
}

function sentEvents(send: { mock: { calls: unknown[][] } }): AnalyticsEvent[] {
  return send.mock.calls.flatMap((call) => (call[0] as AnalyticsEvent[] | undefined) ?? []);
}

function pageViews(send: { mock: { calls: unknown[][] } }): AnalyticsEvent[] {
  return sentEvents(send).filter((event) => event.name === "page_view");
}

afterEach(() => {
  for (const controller of controllers.splice(0)) controller.stop();
  vi.restoreAllMocks();
});

describe("analytics instrumentation", () => {
  it("tracks sanitized page views only when the logical page changes", async () => {
    const { router, send, analytics } = await setupInstrumentation();

    await analytics.flush();
    expect(pageViews(send)).toEqual([
      {
        name: "page_view",
        params: {
          page: "recommend",
          window: "main",
          page_location: "https://dailypaper.app/recommend",
          page_title: "DailyPaper Recommend",
        },
      },
    ]);
    send.mockClear();

    await router.push({
      name: "recommend",
      query: { view: "pool", q: "secret-query", poolDate: "2026-01-01" },
    });
    await analytics.flush();
    expect(pageViews(send)).toEqual([
      {
        name: "page_view",
        params: {
          page: "pool",
          window: "main",
          page_location: "https://dailypaper.app/pool",
          page_title: "DailyPaper Paper Pool",
        },
      },
    ]);
    expect(JSON.stringify(sentEvents(send))).not.toContain("secret-query");
    expect(JSON.stringify(sentEvents(send))).not.toContain("2026-01-01");
    send.mockClear();

    await router.push({ name: "recommend", query: { view: "pool", q: "different" } });
    await analytics.flush();
    expect(send).not.toHaveBeenCalled();

    await router.push({ name: "library" });
    await analytics.flush();
    expect(pageViews(send)[0]?.params?.page).toBe("library");
  });

  it("switches page context when the onboarding overlay opens and closes", async () => {
    const { pinia, send, analytics } = await setupInstrumentation({ path: "/settings", start: false });
    const useOnboardingTestStore = defineStore("onboarding", () => {
      const active = ref(false);
      function open(): void {
        active.value = true;
      }
      function close(): void {
        active.value = false;
      }
      return { active, open, close };
    });
    const onboarding = useOnboardingTestStore(pinia);

    analytics.start();
    await analytics.flush();
    expect(pageViews(send).at(-1)?.params?.page).toBe("settings");
    send.mockClear();

    onboarding.open();
    await nextTick();
    await analytics.flush();
    expect(pageViews(send).at(-1)?.params?.page).toBe("onboarding");
    send.mockClear();

    onboarding.close();
    await nextTick();
    await analytics.flush();
    expect(pageViews(send).at(-1)?.params?.page).toBe("settings");
  });

  it("collects delegated DOM actions without reading text or input values", async () => {
    const { send, analytics } = await setupInstrumentation();
    await analytics.flush();
    send.mockClear();
    document.body.innerHTML = `
      <button id="insight-button" data-action="generate-insight">Secret paper title</button>
      <button id="tab-button" data-tab="library">Library</button>
      <button id="section-button" data-settings-section="ai">AI</button>
      <div class="app-select-menu" id="sort-select-menu">
        <button class="app-select-option"><span id="option-label">Newest</span></button>
      </div>
      <input id="search-input" value="secret search term">
      <input id="settings-autostart" type="checkbox">
      <form id="onboarding-provider-form"><button id="provider-submit" type="submit">Save secret</button></form>
      <button id="plain-button">Plain secret</button>
      <a id="external-link" href="https://example.com/secret-doi">External</a>
    `;

    (document.getElementById("insight-button") as HTMLButtonElement).click();
    (document.getElementById("tab-button") as HTMLButtonElement).click();
    (document.getElementById("section-button") as HTMLButtonElement).click();
    document.getElementById("option-label")!.dispatchEvent(new MouseEvent("click", { bubbles: true, button: 0 }));
    document.getElementById("settings-autostart")!.dispatchEvent(new Event("change", { bubbles: true }));
    document.getElementById("search-input")!.dispatchEvent(new Event("change", { bubbles: true }));
    const form = document.getElementById("onboarding-provider-form") as HTMLFormElement;
    form.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    (document.getElementById("plain-button") as HTMLButtonElement).click();
    document.addEventListener("click", (event) => event.preventDefault(), { once: true });
    document.getElementById("external-link")!.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 0 }));

    await analytics.flush();
    const events = sentEvents(send).filter((event) => event.name === "ui_action");
    expect(events.map((event) => ({
      action: event.params?.action,
      page: event.params?.page,
      target: event.params?.target,
      window: event.params?.window,
    }))).toEqual([
      { action: "generate_insight", page: "recommend", target: "button", window: "main" },
      { action: "tab_library", page: "recommend", target: "button", window: "main" },
      { action: "settings_section_ai", page: "recommend", target: "button", window: "main" },
      { action: "pool_filter_sort", page: "recommend", target: "select", window: "main" },
      { action: "autostart_toggle", page: "recommend", target: "toggle", window: "main" },
      { action: "pool_search_commit", page: "recommend", target: "input", window: "main" },
      { action: "onboarding_provider_submit", page: "recommend", target: "form", window: "main" },
      { action: "open_external_link", page: "recommend", target: "link", window: "main" },
    ]);
    expect(events.every((event) => event.params?.page_location === "https://dailypaper.app/recommend")).toBe(true);
    expect(events.every((event) => event.params?.page_title === "DailyPaper Recommend")).toBe(true);
    const serialized = JSON.stringify(sentEvents(send));
    expect(serialized).not.toContain("Secret paper title");
    expect(serialized).not.toContain("secret search term");
    expect(serialized).not.toContain("Save secret");
    expect(serialized).not.toContain("Plain secret");
    expect(serialized).not.toContain("secret-doi");
    expect(serialized).not.toContain("example.com");
  });

  it("tracks allowlisted Pinia actions only and omits arguments and errors", async () => {
    const { pinia, send, analytics } = await setupInstrumentation({ path: "/library" });
    const useFakeFavorites = defineStore("favorites", () => {
      async function toggleFavorite(_paperId: string, _favorite: boolean): Promise<void> {}
      async function exportFavoritesMarkdown(): Promise<void> {
        throw new Error("secret error");
      }
      async function internalRefresh(_query: string): Promise<void> {}
      return { toggleFavorite, exportFavoritesMarkdown, internalRefresh };
    });
    const useFakeReading = defineStore("reading", () => {
      async function translateAbstract(_paperId: string): Promise<void> {}
      return { translateAbstract };
    });
    const useFakeLibrary = defineStore("library", () => {
      async function renameCollection(_id: string, _name: string): Promise<void> {}
      return { renameCollection };
    });
    const favorites = useFakeFavorites(pinia);
    const reading = useFakeReading(pinia);
    const library = useFakeLibrary(pinia);

    analytics.start();
    await analytics.flush();
    send.mockClear();

    await favorites.toggleFavorite("paper-secret-123", true);
    await favorites.internalRefresh("query-secret");
    await expect(favorites.exportFavoritesMarkdown()).rejects.toThrow("secret error");
    await reading.translateAbstract("paper-secret-456");
    await library.renameCollection("collection-secret-789", "secret collection");
    await analytics.flush();

    const events = sentEvents(send);
    expect(events).toEqual([
      {
        name: "favorite_toggle",
        params: {
          module: "favorites",
          outcome: "success",
          page: "library",
          window: "main",
          page_location: "https://dailypaper.app/library",
          page_title: "DailyPaper Library",
        },
      },
      {
        name: "favorites_export",
        params: {
          module: "favorites",
          outcome: "failed",
          page: "library",
          window: "main",
          page_location: "https://dailypaper.app/library",
          page_title: "DailyPaper Library",
        },
      },
      {
        name: "paper_translate",
        params: {
          module: "reading",
          outcome: "success",
          page: "library",
          window: "main",
          field: "abstract",
          page_location: "https://dailypaper.app/library",
          page_title: "DailyPaper Library",
        },
      },
      {
        name: "library_collection_rename",
        params: {
          module: "library",
          outcome: "success",
          page: "library",
          window: "main",
          page_location: "https://dailypaper.app/library",
          page_title: "DailyPaper Library",
        },
      },
    ]);
    const serialized = JSON.stringify(events);
    expect(serialized).not.toContain("paper-secret-123");
    expect(serialized).not.toContain("paper-secret-456");
    expect(serialized).not.toContain("collection-secret-789");
    expect(serialized).not.toContain("secret collection");
    expect(serialized).not.toContain("query-secret");
    expect(serialized).not.toContain("secret error");
  });

  it("queues explicit events and ignores invalid event names", async () => {
    const { send, analytics } = await setupInstrumentation({ start: false });

    analytics.track({ name: "app_open", params: { window: "main" } });
    analytics.track({ name: "bad name!" });
    await analytics.flush();

    expect(sentEvents(send)).toEqual([
      {
        name: "app_open",
        params: {
          window: "main",
          page: "recommend",
          page_location: "https://dailypaper.app/recommend",
          page_title: "DailyPaper Recommend",
        },
      },
    ]);
  });

  it("keeps start idempotent and does not duplicate DOM listeners", async () => {
    const { send, analytics } = await setupInstrumentation({ start: false });

    analytics.start();
    analytics.start();
    await analytics.flush();
    expect(pageViews(send)).toHaveLength(1);
    send.mockClear();

    document.body.innerHTML = '<button data-action="repeat_action">Repeat</button>';
    (document.querySelector("button") as HTMLButtonElement).click();
    await analytics.flush();

    expect(sentEvents(send).filter((event) => event.name === "ui_action")).toHaveLength(1);
  });

  it("collapses repeated identical DOM actions within the dedupe window", async () => {
    const { send, analytics } = await setupInstrumentation({ dedupeWindowMs: 1000 });
    await analytics.flush();
    send.mockClear();

    document.body.innerHTML = '<button data-action="repeat_action">Repeat</button>';
    const button = document.querySelector("button") as HTMLButtonElement;
    for (let index = 0; index < 25; index += 1) button.click();
    await analytics.flush();

    expect(sentEvents(send).filter((event) => event.name === "ui_action")).toHaveLength(1);
  });

  it("does nothing when disabled", async () => {
    const { send, analytics } = await setupInstrumentation({ enabled: false });

    analytics.start();
    analytics.track({ name: "app_open", params: { window: "main" } });
    await analytics.flush();

    expect(send).not.toHaveBeenCalled();
  });
});
