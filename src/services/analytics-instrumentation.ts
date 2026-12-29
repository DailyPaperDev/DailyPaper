import type { Pinia, StoreGeneric } from "pinia";
import type { RouteLocationNormalized, RouteLocationNormalizedLoaded, Router } from "vue-router";
import { watch } from "vue";
import type { AnalyticsEvent } from "../types/api";
import {
  ANALYTICS_BATCH_DELAY_MS,
  createAnalyticsBatcher,
  type AnalyticsSender,
} from "./analytics";

export type AnalyticsWindow = "main" | "onboarding";
export type AnalyticsPage = "recommend" | "pool" | "favorites" | "library" | "settings" | "onboarding";

export interface AnalyticsInstrumentationOptions {
  pinia: Pinia;
  router: Router;
  windowLabel?: AnalyticsWindow;
  enabled?: boolean;
  send?: AnalyticsSender;
  batchDelayMs?: number;
  maxBatchSize?: number;
  maxBurstEvents?: number;
  refillIntervalMs?: number;
  minBatchIntervalMs?: number;
  dedupeWindowMs?: number;
}

export interface AnalyticsInstrumentation {
  track(event: AnalyticsEvent): void;
  flush(): Promise<void>;
  start(): void;
  stop(): void;
}

interface BusinessActionSpec {
  event: string;
  params?: Record<string, string>;
}

type DomTargetKind = "button" | "link" | "select" | "toggle" | "form" | "input" | "control";

interface ResolvedDomAction {
  action: string;
  target: DomTargetKind;
}

const PAGE_PATHS: Record<AnalyticsPage, string> = {
  recommend: "recommend",
  pool: "pool",
  favorites: "favorites",
  library: "library",
  settings: "settings",
  onboarding: "onboarding",
};

const PAGE_TITLES: Record<AnalyticsPage, string> = {
  recommend: "DailyPaper Recommend",
  pool: "DailyPaper Paper Pool",
  favorites: "DailyPaper Favorites",
  library: "DailyPaper Library",
  settings: "DailyPaper Settings",
  onboarding: "DailyPaper Onboarding",
};

const DEFAULT_PAGE_LOCATION = "https://dailypaper.app/";
const DEFAULT_PAGE_TITLE = "DailyPaper";

const BUSINESS_ACTIONS: Readonly<Record<string, BusinessActionSpec>> = {
  "favorites.toggleFavorite": { event: "favorite_toggle" },
  "favorites.saveFavoriteNote": { event: "favorite_note_save" },
  "favorites.exportFavoritesMarkdown": { event: "favorites_export" },
  "favorites.copyAiPrompt": { event: "favorite_ai_prompt_copy" },
  "favorites.lookupFavoritePdf": { event: "favorite_pdf_lookup" },
  "reading.translateAbstract": { event: "paper_translate", params: { field: "abstract" } },
  "reading.translateTitle": { event: "paper_translate", params: { field: "title" } },
  "reading.generateInsight": { event: "paper_insight" },
  "collector.trigger": { event: "collector_run" },
  "collector.saveJournals": { event: "collector_journals_save" },
  "collector.saveSchedule": { event: "collector_schedule_save" },
  "library.addByDoi": { event: "library_add_doi" },
  "library.importPdf": { event: "library_import_pdf" },
  "library.downloadPdf": { event: "library_download_pdf" },
  "library.createCollection": { event: "library_collection_create" },
  "library.renameCollection": { event: "library_collection_rename" },
  "library.updateCollectionIcon": { event: "library_collection_icon_change" },
  "library.deleteCollection": { event: "library_collection_delete" },
  "library.setPaperCollections": { event: "library_paper_collections_save" },
  "library.setPaperTags": { event: "library_paper_tags_save" },
  "library.renameTag": { event: "library_tag_rename" },
  "library.deleteTag": { event: "library_tag_delete" },
  "library.deletePaper": { event: "library_paper_delete" },
  "library.restorePaper": { event: "library_paper_restore" },
  "library.purgePaper": { event: "library_paper_purge" },
  "library.refreshMetadata": { event: "library_metadata_refresh" },
  "library.sendPaper": { event: "library_paper_send" },
  "library.deleteAttachment": { event: "library_attachment_delete" },
  "pdf.download": { event: "pdf_download" },
  "pdf.setAutoDownload": { event: "pdf_auto_download_toggle" },
  "pdf.createAnnotation": { event: "pdf_annotation_create" },
  "pdf.updateAnnotation": { event: "pdf_annotation_update" },
  "pdf.deleteAnnotation": { event: "pdf_annotation_delete" },
  "settings.create": { event: "ai_provider_create" },
  "settings.update": { event: "ai_provider_update" },
  "settings.remove": { event: "ai_provider_delete" },
  "settings.setDefault": { event: "ai_provider_default" },
  "settings.test": { event: "ai_provider_test" },
  "settings.setFeature": { event: "ai_feature_toggle" },
  "settings.clear": { event: "ai_key_clear" },
  "preferences.submitRating": { event: "paper_rating" },
  "preferences.archiveAllRatings": { event: "ratings_archive" },
  "preferences.restoreArchive": { event: "ratings_archive_restore" },
  "preferences.deleteArchive": { event: "ratings_archive_delete" },
  "preferences.saveProfile": { event: "recommend_profile_save" },
  "onboarding.saveDataDir": { event: "onboarding_data_dir" },
  "onboarding.complete": { event: "onboarding_complete" },
  "onboarding.open": { event: "onboarding_open" },
};

const BUSINESS_ACTION_KEYS_BY_STORE: Readonly<Record<string, ReadonlySet<string>>> = Object.entries(BUSINESS_ACTIONS)
  .reduce<Record<string, Set<string>>>((groups, [key]) => {
    const separator = key.indexOf(".");
    const storeId = key.slice(0, separator);
    const actionName = key.slice(separator + 1);
    const group = groups[storeId] ?? new Set<string>();
    group.add(actionName);
    groups[storeId] = group;
    return groups;
  }, {});

const CLICK_ID_ACTIONS: Readonly<Record<string, string>> = {
  "export-favorites-button": "export_favorites",
  "refresh-button": "refresh",
  "retry-button": "retry_app",
  "settings-github-btn": "open_github",
  "collect-apply-btn": "collect_now",
  "onboarding-pick-data-dir-btn": "pick_data_dir",
  "onboarding-theme-toggle": "theme_toggle",
  "onboarding-reopen-btn": "reopen_onboarding",
  "theme-toggle": "theme_toggle",
  "sidebar-collapse-toggle": "sidebar_toggle",
  "sidebar-app-update": "app_update_action",
  "sidebar-app-update-restart": "app_update_install",
  "sidebar-app-update-retry": "app_update_retry",
  "library-add-btn": "library_add_menu",
  "library-add-pdf-option": "library_add_pdf",
  "library-add-doi-option": "library_add_doi_open",
  "library-sidebar-reveal": "library_sidebar_show",
  "toggle-schedule-btn": "collector_schedule_toggle",
  "add-schedule-time-btn": "collector_schedule_add_time",
  "toggle-journals-btn": "collector_journals_toggle",
  "toggle-path-editor-btn": "settings_path_editor_toggle",
  "pick-new-data-dir-btn": "settings_pick_data_dir",
  "migrate-data-dir-btn": "settings_migrate_data_dir",
  "ai-save-key-btn": "ai_key_save",
  "toggle-hidden": "toggle_hidden",
  "clear-ratings": "archive_ratings",
  "recommend-ai-settings-link": "open_ai_settings",
  "pdf-notes-toggle": "pdf_notes_toggle",
  "pdf-window-toggle": "pdf_window_toggle",
  "pdf-info-btn": "pdf_info_toggle",
  "pdf-agent-toggle": "pdf_agent_toggle",
  "pdf-close-btn": "pdf_close",
  "pdf-notes-close": "pdf_notes_close",
  "pdf-zoom-in": "pdf_zoom_in",
  "pdf-zoom-out": "pdf_zoom_out",
  "pdf-retry-btn": "pdf_retry",
  "pdf-native-fallback": "pdf_native_fallback",
  "desktop-window-minimize": "window_minimize",
  "desktop-window-maximize": "window_maximize",
  "desktop-window-close": "window_close",
};

const CHANGE_ID_ACTIONS: Readonly<Record<string, string>> = {
  "search-input": "pool_search_commit",
  "library-search-input": "library_search_commit",
  "settings-autostart": "autostart_toggle",
  "settings-minimize-to-tray": "minimize_to_tray_toggle",
  "settings-sidebar-default": "sidebar_default_toggle",
  "schedule-enabled": "collector_schedule_toggle",
  "pdf-auto-download": "pdf_auto_download_toggle",
  "recommend-ai-toggle": "recommend_ai_toggle",
  "collector-concurrency": "collector_concurrency_change",
  "collector-max-per-source": "collector_max_per_source_change",
  "recommend-keywords-input": "recommend_keywords_commit",
  "recommend-description-input": "recommend_description_commit",
};

const SELECT_MENU_ACTIONS: Readonly<Record<string, string>> = {
  "run-select-menu": "pool_filter_date",
  "journal-select-menu": "pool_filter_journal",
  "sort-select-menu": "pool_filter_sort",
  "daily-date-select-menu": "recommend_date",
  "favorites-page-size-menu": "favorites_page_size",
  "recommend-page-size-menu": "recommend_page_size",
  "archive-page-size-menu": "pool_page_size",
};

const FORM_ID_ACTIONS: Readonly<Record<string, string>> = {
  "onboarding-provider-form": "onboarding_provider_submit",
  "provider-form": "provider_form_submit",
};

const ACTION_MARKER_SELECTOR = [
  "[data-analytics-action]",
  "[data-action]",
  "[data-tab]",
  "[data-settings-section]",
  "[data-view]",
].join(",");

const CLICK_CONTROL_SELECTOR = "button, a, [role='button'], [role='switch']";

function isValidAnalyticsName(name: string): boolean {
  return /^[A-Za-z][A-Za-z0-9_]{0,39}$/.test(name);
}

function normalizeToken(value: string | null | undefined, maxLength = 40): string | null {
  if (!value) return null;
  const token = value.trim().toLowerCase().replace(/[-\s]+/g, "_");
  if (token.length > maxLength || !/^[a-z][a-z0-9_]*$/.test(token)) return null;
  return token;
}

function prefixedToken(prefix: string, value: string | null | undefined): string | null {
  const token = normalizeToken(value);
  if (!token) return null;
  const combined = `${prefix}_${token}`;
  return combined.length <= 48 ? combined : null;
}

function resolveMarkedAction(element: Element): string | null {
  return normalizeToken(element.getAttribute("data-analytics-action"))
    ?? normalizeToken(element.getAttribute("data-action"))
    ?? prefixedToken("tab", element.getAttribute("data-tab"))
    ?? prefixedToken("settings_section", element.getAttribute("data-settings-section"))
    ?? prefixedToken("switch_view", element.getAttribute("data-view"));
}

function targetKind(element: Element): DomTargetKind {
  if (element instanceof HTMLAnchorElement) return "link";
  if (element instanceof HTMLButtonElement) return "button";
  if (element instanceof HTMLSelectElement) return "select";
  if (element instanceof HTMLInputElement) {
    return element.type === "checkbox" || element.type === "radio" ? "toggle" : "input";
  }
  if (element instanceof HTMLFormElement) return "form";
  if (element.getAttribute("role") === "switch") return "toggle";
  return "control";
}

function isKnownId<Value>(map: Readonly<Record<string, Value>>, id: string): boolean {
  return Boolean(id) && Object.prototype.hasOwnProperty.call(map, id);
}

function resolveClickAction(event: MouseEvent): ResolvedDomAction | null {
  if (event.button !== 0) return null;
  const target = event.target instanceof Element ? event.target : null;
  if (!target) return null;
  if (target.closest("input, textarea, select, [contenteditable='true']")) return null;

  const selectMenu = target.closest(".app-select-option")?.closest(".app-select-menu");
  if (selectMenu instanceof HTMLElement && isKnownId(SELECT_MENU_ACTIONS, selectMenu.id)) {
    return { action: SELECT_MENU_ACTIONS[selectMenu.id], target: "select" };
  }

  const marked = target.closest(ACTION_MARKER_SELECTOR);
  if (marked) {
    const action = resolveMarkedAction(marked);
    if (action) return { action, target: targetKind(marked) };
  }

  const control = target.closest(CLICK_CONTROL_SELECTOR);
  if (!control) return null;
  if (isKnownId(CLICK_ID_ACTIONS, control.id)) {
    return { action: CLICK_ID_ACTIONS[control.id], target: targetKind(control) };
  }
  if (control instanceof HTMLAnchorElement) {
    const href = control.getAttribute("href");
    if (href && /^https?:\/\//i.test(href)) {
      return { action: "open_external_link", target: "link" };
    }
  }
  return null;
}

function resolveChangeAction(event: Event): ResolvedDomAction | null {
  const target = event.target;
  if (!(target instanceof HTMLInputElement) && !(target instanceof HTMLSelectElement)) return null;
  if (isKnownId(CHANGE_ID_ACTIONS, target.id)) {
    return { action: CHANGE_ID_ACTIONS[target.id], target: targetKind(target) };
  }
  const marked = target.closest(ACTION_MARKER_SELECTOR);
  if (marked) {
    const action = resolveMarkedAction(marked);
    if (action) return { action, target: targetKind(target) };
  }
  return null;
}

function resolveSubmitAction(event: Event): ResolvedDomAction | null {
  const form = event.target;
  if (!(form instanceof HTMLFormElement)) return null;
  const action = (isKnownId(FORM_ID_ACTIONS, form.id) ? FORM_ID_ACTIONS[form.id] : null)
    ?? resolveMarkedAction(form);
  return action ? { action, target: "form" } : null;
}

function readStoreFlag(store: StoreGeneric, key: string): boolean {
  return (store as unknown as Record<string, unknown>)[key] === true;
}

function withPageContext(event: AnalyticsEvent, page: AnalyticsPage | null): AnalyticsEvent {
  const params: Record<string, unknown> = { ...(event.params ?? {}) };
  if (params.page_location === undefined) {
    params.page_location = page ? `https://dailypaper.app/${PAGE_PATHS[page]}` : DEFAULT_PAGE_LOCATION;
  }
  if (params.page_title === undefined) {
    params.page_title = page ? PAGE_TITLES[page] : DEFAULT_PAGE_TITLE;
  }
  if (page && params.page === undefined) params.page = page;
  return { name: event.name, params };
}

function createNoopInstrumentation(): AnalyticsInstrumentation {
  return {
    track: () => undefined,
    flush: () => Promise.resolve(),
    start: () => undefined,
    stop: () => undefined,
  };
}

export function createAnalyticsInstrumentation(
  options: AnalyticsInstrumentationOptions,
): AnalyticsInstrumentation {
  if (options.enabled === false) return createNoopInstrumentation();

  const windowKind: AnalyticsWindow = options.windowLabel ?? "main";
  const batcher = createAnalyticsBatcher({
    send: options.send,
    maxBatchSize: options.maxBatchSize,
    delayMs: options.batchDelayMs ?? ANALYTICS_BATCH_DELAY_MS,
    maxBurstEvents: options.maxBurstEvents,
    refillIntervalMs: options.refillIntervalMs,
    minBatchIntervalMs: options.minBatchIntervalMs,
    dedupeWindowMs: options.dedupeWindowMs,
  });
  const cleanups: Array<() => void> = [];
  let started = false;
  let stopped = false;
  let onboardingActive = false;
  let onboardingStoreRef: StoreGeneric | null = null;
  let lastPage: AnalyticsPage | null = null;

  function isOnboardingActive(): boolean {
    return onboardingStoreRef ? readStoreFlag(onboardingStoreRef, "active") : onboardingActive;
  }

  function routePage(route: Pick<RouteLocationNormalizedLoaded, "name" | "query">): AnalyticsPage | null {
    if (windowKind === "onboarding" || isOnboardingActive()) return "onboarding";
    const name = typeof route.name === "string" ? route.name : "";
    if (name === "recommend") return route.query.view === "pool" ? "pool" : "recommend";
    if (name === "favorites" || name === "library" || name === "settings") return name;
    return null;
  }

  function resolveCurrentPage(): AnalyticsPage | null {
    return routePage(options.router.currentRoute.value);
  }

  function syncPageView(route: RouteLocationNormalized | RouteLocationNormalizedLoaded = options.router.currentRoute.value): void {
    if (!started || stopped) return;
    const next = routePage(route);
    if (!next) {
      lastPage = null;
      return;
    }
    if (next === lastPage) return;
    lastPage = next;
    batcher.enqueue({
      name: "page_view",
      params: {
        page: next,
        window: windowKind,
        page_location: `https://dailypaper.app/${PAGE_PATHS[next]}`,
        page_title: PAGE_TITLES[next],
      },
    });
  }

  function resolveEventPage(element: Element | null): AnalyticsPage | null {
    if (element?.closest(".onboarding-page")) return "onboarding";
    return resolveCurrentPage();
  }

  function emitUiAction(resolved: ResolvedDomAction, element: Element | null): void {
    if (stopped) return;
    const page = resolveEventPage(element);
    if (!page) return;
    batcher.enqueue(withPageContext({
      name: "ui_action",
      params: {
        action: resolved.action,
        page,
        target: resolved.target,
        window: windowKind,
      },
    }, page));
  }

  function emitBusinessAction(
    storeId: string,
    spec: BusinessActionSpec,
    page: AnalyticsPage | null,
    outcome: "success" | "failed",
  ): void {
    if (stopped) return;
    batcher.enqueue(withPageContext({
      name: spec.event,
      params: {
        module: storeId,
        outcome,
        window: windowKind,
        ...(page ? { page } : {}),
        ...(spec.params ?? {}),
      },
    }, page));
  }

  function attachBusinessActions(store: StoreGeneric): void {
    if (!Object.prototype.hasOwnProperty.call(BUSINESS_ACTION_KEYS_BY_STORE, store.$id)) return;
    const stopAction = store.$onAction(({ name, after, onError }) => {
      const spec = BUSINESS_ACTIONS[`${store.$id}.${name}`];
      if (!spec) return;
      const page = resolveCurrentPage();
      onError(() => emitBusinessAction(store.$id, spec, page, "failed"));
      after(() => emitBusinessAction(store.$id, spec, page, "success"));
    });
    cleanups.push(stopAction);
  }

  options.pinia.use(({ store }) => {
    if (stopped) return;
    if (store.$id === "onboarding") {
      onboardingStoreRef = store;
      onboardingActive = readStoreFlag(store, "active");
      const stop = watch(
        () => readStoreFlag(store, "active"),
        (active) => {
          onboardingActive = active;
          if (started && !stopped) syncPageView();
        },
      );
      cleanups.push(() => {
        stop();
        if (onboardingStoreRef === store) onboardingStoreRef = null;
      });
    }
    attachBusinessActions(store);
  });

  function track(event: AnalyticsEvent): void {
    if (stopped || !isValidAnalyticsName(event.name)) return;
    batcher.enqueue(withPageContext(event, resolveCurrentPage()));
  }

  function start(): void {
    if (started || stopped) return;
    started = true;

    const removeRouteHook = options.router.afterEach((to, _from, failure) => {
      if (!failure) syncPageView(to);
    });
    cleanups.push(removeRouteHook);

    const onClick = (event: Event): void => {
      const mouse = event as MouseEvent;
      const resolved = resolveClickAction(mouse);
      if (resolved) emitUiAction(resolved, event.target instanceof Element ? event.target : null);
    };
    const onChange = (event: Event): void => {
      const resolved = resolveChangeAction(event);
      if (resolved) emitUiAction(resolved, event.target instanceof Element ? event.target : null);
    };
    const onSubmit = (event: Event): void => {
      const resolved = resolveSubmitAction(event);
      if (resolved) emitUiAction(resolved, event.target instanceof Element ? event.target : null);
    };
    const flushPending = (): void => {
      if (!stopped) void batcher.flush();
    };
    const onVisibilityChange = (): void => {
      if (document.visibilityState === "hidden") flushPending();
    };

    document.addEventListener("click", onClick, true);
    document.addEventListener("change", onChange, true);
    document.addEventListener("submit", onSubmit, true);
    document.addEventListener("visibilitychange", onVisibilityChange);
    window.addEventListener("pagehide", flushPending);
    cleanups.push(() => {
      document.removeEventListener("click", onClick, true);
      document.removeEventListener("change", onChange, true);
      document.removeEventListener("submit", onSubmit, true);
      document.removeEventListener("visibilitychange", onVisibilityChange);
      window.removeEventListener("pagehide", flushPending);
    });

    syncPageView();
  }

  function stop(): void {
    if (stopped) return;
    stopped = true;
    started = false;
    for (const cleanup of cleanups.splice(0)) cleanup();
    batcher.dispose();
  }

  return {
    track,
    flush: () => batcher.flush(),
    start,
    stop,
  };
}
