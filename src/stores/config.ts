import { errorMessage } from "../domain";
import { defineStore } from "pinia";
import { ref } from "vue";
import {
  getDesktopAppConfig,
  saveDesktopAppConfig,
  setDesktopMinimizeToTray,
} from "../services/desktop";
import { isAutostartEnabled, setAutostartEnabled } from "../services/system";
import type { AppConfig } from "../types/api";
import { setAppLocale } from "../i18n";
import { useThemeStore } from "./theme";

function defaultAppConfig(): AppConfig {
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
  };
}

const FONT_STACKS: Record<string, string> = {
  system: 'Inter, "Noto Sans SC", "PingFang SC", "Microsoft YaHei", system-ui, sans-serif',
  sans: '"Noto Sans SC", "Source Han Sans SC", "PingFang SC", "Microsoft YaHei", sans-serif',
  serif: '"Noto Serif SC", "Source Han Serif SC", Georgia, "Times New Roman", serif',
  mono: '"JetBrains Mono", "Fira Code", ui-monospace, SFMono-Regular, Menlo, monospace',
};

export const useConfigStore = defineStore("config", () => {
  const theme = useThemeStore();
  const config = ref<AppConfig>(defaultAppConfig());
  const trayAvailable = ref(true);
  const saving = ref(false);
  const lastError = ref("");
  let initializing: Promise<void> | null = null;

  function applyAppearance(value: AppConfig): void {
    theme.setPreference(value.appearance.theme);
    const root = document.documentElement;
    root.dataset.font = value.appearance.fontFamily;
    setAppLocale(value.general.language);
    root.style.setProperty("--app-font-size", `${value.appearance.fontSize}px`);
    root.style.setProperty(
      "--app-font-family",
      FONT_STACKS[value.appearance.fontFamily] || FONT_STACKS.system,
    );
  }

  async function syncBackendRuntime(value: AppConfig): Promise<boolean> {
    try {
      await setDesktopMinimizeToTray(value.general.minimizeToTray);
      if (value.general.minimizeToTray) trayAvailable.value = true;
      return true;
    } catch {
      // 无系统托盘（如未运行 StatusNotifierWatcher 的 Linux 环境）时降级为普通最小化。
      trayAvailable.value = false;
      return false;
    }
  }

  async function init(): Promise<void> {
    if (initializing) return initializing;
    initializing = (async () => {
      try {
        let data = await getDesktopAppConfig();
        const traySynced = await syncBackendRuntime(data);
        if (!traySynced && data.general.minimizeToTray) {
          // 当前环境没有托盘宿主时不要保留会隐藏窗口的失效配置。
          data = { ...data, general: { ...data.general, minimizeToTray: false } };
        }
        config.value = data;
        lastSavedConfig = data;
        applyAppearance(data);
        try {
          const actual = await isAutostartEnabled();
          if (actual !== data.general.launchAtStartup) {
            const next: AppConfig = {
              ...data,
              general: { ...data.general, launchAtStartup: actual },
            };
            const saved = await saveDesktopAppConfig(next);
            config.value = saved;
            lastSavedConfig = saved;
            applyAppearance(saved);
          }
        } catch {
          // Autostart plugin may be unavailable in some environments.
        }
      } catch {
        applyAppearance(config.value);
      }
    })();
    return initializing;
  }

  let pendingConfig: AppConfig | null = null;
  let activeSave: Promise<boolean> | null = null;
  let lastSavedConfig: AppConfig = config.value;

  async function flushSaves(): Promise<boolean> {
    let ok = true;
    while (pendingConfig) {
      const target = pendingConfig;
      pendingConfig = null;
      saving.value = true;
      try {
        const saved = await saveDesktopAppConfig(target);
        lastSavedConfig = saved;
        if (!pendingConfig) {
          config.value = saved;
          applyAppearance(saved);
          await syncBackendRuntime(saved);
        }
      } catch (error) {
        if (!pendingConfig) {
          lastError.value = errorMessage(error);
          config.value = lastSavedConfig;
          applyAppearance(lastSavedConfig);
          await syncBackendRuntime(lastSavedConfig);
          ok = false;
        }
      }
    }
    saving.value = false;
    return ok;
  }

  async function save(next: AppConfig): Promise<boolean> {
    lastError.value = "";
    config.value = next;
    applyAppearance(next);
    pendingConfig = next;
    if (!activeSave) {
      activeSave = flushSaves().finally(() => {
        activeSave = null;
      });
    }
    return activeSave;
  }

  async function update(patch: Partial<AppConfig>): Promise<boolean> {
    return save({
      general: { ...config.value.general, ...(patch.general || {}) },
      appearance: { ...config.value.appearance, ...(patch.appearance || {}) },
      collector: {
        ...config.value.collector,
        ...(patch.collector || {}),
        sources: {
          ...config.value.collector.sources,
          ...(patch.collector?.sources || {}),
        },
      },
    });
  }

  async function setLaunchAtStartup(enabled: boolean): Promise<boolean> {
    try {
      await setAutostartEnabled(enabled);
    } catch (error) {
      lastError.value = errorMessage(error);
      return false;
    }
    const ok = await update({ general: { ...config.value.general, launchAtStartup: enabled } });
    if (!ok) {
      // Roll back OS registration when config persistence fails.
      try {
        await setAutostartEnabled(!enabled);
      } catch {
        // Ignore rollback failure; the settings page surfaces the save error.
      }
    }
    return ok;
  }

  async function setMinimizeToTray(enabled: boolean): Promise<boolean> {
    if (!enabled) {
      return update({ general: { ...config.value.general, minimizeToTray: false } });
    }
    const previous = config.value;
    config.value = { ...previous, general: { ...previous.general, minimizeToTray: true } };
    try {
      await setDesktopMinimizeToTray(true);
      trayAvailable.value = true;
    } catch (error) {
      trayAvailable.value = false;
      lastError.value = errorMessage(error);
      config.value = previous;
      return false;
    }
    return update({ general: { ...config.value.general, minimizeToTray: true } });
  }

  async function setThemePreference(preference: AppConfig["appearance"]["theme"]): Promise<boolean> {
    return update({ appearance: { ...config.value.appearance, theme: preference } });
  }

  async function syncThemeFromStore(): Promise<void> {
    if (config.value.appearance.theme === theme.preference) return;
    await update({ appearance: { ...config.value.appearance, theme: theme.preference } });
  }

  return {
    config,
    trayAvailable,
    saving,
    lastError,
    init,
    update,
    setLaunchAtStartup,
    setMinimizeToTray,
    setThemePreference,
    syncThemeFromStore,
  };
});
