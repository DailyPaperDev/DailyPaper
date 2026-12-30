import { flushPromises } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const hoisted = vi.hoisted(() => ({
  getConfig: null as any,
  saveConfig: null as any,
  setTray: null as any,
  isAutostart: null as any,
  setAutostart: null as any,
}));

vi.mock("../../../src/services/desktop", () => ({
  getDesktopAppConfig: (...args: unknown[]) => hoisted.getConfig(...args),
  saveDesktopAppConfig: (...args: unknown[]) => hoisted.saveConfig(...args),
  setDesktopMinimizeToTray: (...args: unknown[]) => hoisted.setTray(...args),
}));

vi.mock("../../../src/services/system", () => ({
  isAutostartEnabled: (...args: unknown[]) => hoisted.isAutostart(...args),
  setAutostartEnabled: (...args: unknown[]) => hoisted.setAutostart(...args),
}));

import { setAppLocale } from "../../../src/i18n";
import { useConfigStore } from "../../../src/stores/config";
import { useThemeStore } from "../../../src/stores/theme";
import type { AppConfig } from "../../../src/types/api";
import { deferred } from "../helpers";

function patchConfig(value: Record<string, unknown>): Partial<AppConfig> {
  return value as unknown as Partial<AppConfig>;
}

function configFixture(overrides: Partial<AppConfig> = {}): AppConfig {
  return {
    general: { language: "zh-CN", minimizeToTray: false, launchAtStartup: false },
    appearance: {
      theme: "system",
      fontFamily: "system",
      fontSize: 15,
      sidebarCollapsedByDefault: false,
    },
    collector: {
      concurrency: 16,
      maxPerSource: 25,
      sources: {
        europepmc: true,
        pubmed: true,
        biorxiv: true,
        arxiv: true,
        openalex: true,
        frontiers: true,
        mdpi: true,
      },
    },
    ...overrides,
  };
}

beforeEach(() => {
  window.localStorage.clear();
  setActivePinia(createPinia());
  vi.spyOn(window, "matchMedia").mockReturnValue({
    matches: false,
    media: "(prefers-color-scheme: dark)",
    onchange: null,
    addListener: vi.fn(),
    removeListener: vi.fn(),
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
    dispatchEvent: vi.fn(),
  } as unknown as MediaQueryList);
  hoisted.getConfig = vi.fn().mockResolvedValue(configFixture());
  hoisted.saveConfig = vi.fn().mockImplementation(async (next: AppConfig) => next);
  hoisted.setTray = vi.fn().mockResolvedValue(true);
  hoisted.isAutostart = vi.fn().mockResolvedValue(false);
  hoisted.setAutostart = vi.fn().mockResolvedValue(true);
});

afterEach(() => {
  vi.restoreAllMocks();
  setAppLocale("zh-CN");
  const root = document.documentElement;
  root.removeAttribute("data-font");
  root.removeAttribute("lang");
  root.style.removeProperty("--app-font-size");
  root.style.removeProperty("--app-font-family");
});

describe("useConfigStore init", () => {
  it("loads config, applies appearance and syncs autostart state", async () => {
    const loaded = configFixture({
      general: { language: "en-US", minimizeToTray: true, launchAtStartup: false },
      appearance: {
        theme: "dark",
        fontFamily: "serif",
        fontSize: 18,
        sidebarCollapsedByDefault: true,
      },
    });
    hoisted.getConfig.mockResolvedValueOnce(loaded);
    hoisted.isAutostart.mockResolvedValueOnce(true);
    const store = useConfigStore();
    const theme = useThemeStore();

    await store.init();

    expect(hoisted.getConfig).toHaveBeenCalledTimes(1);
    expect(hoisted.setTray).toHaveBeenCalledWith(true);
    expect(store.config).toEqual({
      ...loaded,
      general: { ...loaded.general, launchAtStartup: true },
    });
    expect(hoisted.saveConfig).toHaveBeenCalledWith(expect.objectContaining({
      general: expect.objectContaining({ launchAtStartup: true, language: "en-US" }),
    }));
    expect(document.documentElement.dataset.theme).toBe("dark");
    expect(document.documentElement.dataset.font).toBe("serif");
    expect(document.documentElement.lang).toBe("en-US");
    expect(document.documentElement.dataset.language).toBe("en-US");
    expect(document.documentElement.style.getPropertyValue("--app-font-size")).toBe("18px");
    expect(document.documentElement.style.getPropertyValue("--app-font-family")).toContain("Noto Serif SC");
    expect(theme.preference).toBe("dark");
    expect(window.localStorage.getItem("dailypaper.theme")).toBe("dark");
  });

  it("does not save when autostart matches the stored config", async () => {
    hoisted.isAutostart.mockResolvedValueOnce(false);
    const store = useConfigStore();
    await store.init();
    expect(hoisted.saveConfig).not.toHaveBeenCalled();
    expect(store.config.general.launchAtStartup).toBe(false);
  });

  it("swallows autostart read failures and keeps loaded config", async () => {
    hoisted.isAutostart.mockRejectedValueOnce(new Error("plugin unavailable"));
    const store = useConfigStore();
    await store.init();
    expect(hoisted.saveConfig).not.toHaveBeenCalled();
    expect(store.config.general.language).toBe("zh-CN");
  });

  it("marks the tray unavailable and normalizes the option when init sync fails", async () => {
    hoisted.getConfig.mockResolvedValueOnce(configFixture({
      general: { language: "en-US", minimizeToTray: true, launchAtStartup: false },
    }));
    hoisted.setTray.mockRejectedValueOnce(new Error("no tray"));
    const store = useConfigStore();
    await store.init();
    expect(store.config.general.language).toBe("en-US");
    expect(store.config.general.minimizeToTray).toBe(false);
    expect(store.trayAvailable).toBe(false);
  });

  it("falls back to default appearance when loading config fails", async () => {
    hoisted.getConfig.mockRejectedValueOnce(new Error("corrupt config"));
    const store = useConfigStore();
    await store.init();
    expect(document.documentElement.dataset.font).toBe("system");
    expect(document.documentElement.dataset.theme).toBe("light");
    expect(document.documentElement.lang).toBe("zh-CN");
    expect(document.documentElement.style.getPropertyValue("--app-font-size")).toBe("15px");
    expect(hoisted.setTray).not.toHaveBeenCalled();
    expect(store.config.general.language).toBe("zh-CN");
  });

  it("shares a single in-flight initialization", async () => {
    const pending = deferred<AppConfig>();
    hoisted.getConfig.mockReturnValueOnce(pending.promise);
    const store = useConfigStore();

    const first = store.init();
    const second = store.init();
    await flushPromises();
    expect(hoisted.getConfig).toHaveBeenCalledTimes(1);
    pending.resolve(configFixture());
    await Promise.all([first, second]);
    await store.init();
    expect(hoisted.getConfig).toHaveBeenCalledTimes(1);
  });
});

describe("useConfigStore update and save queue", () => {
  it("merges nested patches and persists them", async () => {
    const store = useConfigStore();
    await store.init();
    hoisted.saveConfig.mockClear();
    hoisted.setTray.mockClear();

    const ok = await store.update(patchConfig({
      general: { language: "en-US" },
      appearance: { fontSize: 16, theme: "dark" },
      collector: { sources: { pubmed: false } },
    }));

    expect(ok).toBe(true);
    expect(hoisted.saveConfig).toHaveBeenCalledWith({
      general: { language: "en-US", minimizeToTray: false, launchAtStartup: false },
      appearance: {
        theme: "dark",
        fontFamily: "system",
        fontSize: 16,
        sidebarCollapsedByDefault: false,
      },
      collector: {
        concurrency: 16,
        maxPerSource: 25,
        sources: {
          europepmc: true,
          pubmed: false,
          biorxiv: true,
          arxiv: true,
          openalex: true,
          frontiers: true,
          mdpi: true,
        },
      },
    });
    expect(store.config.appearance.fontSize).toBe(16);
    expect(store.saving).toBe(false);
    expect(document.documentElement.style.getPropertyValue("--app-font-size")).toBe("16px");
    expect(document.documentElement.dataset.theme).toBe("dark");
    expect(hoisted.setTray).toHaveBeenCalledWith(false);
  });

  it("coalesces concurrent updates and saves the latest config", async () => {
    const store = useConfigStore();
    const firstSave = deferred<AppConfig>();
    const secondSave = deferred<AppConfig>();
    hoisted.saveConfig
      .mockReturnValueOnce(firstSave.promise)
      .mockReturnValueOnce(secondSave.promise);

    const first = store.update(patchConfig({ general: { language: "en-US" } }));
    expect(store.saving).toBe(true);
    expect(hoisted.saveConfig).toHaveBeenCalledTimes(1);

    const second = store.update(patchConfig({ appearance: { fontSize: 20 } }));
    expect(hoisted.saveConfig).toHaveBeenCalledTimes(1);
    await flushPromises();
    expect(hoisted.saveConfig).toHaveBeenCalledTimes(1);

    firstSave.resolve({
      ...configFixture(),
      general: { language: "en-US", minimizeToTray: false, launchAtStartup: false },
    });
    await flushPromises();
    expect(hoisted.saveConfig).toHaveBeenCalledTimes(2);
    const secondTarget = hoisted.saveConfig.mock.calls[1][0];
    expect(secondTarget.general.language).toBe("en-US");
    expect(secondTarget.appearance.fontSize).toBe(20);

    secondSave.resolve({
      ...secondTarget,
      appearance: { ...secondTarget.appearance, fontSize: 21 },
    });
    await expect(Promise.all([first, second])).resolves.toEqual([true, true]);
    expect(store.saving).toBe(false);
    expect(store.config.appearance.fontSize).toBe(21);
    expect(store.lastError).toBe("");
  });

  it("rolls back to the last loaded config when saving fails", async () => {
    const loaded = configFixture({
      general: { language: "en-US", minimizeToTray: true, launchAtStartup: false },
      appearance: { theme: "light", fontFamily: "sans", fontSize: 18, sidebarCollapsedByDefault: false },
    });
    hoisted.getConfig.mockResolvedValueOnce(loaded);
    const store = useConfigStore();
    await store.init();
    hoisted.setTray.mockClear();
    hoisted.saveConfig.mockRejectedValueOnce(new Error("disk full"));

    const ok = await store.update(patchConfig({ appearance: { fontSize: 22 } }));

    expect(ok).toBe(false);
    expect(store.lastError).toBe("disk full");
    expect(store.saving).toBe(false);
    expect(store.config.appearance.fontSize).toBe(18);
    expect(store.config.appearance.fontFamily).toBe("sans");
    expect(store.config.general.language).toBe("en-US");
    expect(document.documentElement.style.getPropertyValue("--app-font-size")).toBe("18px");
    expect(document.documentElement.dataset.font).toBe("sans");
    expect(hoisted.setTray).toHaveBeenLastCalledWith(true);
  });

  it("ignores pending intermediate rollback when a newer update exists", async () => {
    const store = useConfigStore();
    await store.init();
    const firstSave = deferred<AppConfig>();
    const secondSave = deferred<AppConfig>();
    hoisted.saveConfig
      .mockReturnValueOnce(firstSave.promise)
      .mockReturnValueOnce(secondSave.promise);

    const first = store.update(patchConfig({ general: { language: "en-US" } }));
    const second = store.update(patchConfig({ appearance: { fontSize: 20 } }));
    firstSave.reject(new Error("first failed"));
    await flushPromises();
    expect(hoisted.saveConfig).toHaveBeenCalledTimes(2);

    const target = hoisted.saveConfig.mock.calls[1][0];
    secondSave.resolve(target);
    await expect(Promise.all([first, second])).resolves.toEqual([true, true]);
    expect(store.lastError).toBe("");
    expect(store.config.appearance.fontSize).toBe(20);
    expect(store.config.general.language).toBe("en-US");
  });

  it("clears previous errors when a new save succeeds", async () => {
    const store = useConfigStore();
    hoisted.saveConfig.mockRejectedValueOnce(new Error("first failure"));
    await expect(store.update(patchConfig({ general: { language: "en-US" } }))).resolves.toBe(false);
    expect(store.lastError).toBe("first failure");

    hoisted.saveConfig.mockImplementationOnce(async (next: AppConfig) => next);
    await expect(store.update(patchConfig({ appearance: { fontSize: 17 } }))).resolves.toBe(true);
    expect(store.lastError).toBe("");
    expect(store.config.appearance.fontSize).toBe(17);
  });

  it("falls back to the system font stack for unknown font families", async () => {
    const store = useConfigStore();
    await store.update(patchConfig({ appearance: { fontFamily: "unknown" } }));
    expect(document.documentElement.dataset.font).toBe("unknown");
    expect(document.documentElement.style.getPropertyValue("--app-font-family")).toContain("Inter");
  });
});

describe("useConfigStore launch at startup, tray and theme", () => {
  it("enables launch at startup and persists the config", async () => {
    const store = useConfigStore();
    await expect(store.setLaunchAtStartup(true)).resolves.toBe(true);
    expect(hoisted.setAutostart).toHaveBeenCalledWith(true);
    expect(hoisted.saveConfig).toHaveBeenCalledWith(expect.objectContaining({
      general: expect.objectContaining({ launchAtStartup: true }),
    }));
    expect(store.config.general.launchAtStartup).toBe(true);
  });

  it("reports OS autostart failures without saving config", async () => {
    hoisted.setAutostart.mockRejectedValueOnce(new Error("not supported"));
    const store = useConfigStore();
    await expect(store.setLaunchAtStartup(true)).resolves.toBe(false);
    expect(store.lastError).toBe("not supported");
    expect(hoisted.saveConfig).not.toHaveBeenCalled();
    expect(store.config.general.launchAtStartup).toBe(false);
  });

  it("rolls back OS autostart when config persistence fails", async () => {
    hoisted.saveConfig.mockRejectedValueOnce(new Error("save failed"));
    const store = useConfigStore();
    await expect(store.setLaunchAtStartup(true)).resolves.toBe(false);
    expect(hoisted.setAutostart.mock.calls).toEqual([[true], [false]]);
    expect(store.lastError).toBe("save failed");
    expect(store.config.general.launchAtStartup).toBe(false);
  });

  it("swallows rollback failures after a failed save", async () => {
    hoisted.saveConfig.mockRejectedValueOnce(new Error("save failed"));
    hoisted.setAutostart
      .mockResolvedValueOnce(true)
      .mockRejectedValueOnce(new Error("rollback failed"));
    const store = useConfigStore();
    await expect(store.setLaunchAtStartup(true)).resolves.toBe(false);
    expect(hoisted.setAutostart).toHaveBeenCalledTimes(2);
    expect(store.lastError).toBe("save failed");
  });

  it("updates minimize-to-tray through config and backend sync", async () => {
    const store = useConfigStore();
    await expect(store.setMinimizeToTray(true)).resolves.toBe(true);
    expect(store.config.general.minimizeToTray).toBe(true);
    expect(store.trayAvailable).toBe(true);
    expect(hoisted.setTray).toHaveBeenCalledWith(true);
  });

  it("rejects enabling minimize-to-tray when no tray host is available", async () => {
    const store = useConfigStore();
    await store.init();
    hoisted.saveConfig.mockClear();
    hoisted.setTray.mockRejectedValueOnce(new Error("当前系统未提供系统托盘"));
    await expect(store.setMinimizeToTray(true)).resolves.toBe(false);
    expect(store.trayAvailable).toBe(false);
    expect(store.lastError).toBe("当前系统未提供系统托盘");
    expect(store.config.general.minimizeToTray).toBe(false);
    expect(hoisted.saveConfig).not.toHaveBeenCalled();
  });

  it("sets theme preferences in config and the theme store", async () => {
    const store = useConfigStore();
    const theme = useThemeStore();
    await expect(store.setThemePreference("dark")).resolves.toBe(true);
    expect(store.config.appearance.theme).toBe("dark");
    expect(theme.preference).toBe("dark");
    expect(document.documentElement.dataset.theme).toBe("dark");
  });

  it("syncs the theme store preference back into config only when different", async () => {
    const store = useConfigStore();
    const theme = useThemeStore();
    await store.syncThemeFromStore();
    expect(hoisted.saveConfig).not.toHaveBeenCalled();

    theme.setPreference("dark");
    await store.syncThemeFromStore();
    expect(hoisted.saveConfig).toHaveBeenCalledTimes(1);
    expect(hoisted.saveConfig).toHaveBeenCalledWith(expect.objectContaining({
      appearance: expect.objectContaining({ theme: "dark" }),
    }));
    expect(store.config.appearance.theme).toBe("dark");

    await store.syncThemeFromStore();
    expect(hoisted.saveConfig).toHaveBeenCalledTimes(1);
  });
});
