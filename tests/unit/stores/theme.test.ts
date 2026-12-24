import { createPinia, setActivePinia } from "pinia";
import { nextTick } from "vue";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useThemeStore } from "../../../src/stores/theme";

type ThemeListener = (event: MediaQueryListEvent) => void;

function mockMatchMedia(initialMatches: boolean) {
  const listeners: ThemeListener[] = [];
  const mql = {
    matches: initialMatches,
    media: "(prefers-color-scheme: dark)",
    onchange: null,
    addListener: vi.fn((listener: ThemeListener) => listeners.push(listener)),
    removeListener: vi.fn(),
    addEventListener: vi.fn((_type: string, listener: ThemeListener) => listeners.push(listener)),
    removeEventListener: vi.fn(),
    dispatchEvent: vi.fn(),
  };
  vi.spyOn(window, "matchMedia").mockReturnValue(mql as unknown as MediaQueryList);
  return {
    mql,
    emit(matches: boolean) {
      mql.matches = matches;
      for (const listener of listeners) {
        listener({ matches, media: mql.media } as MediaQueryListEvent);
      }
    },
  };
}

let meta: HTMLMetaElement | null = null;

beforeEach(() => {
  window.localStorage.clear();
  setActivePinia(createPinia());
  meta = document.createElement("meta");
  meta.name = "theme-color";
  meta.content = "";
  document.head.appendChild(meta);
});

afterEach(() => {
  document.documentElement.removeAttribute("data-theme");
  meta?.remove();
  meta = null;
  vi.restoreAllMocks();
});

describe("useThemeStore", () => {
  it("defaults to system preference and applies the resolved light theme", () => {
    mockMatchMedia(false);
    const store = useThemeStore();
    expect(store.preference).toBe("system");
    expect(store.resolved).toBe("light");
    expect(document.documentElement.dataset.theme).toBe("light");
    expect(meta?.content).toBe("#f4f3ee");
  });

  it("resolves system preference to dark when the OS prefers dark", () => {
    mockMatchMedia(true);
    const store = useThemeStore();
    expect(store.preference).toBe("system");
    expect(store.resolved).toBe("dark");
    expect(document.documentElement.dataset.theme).toBe("dark");
    expect(meta?.content).toBe("#0f1110");
  });

  it("loads a persisted valid preference", () => {
    window.localStorage.setItem("dailypaper.theme", "light");
    mockMatchMedia(true);
    const store = useThemeStore();
    expect(store.preference).toBe("light");
    expect(store.resolved).toBe("light");
    expect(document.documentElement.dataset.theme).toBe("light");
  });

  it("migrates the legacy PDF theme preference and removes the old key", () => {
    window.localStorage.setItem("dailypaper.pdfTheme", "dark");
    mockMatchMedia(false);
    const store = useThemeStore();
    expect(store.preference).toBe("dark");
    expect(store.resolved).toBe("dark");
    expect(window.localStorage.getItem("dailypaper.theme")).toBe("dark");
    expect(window.localStorage.getItem("dailypaper.pdfTheme")).toBeNull();
  });

  it("ignores invalid stored preferences", () => {
    window.localStorage.setItem("dailypaper.theme", "sepia");
    window.localStorage.setItem("dailypaper.pdfTheme", "blue");
    mockMatchMedia(false);
    const store = useThemeStore();
    expect(store.preference).toBe("system");
    expect(store.resolved).toBe("light");
  });

  it("persists explicit preferences and ignores invalid values", () => {
    mockMatchMedia(true);
    const store = useThemeStore();
    store.setPreference("light");
    expect(store.preference).toBe("light");
    expect(store.resolved).toBe("light");
    expect(window.localStorage.getItem("dailypaper.theme")).toBe("light");

    store.setPreference("sepia" as never);
    expect(store.preference).toBe("light");
    expect(window.localStorage.getItem("dailypaper.theme")).toBe("light");
  });

  it("toggles between resolved light and dark", () => {
    mockMatchMedia(false);
    const store = useThemeStore();
    expect(store.resolved).toBe("light");

    store.toggle();
    expect(store.preference).toBe("dark");
    expect(store.resolved).toBe("dark");
    expect(window.localStorage.getItem("dailypaper.theme")).toBe("dark");

    store.toggle();
    expect(store.preference).toBe("light");
    expect(store.resolved).toBe("light");
    expect(window.localStorage.getItem("dailypaper.theme")).toBe("light");
  });

  it("reacts to system theme changes while in system mode", async () => {
    const media = mockMatchMedia(false);
    const store = useThemeStore();
    expect(store.resolved).toBe("light");

    media.emit(true);
    await nextTick();
    expect(store.resolved).toBe("dark");
    expect(document.documentElement.dataset.theme).toBe("dark");
    expect(meta?.content).toBe("#0f1110");

    media.emit(false);
    await nextTick();
    expect(store.resolved).toBe("light");
    expect(document.documentElement.dataset.theme).toBe("light");
    expect(meta?.content).toBe("#f4f3ee");
    expect(media.mql.addEventListener).toHaveBeenCalled();
  });

  it("ignores system theme changes when an explicit preference is active", async () => {
    const media = mockMatchMedia(false);
    const store = useThemeStore();
    store.setPreference("light");
    media.emit(true);
    await nextTick();
    expect(store.resolved).toBe("light");
    expect(document.documentElement.dataset.theme).toBe("light");
  });
});
