<script setup lang="ts">
import { getVersion } from "@tauri-apps/api/app";
import { computed, nextTick, onMounted, ref, watch } from "vue";
import { useRoute } from "vue-router";
import { errorMessage, iconSvg, sourceLabel, type IconName } from "../domain";
import { APP_CHANGELOG, UNRELEASED_CHANGELOG } from "../domain/changelog";
import { applyQueryPatch, currentRouteTarget, useRouteWriter } from "../composables/useUrlQuery";
import { parseSettingsRouteState, type SettingsSection } from "../domain/urlState";
import {
  PROVIDER_OPTIONS,
  providerOption,
  switchProviderDefaults,
  type ProviderType,
} from "../domain/providers";
import { openDesktopExternalUrl } from "../services/desktop";
import { getLocalPathsApi, getPathMigrationStatusApi, migrateDataDirApi } from "../services/paths";
import { pickDirectory } from "../services/system";
import RecommendationSettings from "../components/preferences/RecommendationSettings.vue";
import { useAppStore } from "../stores/app";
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

const NAV_ITEMS: SettingsNavItem[] = [
  { id: "app", label: "应用", icon: "settings" },
  { id: "appearance", label: "外观", icon: "sun" },
  { id: "collector", label: "论文采集", icon: "library" },
  { id: "ai", label: "AI", icon: "sparkles" },
  { id: "data", label: "数据", icon: "database" },
  { id: "recommend", label: "推荐", icon: "sliders-horizontal" },
];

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
const currentSection = computed(() => NAV_ITEMS.find((item) => item.id === activeSection.value) || NAV_ITEMS[0]);
const showJournals = ref(false);
const showSchedule = ref(false);
const providerAdvancedOpen = ref(false);
const techOpen = ref(false);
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

const isNew = computed(() => editing.value === null);
const modelHint = computed(() => providerOption(form.value.providerType).modelHint);
const coreJournals = computed(() => collector.journalGroups.core);
const extendedJournals = computed(() => collector.journalGroups.extended);
const selectedCount = computed(() => collector.selectedJournals.length);
const updateStatusText = computed(() => {
  switch (app.appUpdateStatus) {
    case "checking":
      return "正在检查更新…";
    case "downloading":
      return app.appUpdateProgress === null
        ? "正在后台下载新版本…"
        : `正在后台下载新版本 ${app.appUpdateProgress}%`;
    case "ready":
      return `新版本 v${app.appUpdateVersion} 已下载，重启应用即可安装`;
    case "installing":
      return "正在重启并应用更新…";
    case "error":
      return app.appUpdateError || "更新下载失败";
    default:
      return appVersion.value ? `当前版本 v${appVersion.value}` : "检查是否有新版本";
  }
});
let urlHydrated = false;
let collectorPrefsTimer: number | undefined;
let scheduleSaveTimer: number | undefined;
let journalsSaveTimer: number | undefined;
let providerSaveTimer: number | undefined;
const providerSaving = ref(false);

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

function writeUrlState(): void {
  void writer.write((current) => {
    if (current.name !== "settings") return null;
    const query = applyQueryPatch(current.query, {
      section: activeSection.value !== "app" ? activeSection.value : null,
      journals: showJournals.value ? "1" : null,
      schedule: showSchedule.value ? "1" : null,
      paths: showPathEditor.value ? "1" : null,
      provider: showProviderForm.value ? (editing.value?.id ?? "new") : null,
      advanced: showProviderForm.value && providerAdvancedOpen.value ? "1" : null,
      tech: techOpen.value ? "1" : null,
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
  if (showJournals.value !== state.journals) showJournals.value = state.journals;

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

  if (techOpen.value !== state.tech) techOpen.value = state.tech;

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
    techOpen.value,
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
      ui.showToast(`设置开机自启失败：${config.lastError || "未知错误"}`, true);
    } else {
      ui.showToast(wanted ? "已开启开机自启" : "已关闭开机自启");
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
      ui.showToast(`设置最小化到托盘失败：${config.lastError || "未知错误"}`, true);
    } else {
      ui.showToast(wanted ? "最小化时将隐藏到系统托盘" : "已关闭最小化到托盘");
    }
  } finally {
    trayBusy.value = false;
  }
}

async function openGithub(): Promise<void> {
  try {
    await openDesktopExternalUrl(GITHUB_URL);
  } catch (error) {
    ui.showToast(`无法打开 GitHub：${errorMessage(error)}`, true);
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
      ui.showToast(`保存外观设置失败：${config.lastError || "未知错误"}`, true);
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
    ui.showToast(`切换主题失败：${config.lastError || "未知错误"}`, true);
  }
}

async function chooseLanguage(value: AppLanguage): Promise<void> {
  if (config.config.general.language === value) return;
  const ok = await config.update({
    general: { ...config.config.general, language: value },
  });
  if (!ok) ui.showToast(`保存语言设置失败：${config.lastError || "未知错误"}`, true);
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
    if (!silent) ui.showToast("并发数需在 1–32 之间", true);
    return;
  }
  if (!Number.isFinite(maxPerSource) || maxPerSource < 1 || maxPerSource > 200) {
    if (!silent) ui.showToast("单来源篇数需在 1–200 之间", true);
    return;
  }
  if (!Object.values(collectorSources.value).some(Boolean)) {
    if (!silent) ui.showToast("至少启用一个采集来源", true);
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
    if (!ok) ui.showToast(`保存采集设置失败：${config.lastError || "未知错误"}`, true);
  } finally {
    collectorPrefsSaving.value = false;
  }
}

function onCollectorSourceChange(sourceId: string, event: Event): void {
  const target = event.target as HTMLInputElement;
  const next = { ...collectorSources.value, [sourceId]: target.checked };
  if (!Object.values(next).some(Boolean)) {
    target.checked = true;
    ui.showToast("至少启用一个采集来源", true);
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
      name: active?.name || "AI 服务",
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

function onTechDetailsToggle(event: Event): void {
  const target = event.target;
  if (target instanceof HTMLDetailsElement && target.open !== techOpen.value) {
    techOpen.value = target.open;
  }
}

function onProviderTypeChange(): void {
  const next = form.value.providerType;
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
  if (!showProviderForm.value) return;
  if (providerSaving.value) {
    scheduleProviderSave();
    return;
  }
  const name = form.value.name.trim();
  const model = form.value.model.trim();
  const baseUrl = form.value.baseUrl.trim();
  const apiKey = form.value.apiKey.trim();
  if (!name || !model || !baseUrl) return;
  const providerType = form.value.providerType;
  providerSaving.value = true;
  try {
    if (isNew.value) {
      if (!apiKey) return;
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
      if (ok) {
        form.value.apiKey = "";
        const updated = settings.providers.find((item) => item.id === editing.value?.id);
        if (updated) editing.value = updated;
      }
    }
  } finally {
    providerSaving.value = false;
  }
}

function commitProviderKey(): void {
  if (providerSaveTimer !== undefined) window.clearTimeout(providerSaveTimer);
  providerSaveTimer = undefined;
  void autoSaveProvider();
}

function failText(source: { source: string; error: string | null }): string {
  return `${sourceLabel(source.source)} 采集失败：${source.error || "未知错误"}`;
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
    scheduleError.value = "至少保留一个采集时间";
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
    scheduleError.value = "至少保留一个采集时间";
    return;
  }
  if (scheduleDraft.value.some((item) => !item)) {
    scheduleError.value = "请填写完整时间";
    return;
  }
  scheduleSaving.value = true;
  try {
    const ok = await collector.saveSchedule([...scheduleDraft.value], scheduleEnabled.value, true);
    if (!ok) scheduleError.value = "保存失败，请检查时间格式";
    else if (!silent) ui.showToast("采集时间已保存");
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
  ui.showToast("至少保留一个期刊，空选择不会保存", true);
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
    const picked = await pickDirectory(newDataDir.value || localPaths.value?.dataDir, "选择新的数据目录");
    if (picked) newDataDir.value = picked;
  } catch (error) {
    pathError.value = `无法打开文件夹选择器：${errorMessage(error)}`;
    ui.showToast(pathError.value, true);
  }
}

async function migrateDataDir(): Promise<void> {
  pathError.value = "";
  const value = newDataDir.value.trim();
  if (!value) {
    pathError.value = "请选择新的数据目录";
    return;
  }
  if (!window.confirm(`将把数据库、PDF 与本地配置从当前目录复制到：\n${value}\n并校验后切换，旧目录会保留作为备份。是否继续？`)) return;
  if (!window.confirm("二次确认：即将执行数据目录迁移并切换。迁移期间请勿关闭应用，确认继续吗？")) return;
  migrating.value = true;
  migrationProgress.value = {
    active: true,
    stage: "prepare",
    percent: 2,
    message: "正在开始迁移…",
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
        throw new Error("迁移未完成，请检查数据目录状态");
      }
    }
    if (!result) throw new Error("迁移超时，请检查数据目录状态");
    localPaths.value = result;
    newDataDir.value = "";
    showPathEditor.value = false;
    await Promise.all([pdf.refresh(), collector.refresh(true)]);
    ui.showToast(`数据已迁移到 ${result.dataDir}`);
  } catch (error) {
    pathError.value = errorMessage(error);
    ui.showToast(`迁移失败：${pathError.value}`, true);
  } finally {
    migrating.value = false;
    migrationProgress.value = null;
  }
}
</script>

<template>
  <section class="tab-view settings-view" id="settings-view" aria-label="设置">
    <div class="settings-layout">
      <aside class="settings-nav" aria-label="设置目录">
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
          <button type="button" class="text-btn" id="onboarding-reopen-btn" @click="onboarding.open()">重新运行首次引导</button>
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
              <h3 class="settings-card-title">应用更新</h3>
              <div class="settings-card-actions">
                <button
                  v-if="app.appUpdateStatus === 'ready'"
                  type="button"
                  class="primary-btn"
                  id="settings-install-update-btn"
                  @click="app.installAppUpdate()"
                >重启更新</button>
                <button
                  v-else-if="app.appUpdateStatus === 'error'"
                  type="button"
                  class="primary-btn"
                  @click="app.retryAppUpdate()"
                >重试</button>
                <button
                  type="button"
                  class="text-btn"
                  id="refresh-button"
                  :disabled="app.appUpdateBusy"
                  @click="checkUpdates"
                >{{ app.appUpdateBusy ? "检查中…" : "检查更新" }}</button>
              </div>
            </div>
            <p class="settings-status">{{ updateStatusText }}</p>
            <div v-if="app.appUpdateStatus === 'downloading' && app.appUpdateProgress !== null" class="settings-inline-progress" role="progressbar" :aria-valuenow="app.appUpdateProgress" aria-valuemin="0" aria-valuemax="100">
              <span :style="{ width: `${app.appUpdateProgress}%` }"></span>
            </div>
          </div>

          <div class="settings-card">
            <h3 class="settings-card-title">启动</h3>
            <label class="settings-row-toggle" for="settings-autostart">
              <strong>开机自启</strong>
              <span class="settings-switch">
                <input id="settings-autostart" type="checkbox" :checked="config.config.general.launchAtStartup" :disabled="autostartBusy" @change="onAutostartChange">
                <span class="settings-switch-track" aria-hidden="true"></span>
              </span>
            </label>
            <label class="settings-row-toggle" for="settings-minimize-to-tray">
              <strong>最小化到托盘</strong>
              <span class="settings-switch">
                <input id="settings-minimize-to-tray" type="checkbox" :checked="config.config.general.minimizeToTray" :disabled="trayBusy" @change="onMinimizeToTrayChange">
                <span class="settings-switch-track" aria-hidden="true"></span>
              </span>
            </label>
          </div>

          <div class="settings-card">
            <div class="settings-card-head">
              <h3 class="settings-card-title">项目</h3>
              <button type="button" class="settings-icon-action" id="settings-github-btn" aria-label="GitHub" data-tooltip="GitHub" @click="openGithub">
                <span class="icon-svg" aria-hidden="true" v-html="iconSvg('github')"></span>
                <span>GitHub</span>
              </button>
            </div>
            <details class="advanced-details settings-changelog" id="settings-changelog" :open="changelogOpen" @toggle="onChangelogToggle">
              <summary>更新日志</summary>
              <div class="changelog-list">
                <article class="changelog-entry">
                  <header>
                    <strong>{{ UNRELEASED_CHANGELOG.title }}</strong>
                    <span class="changelog-version">{{ UNRELEASED_CHANGELOG.version }}</span>
                  </header>
                  <ul>
                    <li v-for="item in UNRELEASED_CHANGELOG.items" :key="item">{{ item }}</li>
                  </ul>
                </article>
                <article v-for="entry in APP_CHANGELOG" :key="entry.version" class="changelog-entry">
                  <header>
                    <strong>v{{ entry.version }} · {{ entry.title }}</strong>
                    <span class="changelog-version">{{ entry.date }}</span>
                  </header>
                  <ul>
                    <li v-for="item in entry.items" :key="item">{{ item }}</li>
                  </ul>
                </article>
              </div>
            </details>
          </div>
        </div>

        <!-- 外观 -->
        <div v-else-if="activeSection === 'appearance'" class="settings-panel" id="appearance-settings">
          <div class="settings-card">
            <h3 class="settings-card-title">主题</h3>
            <div class="settings-segmented" role="group" aria-label="主题">
              <button
                v-for="option in [
                  { value: 'system', label: '跟随系统' },
                  { value: 'light', label: '浅色' },
                  { value: 'dark', label: '深色' },
                ]"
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
            <h3 class="settings-card-title">语言</h3>
            <div class="settings-segmented" role="group" aria-label="语言">
              <button type="button" class="settings-segment" :class="{ 'is-active': config.config.general.language === 'zh-CN' }" :aria-pressed="config.config.general.language === 'zh-CN'" @click="chooseLanguage('zh-CN')">中文</button>
              <button type="button" class="settings-segment" :class="{ 'is-active': config.config.general.language === 'en-US' }" :aria-pressed="config.config.general.language === 'en-US'" @click="chooseLanguage('en-US')">English</button>
            </div>
          </div>

          <div class="settings-card">
            <h3 class="settings-card-title">侧栏</h3>
            <label class="settings-row-toggle" for="settings-sidebar-default">
              <strong>默认折叠侧栏</strong>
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
            <h3 class="settings-card-title">采集参数</h3>
            <p class="settings-status" id="collector-status">{{ collector.statusText }}</p>
            <div class="settings-grid-2">
              <label class="settings-field" for="collector-concurrency">
                <span class="settings-field-label">并发数</span>
                <input id="collector-concurrency" v-model.number="collectorConcurrency" type="number" min="1" max="32" @input="scheduleCollectorPrefsSave" @change="saveCollectorPrefs()">
              </label>
              <label class="settings-field" for="collector-max-per-source">
                <span class="settings-field-label">单来源篇数</span>
                <input id="collector-max-per-source" v-model.number="collectorMaxPerSource" type="number" min="1" max="200" @input="scheduleCollectorPrefsSave" @change="saveCollectorPrefs()">
              </label>
            </div>
            <div class="settings-source-list" role="group" aria-label="采集来源">
              <label v-for="source in SOURCE_OPTIONS" :key="source.id" class="settings-row-toggle settings-source-row">
                <strong>{{ source.label }}</strong>
                <span class="settings-switch">
                  <input :checked="collectorSources[source.id]" type="checkbox" :aria-label="`启用 ${source.label}`" @change="onCollectorSourceChange(source.id, $event)">
                  <span class="settings-switch-track" aria-hidden="true"></span>
                </span>
              </label>
            </div>
          </div>

          <div class="settings-card">
            <div class="settings-card-head">
              <h3 class="settings-card-title">采集时间</h3>
              <button type="button" class="text-btn" id="toggle-schedule-btn" @click="toggleSchedule">{{ showSchedule ? "收起" : "设置" }}</button>
            </div>
            <p class="settings-status">自动采集：{{ collector.scheduleSummary }} · 北京时间</p>
            <div v-if="showSchedule" id="schedule-editor" class="schedule-editor">
              <label class="provider-check">
                <input id="schedule-enabled" v-model="scheduleEnabled" type="checkbox" @change="onScheduleCommit">
                启用自动采集
              </label>
              <div v-if="scheduleDraft.length" class="schedule-times">
                <div v-for="(_, index) in scheduleDraft" :key="index" class="schedule-row">
                  <input v-model="scheduleDraft[index]" type="time" :aria-label="`采集时间 ${index + 1}`" @input="scheduleScheduleSave" @change="onScheduleCommit">
                  <button type="button" class="text-btn" :disabled="scheduleDraft.length <= 1" @click="removeScheduleTime(index)">移除</button>
                </div>
              </div>
              <p v-else class="settings-status">尚未设置采集时间</p>
              <button v-if="scheduleDraft.length < 12" type="button" class="text-btn" id="add-schedule-time-btn" @click="addScheduleTime">+ 添加时间</button>
              <p v-if="scheduleError" class="settings-status settings-error" role="alert">{{ scheduleError }}</p>
            </div>
          </div>

          <div class="settings-card">
            <div class="settings-card-head">
              <h3 class="settings-card-title">期刊</h3>
              <button type="button" class="text-btn" id="toggle-journals-btn" @click="showJournals = !showJournals">{{ showJournals ? "收起" : `${selectedCount} / ${collector.availableJournals.length}` }}</button>
            </div>
            <p v-for="source in collector.failedSources" :key="source.source" class="settings-status settings-error" role="status">{{ failText(source) }}</p>
            <div v-if="showJournals" class="collector-journals">
              <template v-if="coreJournals.length">
                <p class="journal-group-title">核心期刊</p>
                <div class="collector-journal-list">
                  <label v-for="name in coreJournals" :key="name" class="collector-journal-item">
                    <input type="checkbox" :value="name" v-model="collector.selectedJournals" @change="scheduleJournalsSave">
                    <span>{{ name }}</span>
                  </label>
                </div>
              </template>
              <template v-if="extendedJournals.length">
                <p class="journal-group-title">扩展期刊</p>
                <div class="collector-journal-list">
                  <label v-for="name in extendedJournals" :key="name" class="collector-journal-item">
                    <input type="checkbox" :value="name" v-model="collector.selectedJournals" @change="scheduleJournalsSave">
                    <span>{{ name }}</span>
                  </label>
                </div>
              </template>
              <div class="settings-actions">
                <button type="button" class="text-btn" @click="selectAllJournals">全选</button>
                <button type="button" class="text-btn" @click="selectCoreJournals">仅核心</button>
                <button type="button" class="text-btn" @click="clearJournalsAuto">清空</button>
              </div>
            </div>
            <div class="settings-actions">
              <button type="button" class="primary-btn" id="collect-apply-btn" :disabled="collector.running || migrating" @click="collector.trigger(true)">{{ collector.running ? "采集中…" : "立即采集" }}</button>
            </div>
          </div>
        </div>

        <!-- AI -->
        <div v-else-if="activeSection === 'ai'" class="settings-panel" id="ai-settings-form">
          <div class="settings-card">
            <h3 class="settings-card-title">AI 功能</h3>
            <p class="settings-status" id="ai-settings-status">{{ settings.statusText }}</p>
            <div class="ai-feature-toggles" id="ai-feature-toggles" role="group" aria-label="AI 功能开关">
              <label class="provider-check ai-feature-toggle" for="ai-feature-translation">
                <input id="ai-feature-translation" type="checkbox" :checked="content.aiFeatures.translation" :disabled="settings.featureSaving" @change="onFeatureChange('translation', $event)">
                <span class="ai-feature-name">摘要翻译</span>
              </label>
              <label class="provider-check ai-feature-toggle" for="ai-feature-insights">
                <input id="ai-feature-insights" type="checkbox" :checked="content.aiFeatures.insights" :disabled="settings.featureSaving" @change="onFeatureChange('insights', $event)">
                <span class="ai-feature-name">AI 总结与解读</span>
              </label>
              <label class="provider-check ai-feature-toggle" for="ai-feature-recommendation">
                <input id="ai-feature-recommendation" type="checkbox" :checked="content.aiFeatures.recommendation" :disabled="settings.featureSaving" @change="onFeatureChange('recommendation', $event)">
                <span class="ai-feature-name">AI 推荐偏好辅助</span>
              </label>
            </div>
          </div>

          <div class="settings-card">
            <div class="settings-card-head">
              <h3 class="settings-card-title">AI 服务</h3>
              <button v-if="!showProviderForm" type="button" class="text-btn" @click="startCreate">添加</button>
            </div>
            <div v-if="settings.providers.length && !showProviderForm" class="provider-list">
              <div v-for="provider in settings.providers" :key="provider.id" class="provider-row provider-row-compact">
                <div class="provider-main">
                  <span class="provider-name">
                    {{ provider.name }}
                    <span v-if="provider.isDefault" class="provider-badge">默认</span>
                  </span>
                  <span class="provider-meta">{{ provider.model }} · {{ provider.configured ? `Key ${provider.apiKeyHint}` : "未配置 Key" }}</span>
                </div>
                <div class="provider-actions">
                  <button v-if="!provider.isDefault" type="button" class="text-btn" @click="settings.setDefault(provider.id)">设为默认</button>
                  <button type="button" class="text-btn" @click="settings.test(provider.id)">测试</button>
                  <button type="button" class="text-btn" @click="startEdit(provider)">编辑</button>
                  <button type="button" class="text-btn" @click="settings.remove(provider.id)">删除</button>
                </div>
              </div>
            </div>
            <form v-if="showProviderForm" id="provider-form" class="provider-form" @submit.prevent>
              <h3 class="provider-form-title">{{ isNew ? "AI 服务" : editing?.name }}</h3>
              <div class="provider-grid">
                <label>
                  服务类型
                  <select v-model="form.providerType" class="provider-select" @change="onProviderTypeChange">
                    <option v-for="option in PROVIDER_OPTIONS" :key="option.value" :value="option.value">{{ option.label }}</option>
                  </select>
                </label>
                <label>
                  模型
                  <input v-model="form.model" type="text" spellcheck="false" :placeholder="modelHint" @input="scheduleProviderSave">
                </label>
                <label>
                  API Key{{ editing?.configured ? "（留空保留）" : "" }}
                  <input id="ai-api-key-input" v-model="form.apiKey" type="password" autocomplete="off" spellcheck="false" placeholder="API Key" @change="commitProviderKey" @keydown.enter.prevent="commitProviderKey">
                </label>
                <label>
                  名称
                  <input v-model="form.name" type="text" placeholder="AI 服务" @input="scheduleProviderSave">
                </label>
              </div>
              <details class="advanced-details" :open="providerAdvancedOpen" @toggle="onProviderDetailsToggle">
                <summary>高级设置</summary>
                <label>
                  Base URL
                  <input v-model="form.baseUrl" type="text" spellcheck="false" :placeholder="providerOption(form.providerType).baseUrl" @input="scheduleProviderSave">
                </label>
                <label class="provider-check">
                  <input v-model="form.isDefault" type="checkbox" @change="scheduleProviderSave">
                  设为默认
                </label>
              </details>
              <div class="settings-actions">
                <button type="button" class="text-btn" @click="cancelForm">收起</button>
              </div>
            </form>
            <div class="settings-footer">
              <button type="button" class="text-btn" id="ai-clear-key" :hidden="!content.aiConfigured" @click="settings.clear">清除 Key</button>
            </div>
          </div>
        </div>

        <!-- 数据 -->
        <div v-else-if="activeSection === 'data'" class="settings-panel" id="pdf-settings">
          <div class="settings-card">
            <h3 class="settings-card-title">PDF 与阅读</h3>
            <label class="settings-row-toggle" for="pdf-auto-download">
              <strong>自动下载开放获取 PDF</strong>
              <span class="settings-switch">
                <input id="pdf-auto-download" type="checkbox" :checked="pdf.autoDownload" @change="onAutoDownloadChange">
                <span class="settings-switch-track" aria-hidden="true"></span>
              </span>
            </label>
          </div>

          <div class="settings-card">
            <div class="settings-card-head">
              <h3 class="settings-card-title">本地数据目录</h3>
              <button type="button" class="text-btn" id="toggle-path-editor-btn" :disabled="migrating" @click="togglePathEditor">{{ showPathEditor ? "收起" : "更改路径" }}</button>
            </div>
            <div id="paths-settings" class="settings-path">
              <span class="settings-label">当前数据目录</span>
              <code id="paths-data">{{ localPaths?.dataDir || "读取中…" }}</code>
            </div>
            <div v-if="showPathEditor" id="path-migration-editor" class="schedule-editor">
              <span class="settings-label">新数据目录</span>
              <div class="settings-path-picker">
                <button type="button" class="primary-btn" id="pick-new-data-dir-btn" :disabled="migrating" @click="pickNewDataDir">选择文件夹</button>
                <p v-if="newDataDir" class="settings-status settings-picked-path">已选择：<code>{{ newDataDir }}</code></p>
              </div>
              <p v-if="pathError" class="settings-status settings-error" role="alert">{{ pathError }}</p>
              <div v-if="migrating && migrationProgress" id="migration-progress" class="collection-progress migration-progress" role="status" aria-live="polite">
                <div class="progress-meta">
                  <span>{{ migrationProgress.message || "正在迁移…" }}</span>
                  <strong>{{ migrationProgress.percent }}%</strong>
                </div>
                <div class="progress-track" role="progressbar" aria-label="数据迁移进度" aria-valuemin="0" aria-valuemax="100" :aria-valuenow="migrationProgress.percent">
                  <div class="progress-fill" :style="{ width: `${migrationProgress.percent}%` }"></div>
                </div>
              </div>
              <div class="settings-actions">
                <button type="button" class="primary-btn" id="migrate-data-dir-btn" :disabled="migrating || !newDataDir.trim()" @click="migrateDataDir">{{ migrating ? "迁移中…" : "迁移并切换" }}</button>
                <button type="button" class="text-btn" :disabled="migrating" @click="closePathEditor">取消</button>
              </div>
            </div>
            <details class="advanced-details" :open="techOpen" @toggle="onTechDetailsToggle">
              <summary>技术信息</summary>
              <p class="settings-status" id="paths-db">数据库：{{ localPaths?.dbPath || "-" }}</p>
              <p class="settings-status" id="paths-pdf">PDF 目录：{{ localPaths?.pdfDir || "-" }}</p>
              <p class="settings-status">路径配置：{{ localPaths?.configPath || "-" }}</p>
            </details>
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
