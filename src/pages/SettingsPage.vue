<script setup lang="ts">
import { getVersion } from "@tauri-apps/api/app";
import AppIcon from "../components/ui/AppIcon.vue";
import { computed, nextTick, onMounted, ref, watch, type Ref } from "vue";
import { useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import { copyTextToClipboard, errorMessage, formatDataDir, sourceLabel, type IconName } from "../domain";
import { APP_CHANGELOG, changelogText } from "../domain/changelog";
import {
  MAX_PROVIDER_MODELS,
  useProviderForm,
  validateProviderModels,
} from "../composables/useProviderForm";
import { applyQueryPatch, currentRouteTarget, useRouteWriter } from "../composables/useUrlQuery";
import { parseSettingsRouteState, type SettingsSection } from "../domain/urlState";
import { openDesktopExternalUrl, openDesktopOnboardingWindow } from "../services/desktop";
import { getLocalPathsApi, getPathMigrationStatusApi, migrateDataDirApi } from "../services/paths";
import { pickDirectory } from "../services/system";
import RecommendationSettings from "../components/preferences/RecommendationSettings.vue";
import CollectRangePicker from "../components/collector/CollectRangePicker.vue";
import AiProviderEditor from "../components/settings/AiProviderEditor.vue";
import AiProvidersSection from "../components/settings/AiProvidersSection.vue";
import CollectorCategoryPicker from "../components/settings/CollectorCategoryPicker.vue";
import JournalPicker from "../components/settings/JournalPicker.vue";
import IconButton from "../components/ui/IconButton.vue";
import ToggleRow from "../components/ui/ToggleRow.vue";
import CollectionProgress from "../components/ui/CollectionProgress.vue";
import { COLLECT_SOURCE_OPTIONS } from "../components/settings/sources";
import {
  collectRangeError,
  collectRangeRequest,
  defaultCollectRangeValue,
  type CollectRangeValue,
} from "../domain/collectRange";
import { useAppStore } from "../stores/app";
import { useConfirmStore } from "../stores/confirm";
import { useCollectorStore } from "../stores/collector";
import { useConfigStore } from "../stores/config";
import { useContentStore } from "../stores/content";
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

const { t } = useI18n();

const GITHUB_URL = "https://github.com/DailyPaperDev/DailyPaper";
const FEEDBACK_EMAIL = "suncoolhotice@gmail.com";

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
const LANGUAGE_OPTIONS = computed<Array<{ value: AppLanguage; label: string }>>(() => [
  { value: "zh-CN", label: t("language.zh") },
  { value: "en-US", label: t("language.en") },
]);
const AI_FEATURES: Array<{ key: AiFeatureKey; id: string; labelKey: string }> = [
  { key: "translation", id: "ai-feature-translation", labelKey: "settingsPage.ai.featureTranslation" },
  { key: "insights", id: "ai-feature-insights", labelKey: "settingsPage.ai.featureInsights" },
  { key: "recommendation", id: "ai-feature-recommendation", labelKey: "settingsPage.ai.featureRecommendation" },
];

const route = useRoute();
const writer = useRouteWriter();
const app = useAppStore();
const config = useConfigStore();
const content = useContentStore();
const settings = useSettingsStore();
const collector = useCollectorStore();
const pdf = usePdfStore();
const reading = useReadingStore();
const ui = useUiStore();

const activeSection = ref<SettingsSection>("app");
const currentSection = computed(() => NAV_ITEMS.value.find((item) => item.id === activeSection.value) || NAV_ITEMS.value[0]);
const showJournals = ref(true);
const showSchedule = ref(false);
const providerAdvancedOpen = ref(false);
const scheduleDraft = ref<string[]>([]);
const scheduleEnabled = ref(true);
const scheduleError = ref("");
const showProviderForm = ref(false);
const localPaths = ref<PathsResponse | null>(null);
const pathReadError = ref("");
const showPathEditor = ref(false);
const newDataDir = ref("");
const migrating = ref(false);
const migrationProgress = ref<MigrationProgress | null>(null);
const pathError = ref("");
const providerSaving = ref(false);

const appVersion = ref("");
const autostartBusy = ref(false);
const trayBusy = ref(false);
const collectorConcurrency = ref(config.config.collector.concurrency);
const collectorMaxPerSource = ref(config.config.collector.maxPerSource);
const collectorSources = ref<Record<string, boolean>>({ ...config.config.collector.sources });
const collectRange = ref<CollectRangeValue>(defaultCollectRangeValue());

const {
  form,
  editing,
  fieldsComplete,
  reset: resetProvider,
  changeType,
  syncEditing,
  clearApiKey,
  buildInput,
} = useProviderForm(() => t("settingsPage.ai.namePlaceholder"));

const isNew = computed(() => editing.value === null);
const editingProviderKey = computed(() => editing.value?.id ?? "new");
const providerDefaultLocked = computed(() => (
  editing.value ? editing.value.isDefault : settings.providers.length === 0
));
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
let arxivCategoriesSaveTimer: number | undefined;
let biorxivCategoriesSaveTimer: number | undefined;

watch(
  () => config.config.collector,
  (value) => {
    collectorConcurrency.value = value.concurrency;
    collectorMaxPerSource.value = value.maxPerSource;
    collectorSources.value = { ...value.sources };
  },
  { deep: true },
);

async function onUpdateAction(): Promise<void> {
  if (app.appUpdateStatus === "ready") {
    await app.installAppUpdate();
    return;
  }
  if (app.appUpdateStatus === "error") {
    await app.retryAppUpdate();
    return;
  }
  await app.checkForUpdates(false);
  await app.checkAppUpdate(true);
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
  if (activeSection.value === "collector" && state.journals) showJournals.value = true;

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
  await Promise.all([
    settings.refresh(),
    collector.refresh(true),
    collector.refreshJournals(),
    collector.refreshArxivCategories(),
    collector.refreshBiorxivCategories(),
    pdf.refresh(),
  ]);
  applyUrlState();
  if (activeSection.value === "ai" && !settings.activeProvider?.configured && !showProviderForm.value) {
    startCreate();
  }
  urlHydrated = true;
  writeUrlState();
  void getVersion().then((version) => { appVersion.value = version; }).catch(() => undefined);
  if (reading.pendingTranslationPaperId || reading.pendingTitleTranslationPaperId) {
    await nextTick();
    document.getElementById("ai-api-key-input")?.focus();
  }
});

async function applyToggle(
  wanted: boolean,
  busy: Ref<boolean>,
  setter: (wanted: boolean) => Promise<boolean>,
  keys: { on: string; off: string; fail: string },
): Promise<void> {
  busy.value = true;
  try {
    const ok = await setter(wanted);
    if (!ok) {
      ui.showToast(t(keys.fail, { error: config.lastError || t("common.unknownError") }), true);
    } else {
      ui.showToast(t(wanted ? keys.on : keys.off));
    }
  } finally {
    busy.value = false;
  }
}

function onAutostartChange(wanted: boolean): void {
  void applyToggle(wanted, autostartBusy, (value) => config.setLaunchAtStartup(value), {
    on: "settingsPage.toasts.autostartOn",
    off: "settingsPage.toasts.autostartOff",
    fail: "settingsPage.toasts.autostartFailed",
  });
}

function onMinimizeToTrayChange(wanted: boolean): void {
  void applyToggle(wanted, trayBusy, (value) => config.setMinimizeToTray(value), {
    on: "settingsPage.toasts.trayOn",
    off: "settingsPage.toasts.trayOff",
    fail: "settingsPage.toasts.trayFailed",
  });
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

async function copyFeedbackEmail(): Promise<void> {
  const copied = await copyTextToClipboard(FEEDBACK_EMAIL);
  ui.showToast(
    copied ? t("settingsPage.project.feedbackEmailCopied") : t("settingsPage.toasts.feedbackCopyFailed"),
    !copied,
  );
}

async function saveAppearance(patch: Partial<AppearanceConfig>): Promise<boolean> {
  const ok = await config.update({
    appearance: { ...config.config.appearance, ...patch },
  });
  if (!ok) {
    ui.showToast(t("settingsPage.toasts.appearanceFailed", { error: config.lastError || t("common.unknownError") }), true);
  }
  return ok;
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

async function onSidebarDefaultChange(wanted: boolean): Promise<void> {
  await saveAppearance({ sidebarCollapsedByDefault: wanted });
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
  const ok = await config.update({
    collector: {
      concurrency,
      maxPerSource,
      sources: { ...collectorSources.value },
    },
  });
  if (!ok) ui.showToast(t("settingsPage.toasts.saveCollectorFailed", { error: config.lastError || t("common.unknownError") }), true);
}

async function collectNow(): Promise<void> {
  if (collector.running || migrating.value) return;
  if (collectorSources.value.arxiv) {
    if (!collector.selectedArxivCategories.length) {
      ui.showToast(t("settingsPage.toasts.needArxivCategory"), true);
      return;
    }
    if (!(await saveArxivCategoriesAuto())) return;
  }
  if (collectorSources.value.biorxiv) {
    if (!collector.selectedBiorxivCategories.length) {
      ui.showToast(t("settingsPage.toasts.needBiorxivCategory"), true);
      return;
    }
    if (!(await saveBiorxivCategoriesAuto())) return;
  }
  const rangeError = collectRangeError(collectRange.value);
  if (rangeError) {
    ui.showToast(t(`collectRange.errors.${rangeError}`), true);
    return;
  }
  const range = collectRangeRequest(collectRange.value);
  if (!range) return;
  await collector.trigger(true, range);
}

function onCollectorSourceChange(sourceId: string, wanted: boolean): void {
  const next = { ...collectorSources.value, [sourceId]: wanted };
  if (!Object.values(next).some(Boolean)) {
    ui.showToast(t("settingsPage.toasts.atLeastOneSource"), true);
    return;
  }
  collectorSources.value = next;
  void saveCollectorPrefs();
}

async function onAutoDownloadChange(wanted: boolean): Promise<void> {
  void pdf.setAutoDownload(wanted);
}

async function onFeatureChange(key: AiFeatureKey, event: Event): Promise<void> {
  const target = event.target as HTMLInputElement;
  await settings.setFeature(key, target.checked);
}

function resetForm(provider: AiProvider | null): void {
  providerAdvancedOpen.value = false;
  showProviderForm.value = true;
  resetProvider(provider, provider ? null : settings.activeProvider);
}

function startCreate(): void {
  resetForm(null);
}

function startEdit(provider: AiProvider): void {
  resetForm(provider);
}

function cancelForm(): void {
  showProviderForm.value = false;
  syncEditing(null);
  clearApiKey();
  providerAdvancedOpen.value = false;
}

async function saveProvider(clearKey: boolean): Promise<void> {
  if (!showProviderForm.value || providerSaving.value) return;
  if (!fieldsComplete.value) {
    ui.showToast(t("settingsPage.ai.fieldsRequired"), true);
    return;
  }
  const modelError = validateProviderModels(form.value.model, form.value.models);
  if (modelError) {
    const message = modelError === "max"
      ? t("settingsPage.ai.modelLimitError", { count: MAX_PROVIDER_MODELS })
      : modelError === "duplicate"
        ? t("settingsPage.ai.modelDuplicateError", { model: form.value.model.trim() })
        : t("settingsPage.ai.modelEmptyError");
    ui.showToast(message, true);
    return;
  }
  if (isNew.value && !form.value.apiKey.trim()) {
    ui.showToast(t("settingsPage.ai.apiKeyRequired"), true);
    return;
  }
  providerSaving.value = true;
  try {
    let ok = false;
    if (isNew.value) {
      ok = await settings.create(buildInput());
    } else if (editing.value) {
      const input = clearKey
        ? buildInput({ includeApiKey: false, clearApiKey: true })
        : form.value.apiKey.trim()
          ? buildInput()
          : buildInput({ includeApiKey: false });
      ok = await settings.update(editing.value.id, input);
    }
    if (ok) cancelForm();
  } finally {
    providerSaving.value = false;
  }
}

function onProviderSave(payload: { clearApiKey: boolean }): void {
  void saveProvider(payload.clearApiKey);
}

function toggleSchedule(): void {
  if (showSchedule.value) {
    scheduleError.value = "";
    showSchedule.value = false;
    return;
  }
  initScheduleDraft();
  showSchedule.value = true;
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
  const ok = await collector.saveSchedule([...scheduleDraft.value], scheduleEnabled.value, true);
  if (!ok) scheduleError.value = t("settingsPage.toasts.saveScheduleFailed");
  else if (!silent) ui.showToast(t("settingsPage.toasts.scheduleSaved"));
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

function onJournalsChange(next: string[]): void {
  collector.selectedJournals = next;
  scheduleJournalsSave();
}

async function selectJournals(kind: "all" | "core"): Promise<void> {
  if (kind === "all") collector.selectAll();
  else collector.selectCore();
  await saveJournalsAuto();
}

function clearJournalsAuto(): void {
  collector.clearJournals();
  ui.showToast(t("settingsPage.toasts.keepOneJournal"), true);
}

function scheduleArxivCategoriesSave(): void {
  if (arxivCategoriesSaveTimer !== undefined) window.clearTimeout(arxivCategoriesSaveTimer);
  arxivCategoriesSaveTimer = window.setTimeout(() => {
    arxivCategoriesSaveTimer = undefined;
    void saveArxivCategoriesAuto();
  }, 450);
}

async function saveArxivCategoriesAuto(): Promise<boolean> {
  if (arxivCategoriesSaveTimer !== undefined) {
    window.clearTimeout(arxivCategoriesSaveTimer);
    arxivCategoriesSaveTimer = undefined;
  }
  if (!collector.selectedArxivCategories.length) return false;
  return collector.saveArxivCategories(true);
}

function onArxivCategoriesChange(next: string[]): void {
  collector.selectedArxivCategories = next;
  scheduleArxivCategoriesSave();
}

function scheduleBiorxivCategoriesSave(): void {
  if (biorxivCategoriesSaveTimer !== undefined) window.clearTimeout(biorxivCategoriesSaveTimer);
  biorxivCategoriesSaveTimer = window.setTimeout(() => {
    biorxivCategoriesSaveTimer = undefined;
    void saveBiorxivCategoriesAuto();
  }, 450);
}

async function saveBiorxivCategoriesAuto(): Promise<boolean> {
  if (biorxivCategoriesSaveTimer !== undefined) {
    window.clearTimeout(biorxivCategoriesSaveTimer);
    biorxivCategoriesSaveTimer = undefined;
  }
  if (!collector.selectedBiorxivCategories.length) return false;
  return collector.saveBiorxivCategories(true);
}

function onBiorxivCategoriesChange(next: string[]): void {
  collector.selectedBiorxivCategories = next;
  scheduleBiorxivCategoriesSave();
}

// The separate onboarding window can change the directory while settings is cached.
watch(
  () => route.name === "settings" && activeSection.value === "data",
  (visible, _, onCleanup) => {
    if (!visible) return;
    let stale = false;
    onCleanup(() => { stale = true; });
    localPaths.value = null;
    pathReadError.value = "";
    void getLocalPathsApi().then((info) => {
      if (!stale && !localPaths.value) localPaths.value = info;
    }).catch((error) => {
      if (!stale && !localPaths.value) pathReadError.value = errorMessage(error);
    });
  },
);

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
    message: t("settingsPage.toasts.migrationConfirm1", { path: formatDataDir(value) }),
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
    ui.showToast(t("settingsPage.toasts.migrationSuccess", { path: formatDataDir(result.dataDir) }));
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
            <AppIcon :name="item.icon" class="settings-nav-icon" />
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
            <ToggleRow
              id="settings-autostart"
              :label="t('settingsPage.startup.launchAtStartup')"
              :checked="config.config.general.launchAtStartup"
              :disabled="autostartBusy"
              @change="onAutostartChange"
            />
            <ToggleRow
              id="settings-minimize-to-tray"
              :label="t('settingsPage.startup.minimizeToTray')"
              :checked="config.config.general.minimizeToTray"
              :disabled="trayBusy"
              @change="onMinimizeToTrayChange"
            />
          </div>

          <div class="settings-card">
            <div class="settings-card-head">
              <h3 class="settings-card-title">{{ t("settingsPage.project.title") }}</h3>
              <button type="button" class="settings-icon-action" id="settings-github-btn" aria-label="GitHub" data-tooltip="GitHub" @click="openGithub">
                <AppIcon name="github" />
                <span>GitHub</span>
              </button>
            </div>
            <div class="settings-feedback-row">
              <span class="settings-feedback-label">{{ t("settingsPage.project.feedbackEmail") }}</span>
              <code class="settings-feedback-email" id="settings-feedback-email">{{ FEEDBACK_EMAIL }}</code>
              <IconButton
                id="settings-feedback-copy"
                icon="copy"
                :label="t('settingsPage.project.copyFeedbackEmailAria', { email: FEEDBACK_EMAIL })"
                :tooltip="t('settingsPage.project.copyFeedbackEmail')"
                @click="copyFeedbackEmail"
              />
            </div>
            <details class="advanced-details settings-changelog" id="settings-changelog">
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
              <button
                v-for="option in LANGUAGE_OPTIONS"
                :key="option.value"
                type="button"
                class="settings-segment"
                :class="{ 'is-active': config.config.general.language === option.value }"
                :aria-pressed="config.config.general.language === option.value"
                @click="chooseLanguage(option.value)"
              >{{ option.label }}</button>
            </div>
          </div>

          <div class="settings-card">
            <h3 class="settings-card-title">{{ t("settingsPage.appearance.sidebarTitle") }}</h3>
            <ToggleRow
              id="settings-sidebar-default"
              :label="t('settingsPage.appearance.sidebarDefault')"
              :checked="config.config.appearance.sidebarCollapsedByDefault"
              @change="onSidebarDefaultChange"
            />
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
              <ToggleRow
                v-for="source in COLLECT_SOURCE_OPTIONS"
                :key="source.id"
                class="settings-source-row"
                :label="source.label"
                :checked="collectorSources[source.id]"
                :aria-label="t('settingsPage.collector.sourceEnabledAria', { source: source.label })"
                @change="onCollectorSourceChange(source.id, $event)"
              />
            </div>
          </div>

          <div v-if="collectorSources.arxiv" class="settings-card" id="arxiv-category-settings">
            <div class="settings-card-head">
              <h3 class="settings-card-title">{{ t("settingsPage.collector.arxivCategoriesTitle") }}</h3>
            </div>
            <CollectorCategoryPicker
              source="arxiv"
              :groups="collector.arxivCategoryGroups"
              :selected="collector.selectedArxivCategories"
              :defaults="collector.arxivCategoryDefaults"
              :max-selected="collector.maxSelectedArxivCategories"
              @update:selected="onArxivCategoriesChange"
            />
          </div>

          <div v-if="collectorSources.biorxiv" class="settings-card" id="biorxiv-category-settings">
            <div class="settings-card-head">
              <h3 class="settings-card-title">{{ t("settingsPage.collector.biorxivCategoriesTitle") }}</h3>
            </div>
            <CollectorCategoryPicker
              source="biorxiv"
              :groups="collector.biorxivCategoryGroups"
              :selected="collector.selectedBiorxivCategories"
              :defaults="collector.biorxivCategoryDefaults"
              :max-selected="collector.maxSelectedBiorxivCategories"
              @update:selected="onBiorxivCategoriesChange"
            />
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
            <p v-for="source in collector.failedSources" :key="source.source" class="settings-status settings-error" role="status">{{ t("settingsPage.toasts.failedSource", { source: sourceLabel(source.source), error: source.error || t("common.unknownError") }) }}</p>
            <JournalPicker
              v-if="showJournals"
              :core="coreJournals"
              :extended="extendedJournals"
              :selected="collector.selectedJournals"
              @update:selected="onJournalsChange"
              @select-all="selectJournals('all')"
              @select-core="selectJournals('core')"
              @clear="clearJournalsAuto"
            />
          </div>
        </div>

        <!-- AI -->
        <div v-else-if="activeSection === 'ai'" class="settings-panel" id="ai-settings-form">
          <div class="settings-card">
            <h3 class="settings-card-title">{{ t("settingsPage.ai.featuresTitle") }}</h3>
            <div class="ai-feature-toggles" id="ai-feature-toggles" role="group" :aria-label="t('settingsPage.ai.featuresAria')">
              <label v-for="feature in AI_FEATURES" :key="feature.key" class="provider-check ai-feature-toggle" :for="feature.id">
                <input :id="feature.id" type="checkbox" :checked="content.aiFeatures[feature.key]" :disabled="settings.featureSaving" @change="onFeatureChange(feature.key, $event)">
                <span class="ai-feature-name">{{ t(feature.labelKey) }}</span>
              </label>
            </div>
          </div>

          <section class="ai-services" id="ai-services">
            <h2 class="ai-services__title">{{ t("settingsPage.ai.servicesTitle") }}</h2>
            <AiProvidersSection
              :providers="settings.providers"
              :editing-id="showProviderForm ? (editing?.id ?? 'new') : null"
              @add="startCreate"
              @edit="startEdit"
              @delete="settings.remove"
              @set-default="settings.setDefault"
              @test="settings.test"
            >
              <template #editor>
                <AiProviderEditor
                  :key="editingProviderKey"
                  :form="form"
                  :is-new="isNew"
                  :configured="Boolean(editing?.configured)"
                  :masked-key-hint="editing?.apiKeyHint ?? ''"
                  :advanced-open="providerAdvancedOpen"
                  :saving="providerSaving"
                  :default-locked="providerDefaultLocked"
                  @type-change="changeType"
                  @save="onProviderSave"
                  @cancel="cancelForm"
                  @update:advanced-open="providerAdvancedOpen = $event"
                />
              </template>
            </AiProvidersSection>
          </section>
        </div>

        <!-- 数据 -->
        <div v-else-if="activeSection === 'data'" class="settings-panel" id="pdf-settings">
          <div class="settings-card">
            <h3 class="settings-card-title">{{ t("settingsPage.data.pdfTitle") }}</h3>
            <ToggleRow
              id="pdf-auto-download"
              :label="t('settingsPage.data.autoDownload')"
              :checked="pdf.autoDownload"
              @change="onAutoDownloadChange"
            />
          </div>

          <div class="settings-card">
            <div class="settings-card-head">
              <h3 class="settings-card-title">{{ t("settingsPage.data.localDirTitle") }}</h3>
              <button type="button" class="text-btn" id="toggle-path-editor-btn" :disabled="migrating" @click="togglePathEditor">{{ showPathEditor ? t("settingsPage.data.collapse") : t("settingsPage.data.changePath") }}</button>
            </div>
            <div id="paths-settings" class="settings-path">
              <span class="settings-label">{{ t("settingsPage.data.currentDir") }}</span>
              <p v-if="!localPaths && pathReadError" class="settings-status settings-error" role="alert">{{ pathReadError }}</p>
              <code v-else id="paths-data">{{ localPaths?.dataDir ? formatDataDir(localPaths.dataDir) : t("settingsPage.data.reading") }}</code>
            </div>
            <div v-if="showPathEditor" id="path-migration-editor" class="schedule-editor">
              <span class="settings-label">{{ t("settingsPage.data.newDir") }}</span>
              <div class="settings-path-picker">
                <button type="button" class="primary-btn" id="pick-new-data-dir-btn" :disabled="migrating" @click="pickNewDataDir">{{ t("settingsPage.data.selectFolder") }}</button>
                <p v-if="newDataDir" class="settings-status settings-picked-path">{{ t("settingsPage.data.pickedPath") }}<code>{{ formatDataDir(newDataDir) }}</code></p>
              </div>
              <p v-if="pathError" class="settings-status settings-error" role="alert">{{ pathError }}</p>
              <CollectionProgress
                v-if="migrating && migrationProgress"
                id="migration-progress"
                class="migration-progress"
                :percent="migrationProgress.percent"
                :message="migrationProgress.message || t('settingsPage.data.migratingDefault')"
                :aria-label="t('settingsPage.data.migrationAria')"
              />
              <div class="settings-actions">
                <button type="button" class="primary-btn" id="migrate-data-dir-btn" :disabled="migrating || !newDataDir.trim()" @click="migrateDataDir">{{ migrating ? t("settingsPage.data.migrating") : t("settingsPage.data.migrateSwitch") }}</button>
                <button type="button" class="text-btn" :disabled="migrating" @click="pathError = ''; showPathEditor = false">{{ t("settingsPage.data.cancel") }}</button>
              </div>
            </div>
          </div>
        </div>

        <!-- 推荐 -->
        <div v-else class="settings-panel settings-recommend-panel" id="recommend-settings">
          <RecommendationSettings @configure-ai="selectSection('ai')" />
        </div>
      </div>
    </div>
  </section>
</template>
