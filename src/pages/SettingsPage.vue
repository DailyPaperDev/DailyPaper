<script setup lang="ts">
import { getVersion } from "@tauri-apps/api/app";
import { computed, nextTick, onMounted, ref, watch } from "vue";
import { useRoute } from "vue-router";
import { errorMessage, iconSvg, sourceLabel, type IconName } from "../domain";
import { APP_CHANGELOG, changelogText } from "../domain/changelog";
import { applyQueryPatch, currentRouteTarget, useRouteWriter } from "../composables/useUrlQuery";
import { parseSettingsRouteState, type SettingsSection } from "../domain/urlState";
import {
  providerOption,
  providerOptions,
  switchProviderDefaults,
  type ProviderType,
} from "../domain/providers";
import { openDesktopExternalUrl, openDesktopOnboardingWindow } from "../services/desktop";
import { getLocalPathsApi, getPathMigrationStatusApi, migrateDataDirApi } from "../services/paths";
import { pickDirectory } from "../services/system";
import RecommendationSettings from "../components/preferences/RecommendationSettings.vue";
import CollectRangePicker from "../components/collector/CollectRangePicker.vue";
import AppSelect from "../components/ui/AppSelect.vue";
import {
  collectRangeError,
  collectRangeRequest,
  defaultCollectRangeValue,
  type CollectRangeValue,
} from "../domain/collectRange";
import { useI18n } from "vue-i18n";

const { t } = useI18n();
import { useAppStore } from "../stores/app";
import { useConfirmStore } from "../stores/confirm";
import { useCollectorStore } from "../stores/collector";
import { useConfigStore } from "../stores/config";
import { useContentStore } from "../stores/content";
import { useOnboardingStore } from "../stores/onboarding";
import { usePdfStore } from "../stores/pdf";
import { useReadingStore } from "../stores/reading";
import { useSettingsStore } from "../stores/settings";
import { useUiStore } from "../stores/ui";
import type {
  AiFeatureKey,
  AiProvider,
  AppLanguage,
  AppearanceConfig,
  DataMigrationResponse,
  MigrationProgress,
  PathsResponse,
} from "../types/api";

const GITHUB_URL = "https://github.com/DailyPaperDev/DailyPaper";
const SOURCE_OPTIONS = [
  { id: "europepmc", label: "Europe PMC" },
  { id: "pubmed", label: "PubMed" },
  { id: "biorxiv", label: "bioRxiv" },
];

interface SettingsNavItem {
  id: SettingsSection;
  label: string;
  icon: IconName;
}

const NAV_ITEMS = computed<SettingsNavItem[]>(() => [
  { id: "app", label: t("settingsPage.nav.app"), icon: "settings" },
  { id: "appearance", label: t("settingsPage.nav.appearance"), icon: "sun" },
  { id: "collector", label: t("settingsPage.nav.collector"), icon: "library" },
  { id: "ai", label: t("settingsPage.nav.ai"), icon: "sparkles" },
  { id: "data", label: t("settingsPage.nav.data"), icon: "database" },
  { id: "recommend", label: t("settingsPage.nav.recommend"), icon: "sliders-horizontal" },
]);

const THEME_OPTIONS = computed(() => [
  { value: "system", label: t("settingsPage.appearance.themeSystem") },
  { value: "light", label: t("settingsPage.appearance.themeLight") },
  { value: "dark", label: t("settingsPage.appearance.themeDark") },
]);
const providerSelectOptions = computed(() => providerOptions());

const route = useRoute();
const writer = useRouteWriter();
const app = useAppStore();
const config = useConfigStore();
const content = useContentStore();
const settings = useSettingsStore();
const collector = useCollectorStore();
const pdf = usePdfStore();
const onboarding = useOnboardingStore();
const reading = useReadingStore();
const ui = useUiStore();

const activeSection = ref<SettingsSection>("app");
const currentSection = computed(() => NAV_ITEMS.value.find((item) => item.id === activeSection.value) || NAV_ITEMS.value[0]);
const showJournals = ref(true);
const showSchedule = ref(false);
const providerAdvancedOpen = ref(false);
const changelogOpen = ref(false);
const scheduleDraft = ref<string[]>([]);
const scheduleEnabled = ref(true);
const scheduleSaving = ref(false);
const scheduleError = ref("");
const showProviderForm = ref(false);
const localPaths = ref<PathsResponse | null>(null);
const showPathEditor = ref(false);
const newDataDir = ref("");
const migrating = ref(false);
const migrationProgress = ref<MigrationProgress | null>(null);
const pathError = ref("");
const editing = ref<AiProvider | null>(null);
const previousType = ref<ProviderType>("openai-compatible");
const form = ref({
  name: "",
  providerType: "openai-compatible" as ProviderType,
  baseUrl: "",
  model: "",
  apiKey: "",
  isDefault: false,
});

const appVersion = ref("");
const autostartBusy = ref(false);
const trayBusy = ref(false);
const appearanceSaving = ref(false);
const collectorPrefsSaving = ref(false);
const collectorConcurrency = ref(config.config.collector.concurrency);
const collectorMaxPerSource = ref(config.config.collector.maxPerSource);
const collectorSources = ref<Record<string, boolean>>({ ...config.config.collector.sources });
const collectRange = ref<CollectRangeValue>(defaultCollectRangeValue());

const isNew = computed(() => editing.value === null);
const modelHint = computed(() => providerOption(form.value.providerType).modelHint);
const coreJournals = computed(() => collector.journalGroups.core);
const extendedJournals = computed(() => collector.journalGroups.extended);
const selectedCount = computed(() => collector.selectedJournals.length);
const updateStatusText = computed(() => {
  switch (app.appUpdateStatus) {
    case "checking":
      return t("settingsPage.updates.statusChecking");
    case "downloading":
      return app.appUpdateProgress === null
        ? t("settingsPage.updates.statusDownloadingUnknown")
        : t("settingsPage.updates.statusDownloadingPercent", { progress: app.appUpdateProgress });
    case "ready":
      return t("settingsPage.updates.statusReady", { version: app.appUpdateVersion });
    case "installing":
      return t("settingsPage.updates.statusInstalling");
    case "error":
      return app.appUpdateError || t("settingsPage.updates.statusError");
    default:
      return appVersion.value
        ? t("settingsPage.updates.currentVersion", { version: appVersion.value })
        : t("settingsPage.updates.checkPrompt");
  }
});
const updateActionLabel = computed(() => {
  if (app.appUpdateStatus === "ready") return t("settingsPage.updates.restartUpgrade");
  if (app.appUpdateStatus === "error") return t("settingsPage.updates.retry");
  return t("settingsPage.updates.check");
});
const updateActionIsPrimary = computed(() => app.appUpdateStatus === "ready" || app.appUpdateStatus === "error");
let urlHydrated = false;
let collectorPrefsTimer: number | undefined;
let scheduleSaveTimer: number | undefined;
let journalsSaveTimer: number | undefined;
let providerSaveTimer: number | undefined;
const providerSaving = ref(false);
const canSaveProviderKey = computed(() => !providerSaving.value && Boolean(form.value.apiKey.trim()));

watch(
  () => config.config.collector,
  (value) => {
    collectorConcurrency.value = value.concurrency;
    collectorMaxPerSource.value = value.maxPerSource;
    collectorSources.value = { ...value.sources };
  },
  { deep: true },
);

async function checkUpdates(): Promise<void> {
  await app.checkForUpdates(false);
  await app.checkAppUpdate(true);
}

async function onUpdateAction(): Promise<void> {
  if (app.appUpdateStatus === "ready") {
    await app.installAppUpdate();
    return;
  }
  if (app.appUpdateStatus === "error") {
    await app.retryAppUpdate();
    return;
  }
  await checkUpdates();
}

function writeUrlState(): void {
  void writer.write((current) => {
    if (current.name !== "settings") return null;
    const query = applyQueryPatch(current.query, {
      section: activeSection.value !== "app" ? activeSection.value : null,
      journals: activeSection.value === "collector" && showJournals.value ? "1" : null,
      schedule: showSchedule.value ? "1" : null,
      paths: showPathEditor.value ? "1" : null,
      provider: showProviderForm.value ? (editing.value?.id ?? "new") : null,
      advanced: showProviderForm.value && providerAdvancedOpen.value ? "1" : null,
    });
    return currentRouteTarget(current, query);
  });
}

function initScheduleDraft(): void {
  scheduleError.value = "";
  const configured = collector.schedule.times || [];
  scheduleDraft.value = configured.length ? [...configured] : ["06:00"];
  scheduleEnabled.value = collector.schedule.enabled;
}

function applyUrlState(): void {
  if (route.name !== "settings") return;
  const state = parseSettingsRouteState(route.query);
  if (activeSection.value !== state.section) activeSection.value = state.section;
  if (activeSection.value === "collector") {
    if (state.journals) showJournals.value = true;
  }

  if (state.paths) {
    if (!showPathEditor.value) {
      pathError.value = "";
      newDataDir.value = "";
      showPathEditor.value = true;
    }
  } else if (showPathEditor.value) {
    showPathEditor.value = false;
  }

  if (state.schedule) {
    if (!showSchedule.value) {
      initScheduleDraft();
      showSchedule.value = true;
    }
  } else if (showSchedule.value) {
    showSchedule.value = false;
  }

  if (state.provider === null) {
    if (showProviderForm.value) cancelForm();
    else if (providerAdvancedOpen.value) providerAdvancedOpen.value = false;
  } else if (state.provider === "new") {
    if (!showProviderForm.value || editing.value !== null) resetForm(null);
    providerAdvancedOpen.value = state.advanced;
  } else {
    const found = settings.providers.find((item) => item.id === state.provider);
    if (found) {
      if (!showProviderForm.value || editing.value?.id !== found.id) resetForm(found);
      providerAdvancedOpen.value = state.advanced;
    } else {
      if (showProviderForm.value) cancelForm();
      else providerAdvancedOpen.value = false;
    }
  }
}

watch(
  () => [
    activeSection.value,
    showJournals.value,
    showSchedule.value,
    showPathEditor.value,
    showProviderForm.value,
    editing.value?.id ?? null,
    providerAdvancedOpen.value,
  ],
  () => {
    if (urlHydrated) writeUrlState();
  },
);

watch(() => route.fullPath, () => {
  if (route.name !== "settings" || !urlHydrated || writer.isWriting()) return;
  applyUrlState();
});

function selectSection(section: SettingsSection): void {
  activeSection.value = section;
  if (section === "ai" && !settings.activeProvider?.configured && !showProviderForm.value) {
    startCreate();
  }
}

onMounted(async () => {
  await Promise.all([settings.refresh(), collector.refresh(true), collector.refreshJournals(), pdf.refresh()]);
  applyUrlState();
  if (activeSection.value === "ai" && !settings.activeProvider?.configured && !showProviderForm.value) {
    startCreate();
  }
  urlHydrated = true;
  writeUrlState();
  void getVersion().then((version) => { appVersion.value = version; }).catch(() => undefined);
  void getLocalPathsApi().then((info) => { localPaths.value = info; }).catch(() => undefined);
  if (reading.pendingTranslationPaperId) {
    await nextTick();
    document.getElementById("ai-api-key-input")?.focus();
  }
});

async function onAutostartChange(event: Event): Promise<void> {
  const target = event.target as HTMLInputElement;
  const wanted = target.checked;
  autostartBusy.value = true;
  try {
    const ok = await config.setLaunchAtStartup(wanted);
    if (!ok) {
      target.checked = !wanted;
      ui.showToast(t("settingsPage.toasts.autostartFailed", { error: config.lastError || t("common.unknownError") }), true);
    } else {
      ui.showToast(wanted ? t("settingsPage.toasts.autostartOn") : t("settingsPage.toasts.autostartOff"));
    }
  } finally {
    autostartBusy.value = false;
  }
}

async function onMinimizeToTrayChange(event: Event): Promise<void> {
  const target = event.target as HTMLInputElement;
  const wanted = target.checked;
  trayBusy.value = true;
  try {
    const ok = await config.setMinimizeToTray(wanted);
    if (!ok) {
      target.checked = !wanted;
      ui.showToast(t("settingsPage.toasts.trayFailed", { error: config.lastError || t("common.unknownError") }), true);
    } else {
      ui.showToast(wanted ? t("settingsPage.toasts.trayOn") : t("settingsPage.toasts.trayOff"));
    }
  } finally {
    trayBusy.value = false;
  }
}

async function reopenOnboarding(): Promise<void> {
  try {
    await openDesktopOnboardingWindow();
  } catch (error) {
    ui.showToast(t("settingsPage.toasts.onboardingFailed", { error: errorMessage(error) }), true);
  }
}

async function openGithub(): Promise<void> {
  try {
    await openDesktopExternalUrl(GITHUB_URL);
  } catch (error) {
    ui.showToast(t("settingsPage.toasts.githubFailed", { error: errorMessage(error) }), true);
  }
}

function onChangelogToggle(event: Event): void {
  const target = event.target;
  if (target instanceof HTMLDetailsElement && target.open !== changelogOpen.value) {
    changelogOpen.value = target.open;
  }
}

async function saveAppearance(patch: Partial<AppearanceConfig>, successText = ""): Promise<boolean> {
  appearanceSaving.value = true;
  try {
    const ok = await config.update({
      appearance: { ...config.config.appearance, ...patch },
    });
    if (!ok) {
      ui.showToast(t("settingsPage.toasts.appearanceFailed", { error: config.lastError || t("common.unknownError") }), true);
    } else if (successText) {
      ui.showToast(successText);
    }
    return ok;
  } finally {
    appearanceSaving.value = false;
  }
}

async function chooseTheme(theme: AppearanceConfig["theme"]): Promise<void> {
  if (config.config.appearance.theme === theme) return;
  if (!(await config.setThemePreference(theme))) {
    ui.showToast(t("settingsPage.toasts.themeFailed", { error: config.lastError || t("common.unknownError") }), true);
  }
}

async function chooseLanguage(value: AppLanguage): Promise<void> {
  if (config.config.general.language === value) return;
  const ok = await config.update({
    general: { ...config.config.general, language: value },
  });
  if (!ok) ui.showToast(t("settingsPage.toasts.languageFailed", { error: config.lastError || t("common.unknownError") }), true);
}

async function onSidebarDefaultChange(event: Event): Promise<void> {
  const target = event.target as HTMLInputElement;
  const ok = await saveAppearance({ sidebarCollapsedByDefault: target.checked });
  if (!ok) target.checked = !target.checked;
}

function scheduleCollectorPrefsSave(): void {
  if (collectorPrefsTimer !== undefined) window.clearTimeout(collectorPrefsTimer);
  collectorPrefsTimer = window.setTimeout(() => {
    collectorPrefsTimer = undefined;
    void saveCollectorPrefs(true);
  }, 350);
}

async function saveCollectorPrefs(silent = false): Promise<void> {
  if (collectorPrefsTimer !== undefined) {
    window.clearTimeout(collectorPrefsTimer);
    collectorPrefsTimer = undefined;
  }
  const concurrency = Math.round(Number(collectorConcurrency.value));
  const maxPerSource = Math.round(Number(collectorMaxPerSource.value));
  if (!Number.isFinite(concurrency) || concurrency < 1 || concurrency > 32) {
    if (!silent) ui.showToast(t("settingsPage.toasts.concurrencyRange"), true);
    return;
  }
  if (!Number.isFinite(maxPerSource) || maxPerSource < 1 || maxPerSource > 200) {
    if (!silent) ui.showToast(t("settingsPage.toasts.maxPerSourceRange"), true);
    return;
  }
  if (!Object.values(collectorSources.value).some(Boolean)) {
    if (!silent) ui.showToast(t("settingsPage.toasts.atLeastOneSource"), true);
    return;
  }
  collectorPrefsSaving.value = true;
  try {
    const ok = await config.update({
      collector: {
        concurrency,
        maxPerSource,
        sources: { ...collectorSources.value },
      },
    });
    if (!ok) ui.showToast(t("settingsPage.toasts.saveCollectorFailed", { error: config.lastError || t("common.unknownError") }), true);
  } finally {
    collectorPrefsSaving.value = false;
  }
}

async function collectNow(): Promise<void> {
  if (collector.running || migrating.value) return;
  const rangeError = collectRangeError(collectRange.value);
  if (rangeError) {
    ui.showToast(t(`collectRange.errors.${rangeError}`), true);
    return;
  }
  const range = collectRangeRequest(collectRange.value);
  if (!range) return;
  await collector.trigger(true, range);
}

function onCollectorSourceChange(sourceId: string, event: Event): void {
  const target = event.target as HTMLInputElement;
  const next = { ...collectorSources.value, [sourceId]: target.checked };
  if (!Object.values(next).some(Boolean)) {
    target.checked = true;
    ui.showToast(t("settingsPage.toasts.atLeastOneSource"), true);
    return;
  }
  collectorSources.value = next;
  void saveCollectorPrefs();
}

async function onAutoDownloadChange(event: Event): Promise<void> {
  const target = event.target as HTMLInputElement;
  void pdf.setAutoDownload(target.checked);
}

async function onFeatureChange(key: AiFeatureKey, event: Event): Promise<void> {
  const target = event.target as HTMLInputElement;
  const wanted = target.checked;
  const ok = await settings.setFeature(key, wanted);
  if (!ok) target.checked = !wanted;
}

function resetForm(provider: AiProvider | null): void {
  if (providerSaveTimer !== undefined) {
    window.clearTimeout(providerSaveTimer);
    providerSaveTimer = undefined;
  }
  providerAdvancedOpen.value = false;
  if (provider) {
    editing.value = provider;
    previousType.value = provider.providerType;
    form.value = {
      name: provider.name,
      providerType: provider.providerType,
      baseUrl: provider.baseUrl,
      model: provider.model,
      apiKey: "",
      isDefault: provider.isDefault,
    };
  } else {
    const active = settings.activeProvider;
    const type = active?.providerType || "openai-compatible";
    editing.value = null;
    previousType.value = type;
    form.value = {
      name: active?.name || t("settingsPage.ai.namePlaceholder"),
      providerType: type,
      baseUrl: active?.baseUrl || providerOption(type).baseUrl,
      model: "",
      apiKey: "",
      isDefault: !active || active.isDefault,
    };
  }
  showProviderForm.value = true;
}

function startCreate(): void {
  resetForm(null);
}

function startEdit(provider: AiProvider): void {
  resetForm(provider);
}

function cancelForm(): void {
  if (providerSaveTimer !== undefined) {
    window.clearTimeout(providerSaveTimer);
    providerSaveTimer = undefined;
  }
  showProviderForm.value = false;
  editing.value = null;
  form.value.apiKey = "";
  providerAdvancedOpen.value = false;
}

function onProviderDetailsToggle(event: Event): void {
  const target = event.target;
  if (target instanceof HTMLDetailsElement && target.open !== providerAdvancedOpen.value) {
    providerAdvancedOpen.value = target.open;
  }
}

function onProviderTypeChange(value: string): void {
  const next = value as ProviderType;
  form.value.providerType = next;
  const defaults = switchProviderDefaults(previousType.value, next, form.value.baseUrl, form.value.model);
  form.value.baseUrl = defaults.baseUrl;
  form.value.model = defaults.model;
  previousType.value = next;
  scheduleProviderSave();
}

function scheduleProviderSave(): void {
  if (providerSaveTimer !== undefined) window.clearTimeout(providerSaveTimer);
  providerSaveTimer = window.setTimeout(() => {
    providerSaveTimer = undefined;
    void autoSaveProvider();
  }, 700);
}

async function autoSaveProvider(): Promise<void> {
  if (providerSaveTimer !== undefined) {
    window.clearTimeout(providerSaveTimer);
    providerSaveTimer = undefined;
  }
  if (!showProviderForm.value || isNew.value) return;
  if (providerSaving.value) {
    scheduleProviderSave();
    return;
  }
  const name = form.value.name.trim();
  const model = form.value.model.trim();
  const baseUrl = form.value.baseUrl.trim();
  if (!name || !model || !baseUrl) return;
  const providerType = form.value.providerType;
  providerSaving.value = true;
  try {
    if (editing.value) {
      const ok = await settings.update(editing.value.id, {
        name,
        providerType,
        baseUrl,
        model,
        apiKey: "",
        isDefault: form.value.isDefault,
      }, true);
      if (ok) {
        const updated = settings.providers.find((item) => item.id === editing.value?.id);
        if (updated) editing.value = updated;
      }
    }
  } finally {
    providerSaving.value = false;
  }
}

async function saveProviderKey(): Promise<void> {
  if (providerSaveTimer !== undefined) {
    window.clearTimeout(providerSaveTimer);
    providerSaveTimer = undefined;
  }
  if (!showProviderForm.value || providerSaving.value) return;
  const name = form.value.name.trim();
  const model = form.value.model.trim();
  const baseUrl = form.value.baseUrl.trim();
  const apiKey = form.value.apiKey.trim();
  if (!apiKey) return;
  if (!name || !model || !baseUrl) {
    ui.showToast(t("settingsPage.toasts.providerFieldsRequired"), true);
    return;
  }
  const providerType = form.value.providerType;
  providerSaving.value = true;
  try {
    if (isNew.value) {
      const knownIds = new Set(settings.providers.map((item) => item.id));
      const ok = await settings.create({
        name,
        providerType,
        baseUrl,
        model,
        apiKey,
        isDefault: form.value.isDefault,
      }, true);
      if (!ok) return;
      const created = settings.providers.find((item) => !knownIds.has(item.id));
      if (created) {
        editing.value = created;
        previousType.value = created.providerType;
        form.value = {
          name: created.name,
          providerType: created.providerType,
          baseUrl: created.baseUrl,
          model: created.model,
          apiKey: "",
          isDefault: created.isDefault,
        };
      }
    } else if (editing.value) {
      const ok = await settings.update(editing.value.id, {
        name,
        providerType,
        baseUrl,
        model,
        apiKey,
        isDefault: form.value.isDefault,
      }, true);
      if (!ok) return;
      form.value.apiKey = "";
      const updated = settings.providers.find((item) => item.id === editing.value?.id);
      if (updated) editing.value = updated;
    }
    ui.showToast(t("settingsPage.toasts.apiKeySaved"));
  } finally {
    providerSaving.value = false;
  }
}

function failText(source: { source: string; error: string | null }): string {
  return t("settingsPage.toasts.failedSource", { source: sourceLabel(source.source), error: source.error || t("common.unknownError") });
}

function openSchedule(): void {
  if (!showSchedule.value) {
    initScheduleDraft();
    showSchedule.value = true;
  }
}

function closeSchedule(): void {
  scheduleError.value = "";
  showSchedule.value = false;
}

function toggleSchedule(): void {
  if (showSchedule.value) closeSchedule();
  else openSchedule();
}

function addScheduleTime(): void {
  const taken = new Set(scheduleDraft.value);
  const preferred = ["06:00", "12:00", "18:00", "21:00"];
  let next = preferred.find((item) => !taken.has(item));
  if (!next) {
    for (let hour = 0; hour < 24; hour += 1) {
      const candidate = `${String(hour).padStart(2, "0")}:00`;
      if (!taken.has(candidate)) {
        next = candidate;
        break;
      }
    }
  }
  scheduleDraft.value.push(next || "12:00");
  void saveSchedule(true);
}

function removeScheduleTime(index: number): void {
  if (scheduleDraft.value.length <= 1) {
    scheduleError.value = t("settingsPage.toasts.keepOneSchedule");
    return;
  }
  scheduleDraft.value.splice(index, 1);
  void saveSchedule(true);
}

function scheduleScheduleSave(): void {
  scheduleError.value = "";
  if (scheduleSaveTimer !== undefined) window.clearTimeout(scheduleSaveTimer);
  scheduleSaveTimer = window.setTimeout(() => {
    scheduleSaveTimer = undefined;
    void saveSchedule(true);
  }, 350);
}

function onScheduleCommit(): void {
  if (scheduleSaveTimer !== undefined) {
    window.clearTimeout(scheduleSaveTimer);
    scheduleSaveTimer = undefined;
  }
  void saveSchedule(true);
}

async function saveSchedule(silent = false): Promise<void> {
  if (scheduleSaveTimer !== undefined) {
    window.clearTimeout(scheduleSaveTimer);
    scheduleSaveTimer = undefined;
  }
  scheduleError.value = "";
  if (!scheduleDraft.value.length) {
    scheduleError.value = t("settingsPage.toasts.keepOneSchedule");
    return;
  }
  if (scheduleDraft.value.some((item) => !item)) {
    scheduleError.value = t("settingsPage.toasts.scheduleTimeIncomplete");
    return;
  }
  scheduleSaving.value = true;
  try {
    const ok = await collector.saveSchedule([...scheduleDraft.value], scheduleEnabled.value, true);
    if (!ok) scheduleError.value = t("settingsPage.toasts.saveScheduleFailed");
    else if (!silent) ui.showToast(t("settingsPage.toasts.scheduleSaved"));
  } finally {
    scheduleSaving.value = false;
  }
}

function scheduleJournalsSave(): void {
  if (journalsSaveTimer !== undefined) window.clearTimeout(journalsSaveTimer);
  journalsSaveTimer = window.setTimeout(() => {
    journalsSaveTimer = undefined;
    void saveJournalsAuto();
  }, 450);
}

async function saveJournalsAuto(): Promise<void> {
  if (journalsSaveTimer !== undefined) {
    window.clearTimeout(journalsSaveTimer);
    journalsSaveTimer = undefined;
  }
  if (!collector.selectedJournals.length) return;
  await collector.saveJournals(true);
}

async function selectAllJournals(): Promise<void> {
  collector.selectAll();
  await saveJournalsAuto();
}

async function selectCoreJournals(): Promise<void> {
  collector.selectCore();
  await saveJournalsAuto();
}

function clearJournalsAuto(): void {
  collector.clearJournals();
  ui.showToast(t("settingsPage.toasts.keepOneJournal"), true);
}

function closePathEditor(): void {
  pathError.value = "";
  showPathEditor.value = false;
}

function togglePathEditor(): void {
  pathError.value = "";
  if (!showPathEditor.value) newDataDir.value = "";
  showPathEditor.value = !showPathEditor.value;
}

async function pickNewDataDir(): Promise<void> {
  pathError.value = "";
  try {
    const picked = await pickDirectory(newDataDir.value || localPaths.value?.dataDir, t("settingsPage.toasts.pickNewDir"));
    if (picked) newDataDir.value = picked;
  } catch (error) {
    pathError.value = t("settingsPage.toasts.pickerFailed", { error: errorMessage(error) });
    ui.showToast(pathError.value, true);
  }
}

async function migrateDataDir(): Promise<void> {
  pathError.value = "";
  const value = newDataDir.value.trim();
  if (!value) {
    pathError.value = t("settingsPage.toasts.migrationNeedDir");
    return;
  }
  const confirmDialog = useConfirmStore();
  if (!(await confirmDialog.ask({
    message: t("settingsPage.toasts.migrationConfirm1", { path: value }),
    danger: true,
  }))) return;
  if (!(await confirmDialog.ask({
    message: t("settingsPage.toasts.migrationConfirm2"),
    danger: true,
  }))) return;
  migrating.value = true;
  migrationProgress.value = {
    active: true,
    stage: "prepare",
    percent: 2,
    message: t("settingsPage.toasts.migrationStart"),
    startedAt: null,
    updatedAt: null,
  };
  await nextTick();
  document.getElementById("migration-progress")?.scrollIntoView({ behavior: "smooth", block: "center" });
  try {
    await migrateDataDirApi(value);
    let result: DataMigrationResponse | null = null;
    const deadline = Date.now() + 10 * 60 * 1000;
    while (Date.now() < deadline) {
      await new Promise((resolve) => window.setTimeout(resolve, 300));
      const state = await getPathMigrationStatusApi();
      migrationProgress.value = state.progress;
      if (!state.running) {
        if (state.error) throw new Error(state.error);
        if (state.result) {
          result = state.result;
          break;
        }
        throw new Error(t("settingsPage.toasts.migrationNoResult"));
      }
    }
    if (!result) throw new Error(t("settingsPage.toasts.migrationTimeout"));
    localPaths.value = result;
    newDataDir.value = "";
    showPathEditor.value = false;
    await Promise.all([pdf.refresh(), collector.refresh(true)]);
    ui.showToast(t("settingsPage.toasts.migrationSuccess", { path: result.dataDir }));
  } catch (error) {
    pathError.value = errorMessage(error);
    ui.showToast(t("settingsPage.toasts.migrationFailed", { error: pathError.value }), true);
  } finally {
    migrating.value = false;
    migrationProgress.value = null;
  }
}
</script>

<template>
  <section class="tab-view settings-view" id="settings-view" :aria-label="t('settingsPage.aria')">
    <div class="settings-layout">
      <aside class="settings-nav" :aria-label="t('settingsPage.navAria')">
        <nav class="settings-nav-list">
          <button
            v-for="item in NAV_ITEMS"
            :key="item.id"
            type="button"
            class="settings-nav-item"
            :class="{ 'is-active': activeSection === item.id }"
            :data-settings-section="item.id"
            :aria-current="activeSection === item.id ? 'page' : undefined"
            @click="selectSection(item.id)"
          >
            <span class="icon-svg settings-nav-icon" aria-hidden="true" v-html="iconSvg(item.icon)"></span>
            <span class="settings-nav-label">{{ item.label }}</span>
          </button>
        </nav>
        <div class="settings-nav-foot">
          <button type="button" class="text-btn" id="onboarding-reopen-btn" @click="reopenOnboarding">{{ t("settingsPage.reopenOnboarding") }}</button>
        </div>
      </aside>

      <div class="settings-content">
        <header class="settings-content-head">
          <h2 class="section-title">{{ currentSection.label }}</h2>
        </header>

        <!-- 应用 -->
        <div v-if="activeSection === 'app'" class="settings-panel" id="app-settings">
          <div class="settings-card">
            <div class="settings-card-head">
              <h3 class="settings-card-title">{{ t("settingsPage.updates.cardTitle") }}</h3>
              <div class="settings-card-actions">
                <button
                  type="button"
                  :class="updateActionIsPrimary ? 'primary-btn' : 'text-btn'"
                  id="refresh-button"
                  :disabled="app.appUpdateBusy"
                  @click="onUpdateAction"
                >{{ app.appUpdateBusy ? t("settingsPage.updates.checking") : updateActionLabel }}</button>
              </div>
            </div>
            <p class="settings-status">{{ updateStatusText }}</p>
            <div v-if="app.appUpdateStatus === 'downloading' && app.appUpdateProgress !== null" class="settings-inline-progress" role="progressbar" :aria-valuenow="app.appUpdateProgress" aria-valuemin="0" aria-valuemax="100">
              <span :style="{ width: `${app.appUpdateProgress}%` }"></span>
            </div>
          </div>

          <div class="settings-card">
            <h3 class="settings-card-title">{{ t("settingsPage.startup.title") }}</h3>
            <label class="settings-row-toggle" for="settings-autostart">
              <strong>{{ t("settingsPage.startup.launchAtStartup") }}</strong>
              <span class="settings-switch">
                <input id="settings-autostart" type="checkbox" :checked="config.config.general.launchAtStartup" :disabled="autostartBusy" @change="onAutostartChange">
                <span class="settings-switch-track" aria-hidden="true"></span>
              </span>
            </label>
            <label class="settings-row-toggle" for="settings-minimize-to-tray">
              <strong>{{ t("settingsPage.startup.minimizeToTray") }}</strong>
              <span class="settings-switch">
                <input id="settings-minimize-to-tray" type="checkbox" :checked="config.config.general.minimizeToTray" :disabled="trayBusy" @change="onMinimizeToTrayChange">
                <span class="settings-switch-track" aria-hidden="true"></span>
              </span>
            </label>
          </div>

          <div class="settings-card">
            <div class="settings-card-head">
              <h3 class="settings-card-title">{{ t("settingsPage.project.title") }}</h3>
              <button type="button" class="settings-icon-action" id="settings-github-btn" aria-label="GitHub" data-tooltip="GitHub" @click="openGithub">
                <span class="icon-svg" aria-hidden="true" v-html="iconSvg('github')"></span>
                <span>GitHub</span>
              </button>
            </div>
            <details class="advanced-details settings-changelog" id="settings-changelog" :open="changelogOpen" @toggle="onChangelogToggle">
              <summary>{{ t("settingsPage.project.changelog") }}</summary>
              <div class="changelog-list">
                <article v-for="entry in APP_CHANGELOG" :key="entry.version" class="changelog-entry">
                  <header>
                    <strong>v{{ entry.version }} · {{ changelogText(entry.title) }}</strong>
                    <span class="changelog-version">{{ entry.date }}</span>
                  </header>
                  <ul>
                    <li v-for="(item, index) in entry.items" :key="index">{{ changelogText(item) }}</li>
                  </ul>
                </article>
              </div>
            </details>
          </div>
        </div>

        <!-- 外观 -->
        <div v-else-if="activeSection === 'appearance'" class="settings-panel" id="appearance-settings">
          <div class="settings-card">
            <h3 class="settings-card-title">{{ t("settingsPage.appearance.themeTitle") }}</h3>
            <div class="settings-segmented" role="group" :aria-label="t('settingsPage.appearance.themeAria')">
              <button
                v-for="option in THEME_OPTIONS"
                :key="option.value"
                type="button"
                class="settings-segment"
                :class="{ 'is-active': config.config.appearance.theme === option.value }"
                :aria-pressed="config.config.appearance.theme === option.value"
                @click="chooseTheme(option.value as AppearanceConfig['theme'])"
              >{{ option.label }}</button>
            </div>
          </div>

          <div class="settings-card">
            <h3 class="settings-card-title">{{ t("settingsPage.appearance.languageTitle") }}</h3>
            <div class="settings-segmented" role="group" :aria-label="t('settingsPage.appearance.languageAria')">
              <button type="button" class="settings-segment" :class="{ 'is-active': config.config.general.language === 'zh-CN' }" :aria-pressed="config.config.general.language === 'zh-CN'" @click="chooseLanguage('zh-CN')">{{ t("language.zh") }}</button>
              <button type="button" class="settings-segment" :class="{ 'is-active': config.config.general.language === 'en-US' }" :aria-pressed="config.config.general.language === 'en-US'" @click="chooseLanguage('en-US')">{{ t("language.en") }}</button>
            </div>
          </div>

          <div class="settings-card">
            <h3 class="settings-card-title">{{ t("settingsPage.appearance.sidebarTitle") }}</h3>
            <label class="settings-row-toggle" for="settings-sidebar-default">
              <strong>{{ t("settingsPage.appearance.sidebarDefault") }}</strong>
              <span class="settings-switch">
                <input id="settings-sidebar-default" type="checkbox" :checked="config.config.appearance.sidebarCollapsedByDefault" @change="onSidebarDefaultChange">
                <span class="settings-switch-track" aria-hidden="true"></span>
              </span>
            </label>
          </div>
        </div>

        <!-- 论文采集 -->
        <div v-else-if="activeSection === 'collector'" class="settings-panel" id="collector-settings">
          <div class="settings-card">
            <h3 class="settings-card-title">{{ t("settingsPage.collector.paramsTitle") }}</h3>
            <div class="settings-grid-2">
              <label class="settings-field" for="collector-concurrency">
                <span class="settings-field-label">{{ t("settingsPage.collector.concurrency") }}</span>
                <input id="collector-concurrency" v-model.number="collectorConcurrency" type="number" min="1" max="32" @input="scheduleCollectorPrefsSave" @change="saveCollectorPrefs()">
              </label>
              <label class="settings-field" for="collector-max-per-source">
                <span class="settings-field-label">{{ t("settingsPage.collector.maxPerSource") }}</span>
                <input id="collector-max-per-source" v-model.number="collectorMaxPerSource" type="number" min="1" max="200" @input="scheduleCollectorPrefsSave" @change="saveCollectorPrefs()">
              </label>
            </div>
            <div class="settings-source-list" role="group" :aria-label="t('settingsPage.collector.sourcesAria')">
              <label v-for="source in SOURCE_OPTIONS" :key="source.id" class="settings-row-toggle settings-source-row">
                <strong>{{ source.label }}</strong>
                <span class="settings-switch">
                  <input :checked="collectorSources[source.id]" type="checkbox" :aria-label="t('settingsPage.collector.sourceEnabledAria', { source: source.label })" @change="onCollectorSourceChange(source.id, $event)">
                  <span class="settings-switch-track" aria-hidden="true"></span>
                </span>
              </label>
            </div>
          </div>

          <div class="settings-card">
            <div class="settings-card-head">
              <h3 class="settings-card-title">{{ t("collectRange.title") }}</h3>
            </div>
            <CollectRangePicker v-model="collectRange" :disabled="collector.running || migrating" />
            <div class="settings-actions">
              <button type="button" class="primary-btn" id="collect-apply-btn" :disabled="collector.running || migrating" @click="collectNow">{{ collector.running ? t("settingsPage.collector.collecting") : t("settingsPage.collector.collectNow") }}</button>
            </div>
          </div>

          <div class="settings-card">
            <div class="settings-card-head">
              <div class="settings-card-heading">
                <h3 class="settings-card-title">{{ t("settingsPage.collector.scheduleTitle") }}</h3>
                <p v-if="!showSchedule" class="settings-status schedule-summary" id="schedule-summary">{{ collector.scheduleSummary }}</p>
              </div>
              <button type="button" class="text-btn" id="toggle-schedule-btn" @click="toggleSchedule">{{ showSchedule ? t("settingsPage.collector.scheduleCollapse") : t("settingsPage.collector.scheduleConfigure") }}</button>
            </div>
            <div v-if="showSchedule" id="schedule-editor" class="schedule-editor">
              <label class="provider-check">
                <input id="schedule-enabled" v-model="scheduleEnabled" type="checkbox" @change="onScheduleCommit">
                {{ t("settingsPage.collector.enableSchedule") }}
              </label>
              <div v-if="scheduleDraft.length" class="schedule-times">
                <div v-for="(_, index) in scheduleDraft" :key="index" class="schedule-row">
                  <input v-model="scheduleDraft[index]" type="time" :aria-label="t('settingsPage.collector.scheduleTimeAria', { index: index + 1 })" @input="scheduleScheduleSave" @change="onScheduleCommit">
                  <button type="button" class="text-btn" :disabled="scheduleDraft.length <= 1" @click="removeScheduleTime(index)">{{ t("settingsPage.collector.remove") }}</button>
                </div>
              </div>
              <p v-else class="settings-status">{{ t("settingsPage.collector.noSchedule") }}</p>
              <button v-if="scheduleDraft.length < 12" type="button" class="text-btn" id="add-schedule-time-btn" @click="addScheduleTime">{{ t("settingsPage.collector.addTime") }}</button>
              <p v-if="scheduleError" class="settings-status settings-error" role="alert">{{ scheduleError }}</p>
            </div>
          </div>

          <div class="settings-card">
            <div class="settings-card-head">
              <h3 class="settings-card-title">{{ t("settingsPage.collector.journalsTitle") }}</h3>
              <button type="button" class="text-btn" id="toggle-journals-btn" @click="showJournals = !showJournals">{{ showJournals ? t("settingsPage.collector.scheduleCollapse") : t("settingsPage.collector.journalsCount", { selected: selectedCount, total: collector.availableJournals.length }) }}</button>
            </div>
            <p v-for="source in collector.failedSources" :key="source.source" class="settings-status settings-error" role="status">{{ failText(source) }}</p>
            <div v-if="showJournals" class="collector-journals" :aria-label="t('settingsPage.collector.journalsAria')">
              <template v-if="coreJournals.length">
                <p class="journal-group-title">{{ t("settingsPage.collector.coreJournals") }}</p>
                <div class="collector-journal-list">
                  <label v-for="name in coreJournals" :key="name" class="collector-journal-item">
                    <input type="checkbox" :value="name" v-model="collector.selectedJournals" @change="scheduleJournalsSave">
                    <span>{{ name }}</span>
                  </label>
                </div>
              </template>
              <template v-if="extendedJournals.length">
                <p class="journal-group-title">{{ t("settingsPage.collector.extendedJournals") }}</p>
                <div class="collector-journal-list">
                  <label v-for="name in extendedJournals" :key="name" class="collector-journal-item">
                    <input type="checkbox" :value="name" v-model="collector.selectedJournals" @change="scheduleJournalsSave">
                    <span>{{ name }}</span>
                  </label>
                </div>
              </template>
              <div class="settings-actions">
                <button type="button" class="text-btn" @click="selectAllJournals">{{ t("settingsPage.collector.selectAll") }}</button>
                <button type="button" class="text-btn" @click="selectCoreJournals">{{ t("settingsPage.collector.selectCore") }}</button>
                <button type="button" class="text-btn" @click="clearJournalsAuto">{{ t("settingsPage.collector.clear") }}</button>
              </div>
            </div>
          </div>
        </div>

        <!-- AI -->
        <div v-else-if="activeSection === 'ai'" class="settings-panel" id="ai-settings-form">
          <div class="settings-card">
            <h3 class="settings-card-title">{{ t("settingsPage.ai.featuresTitle") }}</h3>
            <div class="ai-feature-toggles" id="ai-feature-toggles" role="group" :aria-label="t('settingsPage.ai.featuresAria')">
              <label class="provider-check ai-feature-toggle" for="ai-feature-translation">
                <input id="ai-feature-translation" type="checkbox" :checked="content.aiFeatures.translation" :disabled="settings.featureSaving" @change="onFeatureChange('translation', $event)">
                <span class="ai-feature-name">{{ t("settingsPage.ai.featureTranslation") }}</span>
              </label>
              <label class="provider-check ai-feature-toggle" for="ai-feature-insights">
                <input id="ai-feature-insights" type="checkbox" :checked="content.aiFeatures.insights" :disabled="settings.featureSaving" @change="onFeatureChange('insights', $event)">
                <span class="ai-feature-name">{{ t("settingsPage.ai.featureInsights") }}</span>
              </label>
              <label class="provider-check ai-feature-toggle" for="ai-feature-recommendation">
                <input id="ai-feature-recommendation" type="checkbox" :checked="content.aiFeatures.recommendation" :disabled="settings.featureSaving" @change="onFeatureChange('recommendation', $event)">
                <span class="ai-feature-name">{{ t("settingsPage.ai.featureRecommendation") }}</span>
              </label>
            </div>
          </div>

          <div class="settings-card">
            <div class="settings-card-head">
              <h3 class="settings-card-title">{{ t("settingsPage.ai.servicesTitle") }}</h3>
              <button v-if="!showProviderForm" type="button" class="text-btn" @click="startCreate">{{ t("settingsPage.ai.add") }}</button>
            </div>
            <div v-if="settings.providers.length && !showProviderForm" class="provider-list">
              <div v-for="provider in settings.providers" :key="provider.id" class="provider-row provider-row-compact">
                <div class="provider-main">
                  <span class="provider-name">
                    {{ provider.name }}
                    <span v-if="provider.isDefault" class="provider-badge">{{ t("settingsPage.ai.defaultBadge") }}</span>
                  </span>
                  <span class="provider-meta">{{ provider.configured ? t("settingsPage.ai.providerMetaConfigured", { model: provider.model, hint: provider.apiKeyHint }) : t("settingsPage.ai.providerMetaUnconfigured", { model: provider.model }) }}</span>
                </div>
                <div class="provider-actions">
                  <button v-if="!provider.isDefault" type="button" class="text-btn" @click="settings.setDefault(provider.id)">{{ t("settingsPage.ai.setDefault") }}</button>
                  <button type="button" class="text-btn" @click="settings.test(provider.id)">{{ t("settingsPage.ai.test") }}</button>
                  <button type="button" class="text-btn" @click="startEdit(provider)">{{ t("settingsPage.ai.edit") }}</button>
                  <button type="button" class="text-btn" @click="settings.remove(provider.id)">{{ t("settingsPage.ai.delete") }}</button>
                </div>
              </div>
            </div>
            <form v-if="showProviderForm" id="provider-form" class="provider-form" @submit.prevent>
              <div class="provider-grid">
                <label>
                  {{ t("settingsPage.ai.providerType") }}
                  <AppSelect
                    :model-value="form.providerType"
                    :options="providerSelectOptions"
                    @update:model-value="onProviderTypeChange"
                  />
                </label>
                <label>
                  {{ t("settingsPage.ai.model") }}
                  <input v-model="form.model" type="text" spellcheck="false" :placeholder="modelHint" @input="scheduleProviderSave">
                </label>
                <div class="provider-field">
                  <label for="ai-api-key-input">{{ t("settingsPage.ai.apiKey") }}</label>
                  <div class="provider-key-field">
                    <input id="ai-api-key-input" v-model="form.apiKey" type="password" autocomplete="off" spellcheck="false" :placeholder="editing?.configured ? t('settingsPage.ai.apiKeyConfiguredPlaceholder') : 'API Key'" @keydown.enter.prevent="saveProviderKey">
                    <button type="button" class="primary-btn" id="ai-save-key-btn" :disabled="!canSaveProviderKey" @click="saveProviderKey">{{ providerSaving ? t("settingsPage.ai.savingApiKey") : t("settingsPage.ai.saveApiKey") }}</button>
                  </div>
                </div>
                <label>
                  {{ t("settingsPage.ai.name") }}
                  <input v-model="form.name" type="text" :placeholder="t('settingsPage.ai.namePlaceholder')" @input="scheduleProviderSave">
                </label>
              </div>
              <details class="advanced-details" :open="providerAdvancedOpen" @toggle="onProviderDetailsToggle">
                <summary>{{ t("settingsPage.ai.advanced") }}</summary>
                <label>
                  {{ t("settingsPage.ai.baseUrl") }}
                  <input v-model="form.baseUrl" type="text" spellcheck="false" :placeholder="providerOption(form.providerType).baseUrl" @input="scheduleProviderSave">
                </label>
                <label class="provider-check">
                  <input v-model="form.isDefault" type="checkbox" @change="scheduleProviderSave">
                  {{ t("settingsPage.ai.setDefaultCheckbox") }}
                </label>
              </details>
              <div class="settings-actions">
                <button type="button" class="text-btn" @click="cancelForm">{{ t("settingsPage.ai.collapse") }}</button>
              </div>
            </form>
            <div class="settings-footer">
              <button type="button" class="text-btn" id="ai-clear-key" :hidden="!content.aiConfigured" @click="settings.clear">{{ t("settingsPage.ai.clearKey") }}</button>
            </div>
          </div>
        </div>

        <!-- 数据 -->
        <div v-else-if="activeSection === 'data'" class="settings-panel" id="pdf-settings">
          <div class="settings-card">
            <h3 class="settings-card-title">{{ t("settingsPage.data.pdfTitle") }}</h3>
            <label class="settings-row-toggle" for="pdf-auto-download">
              <strong>{{ t("settingsPage.data.autoDownload") }}</strong>
              <span class="settings-switch">
                <input id="pdf-auto-download" type="checkbox" :checked="pdf.autoDownload" @change="onAutoDownloadChange">
                <span class="settings-switch-track" aria-hidden="true"></span>
              </span>
            </label>
          </div>

          <div class="settings-card">
            <div class="settings-card-head">
              <h3 class="settings-card-title">{{ t("settingsPage.data.localDirTitle") }}</h3>
              <button type="button" class="text-btn" id="toggle-path-editor-btn" :disabled="migrating" @click="togglePathEditor">{{ showPathEditor ? t("settingsPage.data.collapse") : t("settingsPage.data.changePath") }}</button>
            </div>
            <div id="paths-settings" class="settings-path">
              <span class="settings-label">{{ t("settingsPage.data.currentDir") }}</span>
              <code id="paths-data">{{ localPaths?.dataDir || t("settingsPage.data.reading") }}</code>
            </div>
            <div v-if="showPathEditor" id="path-migration-editor" class="schedule-editor">
              <span class="settings-label">{{ t("settingsPage.data.newDir") }}</span>
              <div class="settings-path-picker">
                <button type="button" class="primary-btn" id="pick-new-data-dir-btn" :disabled="migrating" @click="pickNewDataDir">{{ t("settingsPage.data.selectFolder") }}</button>
                <p v-if="newDataDir" class="settings-status settings-picked-path">{{ t("settingsPage.data.pickedPath") }}<code>{{ newDataDir }}</code></p>
              </div>
              <p v-if="pathError" class="settings-status settings-error" role="alert">{{ pathError }}</p>
              <div v-if="migrating && migrationProgress" id="migration-progress" class="collection-progress migration-progress" role="status" aria-live="polite">
                <div class="progress-meta">
                  <span>{{ migrationProgress.message || t("settingsPage.data.migratingDefault") }}</span>
                  <strong>{{ migrationProgress.percent }}%</strong>
                </div>
                <div class="progress-track" role="progressbar" :aria-label="t('settingsPage.data.migrationAria')" aria-valuemin="0" aria-valuemax="100" :aria-valuenow="migrationProgress.percent">
                  <div class="progress-fill" :style="{ width: `${migrationProgress.percent}%` }"></div>
                </div>
              </div>
              <div class="settings-actions">
                <button type="button" class="primary-btn" id="migrate-data-dir-btn" :disabled="migrating || !newDataDir.trim()" @click="migrateDataDir">{{ migrating ? t("settingsPage.data.migrating") : t("settingsPage.data.migrateSwitch") }}</button>
                <button type="button" class="text-btn" :disabled="migrating" @click="closePathEditor">{{ t("settingsPage.data.cancel") }}</button>
              </div>
            </div>
          </div>
        </div>

        <!-- 推荐 -->
        <div v-else class="settings-panel settings-recommend-panel" id="recommend-settings">
          <RecommendationSettings embedded @configure-ai="selectSection('ai')" />
        </div>
      </div>
    </div>
  </section>
</template>