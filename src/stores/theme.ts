import { defineStore } from "pinia";
import { computed, ref, watch } from "vue";
import { readStorage, removeStorage, writeStorage } from "../domain";

export type ThemePreference = "system" | "light" | "dark";
export type ResolvedTheme = "light" | "dark";

export const THEME_KEY = "dailypaper.theme";
const LEGACY_PDF_THEME_KEY = "dailypaper.pdfTheme";
const THEME_COLORS: Record<ResolvedTheme, string> = {
  light: "#f4f3ee",
  dark: "#0f1110",
};

function isPreference(value: string | null): value is ThemePreference {
  return value === "system" || value === "light" || value === "dark";
}

function loadPreference(): ThemePreference {
  const stored = readStorage(THEME_KEY);
  if (isPreference(stored)) return stored;
  const legacy = readStorage(LEGACY_PDF_THEME_KEY);
  if (legacy === "light" || legacy === "dark") {
    writeStorage(THEME_KEY, legacy);
    removeStorage(LEGACY_PDF_THEME_KEY);
    return legacy;
  }
  return "system";
}

function persistPreference(value: ThemePreference): void {
  writeStorage(THEME_KEY, value);
}

function applyTheme(value: ResolvedTheme): void {
  document.documentElement.dataset.theme = value;
  const meta = document.querySelector<HTMLMetaElement>('meta[name="theme-color"]');
  if (meta) meta.content = THEME_COLORS[value];
}

export const useThemeStore = defineStore("theme", () => {
  const preference = ref<ThemePreference>(loadPreference());
  const media = typeof window.matchMedia === "function"
    ? window.matchMedia("(prefers-color-scheme: dark)")
    : null;
  const systemDark = ref(media?.matches ?? false);
  const resolved = computed<ResolvedTheme>(() => (
    preference.value === "system" ? (systemDark.value ? "dark" : "light") : preference.value
  ));

  if (media) {
    const update = (event: MediaQueryListEvent): void => {
      systemDark.value = event.matches;
    };
    if (typeof media.addEventListener === "function") media.addEventListener("change", update);
    else if (typeof media.addListener === "function") media.addListener(update);
  }

  watch(resolved, applyTheme, { immediate: true });

  function setPreference(next: ThemePreference): void {
    if (!isPreference(next)) return;
    preference.value = next;
    persistPreference(next);
  }

  function toggle(): void {
    setPreference(resolved.value === "dark" ? "light" : "dark");
  }

  return { preference, resolved, setPreference, toggle };
});
