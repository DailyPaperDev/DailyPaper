<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import AppIcon from "../components/ui/AppIcon.vue";
import { errorMessage, formatDataDir, sourceLabel } from "../domain";
import { useRouter } from "vue-router";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  providerModelSpecsForModels,
  useProviderForm,
  validateProviderModelSpecs,
} from "../composables/useProviderForm";
import { pickDirectory } from "../services/system";
import { finishDesktopOnboardingWindow } from "../services/desktop";
import { useCollectorStore } from "../stores/collector";
import { useConfigStore } from "../stores/config";
import { useThemeStore } from "../stores/theme";
import { useOnboardingStore } from "../stores/onboarding";
import { useSettingsStore } from "../stores/settings";
import CollectRangePicker from "../components/collector/CollectRangePicker.vue";
import CollectorCategoryPicker from "../components/settings/CollectorCategoryPicker.vue";
import CollectorPresetPicker from "../components/settings/CollectorPresetPicker.vue";
import ProviderForm from "../components/settings/ProviderForm.vue";
import JournalPicker from "../components/settings/JournalPicker.vue";
import { COLLECT_SOURCE_OPTIONS } from "../components/settings/sources";
import {
  collectRangeError,
  collectRangeRequest,
  defaultCollectRangeValue,
  type CollectRangeValue,
} from "../domain/collectRange";
import { useI18n } from "vue-i18n";

const { t } = useI18n();

const router = useRouter();
const onboarding = useOnboardingStore();
const collector = useCollectorStore();
const settings = useSettingsStore();
const config = useConfigStore();
const theme = useThemeStore();

const dataDirInput = ref("");
const currentDataDir = computed(() => formatDataDir(onboarding.status?.dataDir ?? ""));
const selectedDataDir = computed(() => formatDataDir(dataDirInput.value));
const collectRange = ref<CollectRangeValue>(defaultCollectRangeValue());
const selectedPresetIds = ref<string[]>([]);

const {
  form: providerForm,
  editing: providerEditing,
  reset: resetProviderForm,
  changeType: changeProviderType,
  clearApiKey: clearProviderApiKey,
  validationError: providerValidationError,
  buildInput: buildProviderInput,
} = useProviderForm(() => t("onboarding.defaultProviderName"));

const steps = computed(() => [
  t("onboarding.steps.dataDir"),
  t("onboarding.steps.ai"),
  t("onboarding.steps.sources"),
  t("onboarding.steps.preset"),
  t("onboarding.steps.scope"),
]);
const currentWindow = getCurrentWindow();
const standaloneOnboardingWindow = currentWindow.label === "onboarding";
const step = computed(() => onboarding.step);
const coreJournals = computed(() => collector.journalGroups.core);
const extendedJournals = computed(() => collector.journalGroups.extended);
const selectedCount = computed(() => collector.selectedJournals.length);
const providerConfigured = computed(() => Boolean(settings.activeProvider?.configured));
const collectionStarted = computed(() => onboarding.collectionStarted);
const arxivEnabled = computed(() => Boolean(config.config.collector.sources.arxiv));
const hasArxivCategories = computed(() => collector.selectedArxivCategories.length > 0);
const biorxivEnabled = computed(() => Boolean(config.config.collector.sources.biorxiv));
const hasBiorxivCategories = computed(() => collector.selectedBiorxivCategories.length > 0);
const hasEnabledSource = computed(() => COLLECT_SOURCE_OPTIONS.some((source) => (
  Boolean(config.config.collector.sources[source.id])
)));
const sourceSelectionError = computed<"source" | "arxiv" | "biorxiv" | null>(() => {
  if (!hasEnabledSource.value) return "source";
  if (arxivEnabled.value && !hasArxivCategories.value) return "arxiv";
  if (biorxivEnabled.value && !hasBiorxivCategories.value) return "biorxiv";
  return null;
});
const hasSelectedSources = computed(() => sourceSelectionError.value === null);
const canStartCollection = computed(() => hasSelectedSources.value && selectedCount.value > 0);
const collectionFailed = computed(() => (
  collectionStarted.value && !collector.running
  && (Boolean(collector.status?.lastError) || collector.failedSources.length > 0)
));
const collectionDone = computed(() => (
  collectionStarted.value && !collector.running
  && !collector.status?.lastError
  && !collector.failedSources.length
  && Boolean(collector.status?.lastReport)
));

function closeOnboardingWindow(): void {
  void currentWindow.close().catch(() => undefined);
}

function toggleTheme(): void {
  theme.toggle();
  void config.syncThemeFromStore();
}

async function chooseLanguage(language: "zh-CN" | "en-US"): Promise<void> {
  if (config.config.general.language === language) return;
  await config.update({
    general: { ...config.config.general, language },
  });
}

watch(() => onboarding.step, (next) => {
  if (next === 5 && !collector.running) onboarding.setCollectionStarted(false);
});

onMounted(async () => {
  await Promise.all([
    collector.refresh(true),
    collector.refreshJournals(),
    collector.refreshArxivCategories(),
    collector.refreshBiorxivCategories(),
    settings.refresh(),
  ]);
  resetProviderForm(settings.activeProvider);
});

async function pickDataDir(): Promise<void> {
  onboarding.lastError = "";
  try {
    const picked = await pickDirectory(
      dataDirInput.value.trim() || onboarding.status?.dataDir,
      t("onboarding.pickerTitle"),
    );
    if (picked) dataDirInput.value = formatDataDir(picked) === currentDataDir.value ? "" : picked;
  } catch (error) {
    onboarding.lastError = t("onboarding.errors.pickerFailed", { error: errorMessage(error) });
  }
}

function resetDataDir(): void {
  dataDirInput.value = "";
  onboarding.lastError = "";
}

async function submitDataDir(skip: boolean): Promise<void> {
  if (onboarding.saving) return;
  onboarding.lastError = "";
  const value = dataDirInput.value.trim();
  if (value) {
    const ok = await onboarding.saveDataDir(value, true);
    if (!ok) return;
    dataDirInput.value = "";
  }
  if (skip) return completeFlow(true);
  if (value) {
    await Promise.all([collector.refreshJournals(), settings.refresh()]);
    resetProviderForm(settings.activeProvider);
  }
  onboarding.go(2);
}

function continueFromSources(): void {
  onboarding.lastError = "";
  if (!hasEnabledSource.value) {
    onboarding.lastError = t("onboarding.errors.needSource");
    return;
  }
  onboarding.go(4);
}

function continueFromPreset(): void {
  onboarding.lastError = "";
  onboarding.go(5);
}

function applyPreset(payload: {
  presetIds: string[];
  journals: string[];
  arxiv: string[];
  biorxiv: string[];
}): void {
  selectedPresetIds.value = [...payload.presetIds];
  collector.selectedJournals = [...payload.journals];
  collector.selectedArxivCategories = payload.arxiv.slice(0, collector.maxSelectedArxivCategories);
  collector.selectedBiorxivCategories = payload.biorxiv.slice(0, collector.maxSelectedBiorxivCategories);
}

function onJournalsSelected(next: string[]): void {
  selectedPresetIds.value = [];
  collector.selectedJournals = next;
}

function onArxivSelected(next: string[]): void {
  selectedPresetIds.value = [];
  collector.selectedArxivCategories = next;
}

function onBiorxivSelected(next: string[]): void {
  selectedPresetIds.value = [];
  collector.selectedBiorxivCategories = next;
}

async function submitProvider(): Promise<void> {
  onboarding.lastError = "";
  const error = providerValidationError(!providerConfigured.value);
  if (error === "apiKey") {
    onboarding.lastError = t("onboarding.errors.needApiKey");
    return;
  }
  if (error === "fields") {
    onboarding.lastError = t("onboarding.errors.needFields");
    return;
  }
  const modelSpecError = validateProviderModelSpecs(
    providerModelSpecsForModels(providerForm.value.modelSpecs, providerForm.value.model, providerForm.value.models),
  );
  if (modelSpecError) {
    if (modelSpecError.type === "invalidPositiveInteger") {
      const field = modelSpecError.field === "contextWindow"
        ? t("settingsPage.ai.contextWindow")
        : t("settingsPage.ai.maxOutputTokens");
      onboarding.lastError = t("settingsPage.ai.modelSpecPositiveIntegerError", { field });
    } else {
      onboarding.lastError = t("settingsPage.ai.modelSpecOutputLessThanContextError");
    }
    return;
  }
  const input = buildProviderInput({ isDefault: true });
  const ok = providerEditing.value
    ? await settings.update(providerEditing.value.id, input, true)
    : await settings.create(input, true);
  if (!ok) return;
  clearProviderApiKey();
  resetProviderForm(settings.activeProvider);
  onboarding.go(3);
}

async function toggleSource(id: string): Promise<void> {
  onboarding.lastError = "";
  const sources = config.config.collector.sources;
  const ok = await config.update({
    collector: {
      ...config.config.collector,
      sources: { ...sources, [id]: !sources[id] },
    },
  });
  if (!ok) onboarding.lastError = t("onboarding.errors.saveSourceFailed", { error: config.lastError || t("common.unknownError") });
}

async function finishOnboardingFlow(): Promise<void> {
  if (standaloneOnboardingWindow) {
    try {
      await finishDesktopOnboardingWindow();
    } catch (error) {
      onboarding.lastError = t("onboarding.errors.cannotEnter", { error: errorMessage(error) });
    }
    return;
  }
  await router.push({ name: "recommend" });
}

async function completeFlow(skipped: boolean): Promise<void> {
  await onboarding.complete(skipped);
  if (!onboarding.lastError) await finishOnboardingFlow();
}

async function persistScopeSelections(): Promise<void> {
  const saves: Promise<boolean>[] = [];
  if (selectedCount.value > 0) saves.push(collector.saveJournals(true));
  if (arxivEnabled.value && hasArxivCategories.value) saves.push(collector.saveArxivCategories(true));
  if (biorxivEnabled.value && hasBiorxivCategories.value) saves.push(collector.saveBiorxivCategories(true));
  await Promise.all(saves);
}

async function startCollection(): Promise<void> {
  if (collector.running) return;
  onboarding.lastError = "";
  if (selectedCount.value === 0) {
    onboarding.lastError = t("onboarding.errors.needJournal");
    return;
  }
  const selectionError = sourceSelectionError.value;
  if (selectionError) {
    onboarding.lastError = selectionError === "arxiv"
      ? t("onboarding.errors.needArxivCategory")
      : selectionError === "biorxiv"
        ? t("onboarding.errors.needBiorxivCategory")
        : t("onboarding.errors.needSource");
    return;
  }
  const saved = await config.update({
    collector: {
      ...config.config.collector,
      sources: { ...config.config.collector.sources },
    },
  });
  if (!saved) {
    onboarding.lastError = t("onboarding.errors.saveSourceFailed", { error: config.lastError || t("common.unknownError") });
    return;
  }
  if (!(await collector.saveJournals(true))) {
    onboarding.lastError = t("onboarding.errors.saveJournalsFailed");
    return;
  }
  if (arxivEnabled.value && !(await collector.saveArxivCategories(true))) {
    onboarding.lastError = t("onboarding.errors.saveArxivFailed");
    return;
  }
  if (biorxivEnabled.value && !(await collector.saveBiorxivCategories(true))) {
    onboarding.lastError = t("onboarding.errors.saveBiorxivFailed");
    return;
  }
  const rangeError = collectRangeError(collectRange.value);
  if (rangeError) {
    onboarding.lastError = t(`collectRange.errors.${rangeError}`);
    return;
  }
  const range = collectRangeRequest(collectRange.value);
  if (!range) return;
  onboarding.setCollectionStarted(true);
  const started = await collector.trigger(true, range);
  if (!started && !collector.running) onboarding.setCollectionStarted(false);
}

async function enterApp(): Promise<void> {
  await persistScopeSelections();
  await completeFlow(false);
}

function failureText(): string {
  if (collector.status?.lastError) return t("onboarding.errors.collectFailed", { error: collector.status.lastError });
  if (collector.failedSources.length) {
    return collector.failedSources
      .map((source) => t("onboarding.errors.sourceFailed", { source: source.source, error: source.error || t("common.unknownError") }))
      .join("；");
  }
  return "";
}

let dragState: { x: number; y: number; pointerId: number } | null = null;

function stopPageDrag(): void {
  dragState = null;
}

function onPagePointerMove(event: PointerEvent): void {
  if (!dragState || event.pointerId !== dragState.pointerId) return;
  if ((event.buttons & 1) === 0) {
    stopPageDrag();
    return;
  }
  if (Math.hypot(event.clientX - dragState.x, event.clientY - dragState.y) < 4) return;
  stopPageDrag();
  void currentWindow.startDragging().catch(() => undefined);
}

function onPagePointerDown(event: PointerEvent): void {
  if (event.button !== 0 || !event.isPrimary) return;
  stopPageDrag();
  dragState = { x: event.clientX, y: event.clientY, pointerId: event.pointerId };
}
</script>

<template>
  <section class="onboarding-page" :aria-label="t('onboarding.aria')" @pointerdown="onPagePointerDown" @pointermove="onPagePointerMove" @pointerup="stopPageDrag" @pointercancel="stopPageDrag" @contextmenu.prevent>
    <div class="onboarding-panel">
      <header class="onboarding-header">
        <div class="onboarding-heading">
          <img class="onboarding-logo" src="/favicon.svg" alt="" draggable="false">
          <h1 class="onboarding-title">{{ steps[step - 1] }}</h1>
        </div>
        <div class="onboarding-controls">
          <button
            type="button"
            class="onboarding-icon-btn"
            id="onboarding-theme-toggle"
            :aria-label="theme.resolved === 'dark' ? t('titlebar.switchToLight') : t('titlebar.switchToDark')"
            @click="toggleTheme"
          >
            <AppIcon :name="theme.resolved === 'dark' ? 'sun' : 'moon'" />
          </button>
          <div class="onboarding-lang-switch" role="group" :aria-label="t('onboarding.languageAria')">
            <button type="button" class="onboarding-lang-btn" :class="{ 'is-active': config.config.general.language === 'zh-CN' }" :aria-pressed="config.config.general.language === 'zh-CN'" @click="chooseLanguage('zh-CN')">{{ t("language.zh") }}</button>
            <button type="button" class="onboarding-lang-btn" :class="{ 'is-active': config.config.general.language === 'en-US' }" :aria-pressed="config.config.general.language === 'en-US'" @click="chooseLanguage('en-US')">EN</button>
          </div>
          <button
            type="button"
            class="onboarding-icon-btn onboarding-close-btn"
            :aria-label="t('titlebar.closeWindow')"
            @click="closeOnboardingWindow"
          >
            <AppIcon name="x" />
          </button>
        </div>
      </header>

      <p v-if="onboarding.lastError" class="onboarding-error" role="alert">{{ onboarding.lastError }}</p>

      <div class="onboarding-stage">
        <div v-if="step === 1" key="1" class="onboarding-step onboarding-step-path">
          <div class="onboarding-path-block">
            <span class="onboarding-kicker">
              <AppIcon name="database" />
              {{ selectedDataDir ? t("onboarding.selectedDataDir") : t("onboarding.currentDataDir") }}
            </span>
            <p class="onboarding-current" :class="{ 'onboarding-picked-path': selectedDataDir }" aria-live="polite">
              {{ selectedDataDir || currentDataDir || t("onboarding.readingDataDir") }}
            </p>
            <button v-if="selectedDataDir" type="button" class="text-btn onboarding-hint" data-action="reset-data-dir" :disabled="onboarding.saving" @click="resetDataDir">{{ t("onboarding.resetDataDir") }}</button>
          </div>
          <button type="button" class="text-btn onboarding-pick-dir" id="onboarding-pick-data-dir-btn" :disabled="onboarding.saving" @click="pickDataDir">{{ t("onboarding.selectFolder") }}</button>
        </div>

        <form v-else-if="step === 2" key="2" id="onboarding-provider-form" class="onboarding-step onboarding-provider" @submit.prevent="submitProvider">
          <div class="onboarding-provider-inner">
            <ProviderForm
              variant="onboarding"
              :form="providerForm"
              api-key-input-id="onboarding-api-key-input"
              :provider-id="providerEditing?.id ?? ''"
              :api-key-configured="providerConfigured"
              @type-change="changeProviderType"
            />
          </div>
        </form>

        <div v-else-if="step === 3" key="3" class="onboarding-step onboarding-step-sources">
          <div class="onboarding-source-block">
            <div class="onboarding-source-list" role="group" :aria-label="t('onboarding.collectSourcesAria')">
              <label
                v-for="source in COLLECT_SOURCE_OPTIONS"
                :key="source.id"
                class="onboarding-source-item"
                :class="{ 'is-checked': Boolean(config.config.collector.sources[source.id]) }"
              >
                <input
                  type="checkbox"
                  :checked="Boolean(config.config.collector.sources[source.id])"
                  :disabled="collector.running || config.saving"
                  @change="toggleSource(source.id)"
                >
                <span>{{ source.label }}</span>
              </label>
            </div>
            <p v-if="!hasEnabledSource" class="onboarding-error" role="alert">
              {{ t("onboarding.errors.needSource") }}
            </p>
          </div>
        </div>

        <div v-else-if="step === 4" key="4" class="onboarding-step onboarding-step-preset">
          <CollectorPresetPicker
            variant="onboarding"
            :selected-preset-ids="selectedPresetIds"
            :available-journals="collector.availableJournals"
            :available-arxiv="collector.availableArxivCategories"
            :available-biorxiv="collector.availableBiorxivCategories"
            @apply="applyPreset"
          />
        </div>

        <div v-else key="5" class="onboarding-step onboarding-step-collect">
          <div class="onboarding-scope-block">
            <span class="onboarding-kicker">
              <AppIcon name="library" />
              {{ t("onboarding.journalsSection") }}
            </span>
            <JournalPicker
              variant="onboarding"
              initial-selected-only
              :core="coreJournals"
              :extended="extendedJournals"
              :selected="collector.selectedJournals"
              :available-count="collector.availableJournals.length"
              @update:selected="onJournalsSelected"
              @select-all="collector.selectAll()"
              @clear="collector.clearJournals()"
            />
            <p v-if="!selectedCount" class="onboarding-error" role="alert">
              {{ t("onboarding.errors.needJournal") }}
            </p>
          </div>
          <div v-if="arxivEnabled" class="onboarding-arxiv-block">
            <span class="onboarding-kicker">
              <AppIcon name="tag" />
              {{ t("onboarding.arxivCategories") }}
            </span>
            <CollectorCategoryPicker
              source="arxiv"
              variant="onboarding"
              initial-selected-only
              :groups="collector.arxivCategoryGroups"
              :selected="collector.selectedArxivCategories"
              :defaults="collector.arxivCategoryDefaults"
              :max-selected="collector.maxSelectedArxivCategories"
              @update:selected="onArxivSelected"
            />
          </div>
          <div v-if="biorxivEnabled" class="onboarding-biorxiv-block">
            <span class="onboarding-kicker">
              <AppIcon name="tag" />
              {{ t("onboarding.biorxivCategories") }}
            </span>
            <CollectorCategoryPicker
              source="biorxiv"
              variant="onboarding"
              initial-selected-only
              :groups="collector.biorxivCategoryGroups"
              :selected="collector.selectedBiorxivCategories"
              :defaults="collector.biorxivCategoryDefaults"
              :max-selected="collector.maxSelectedBiorxivCategories"
              @update:selected="onBiorxivSelected"
            />
          </div>
          <div class="onboarding-range-block">
            <span class="onboarding-kicker">
              <AppIcon name="calendar" />
              {{ t("collectRange.title") }}
            </span>
            <CollectRangePicker v-model="collectRange" :disabled="collector.running" />
          </div>
          <div v-if="collectionStarted" class="collection-progress" role="status" aria-live="polite">
            <div class="progress-meta">
              <span>{{ collector.running ? collector.progressMessage : collectionDone ? t("onboarding.collectDone") : t("onboarding.collectStatus") }}</span>
              <strong>{{ collector.percent }}%</strong>
            </div>
            <div class="progress-track" role="progressbar" :aria-label="t('onboarding.collectProgressAria')" aria-valuemin="0" aria-valuemax="100" :aria-valuenow="collector.percent">
              <div class="progress-fill" :class="{ 'is-error': collectionFailed }" :style="{ width: `${collector.percent}%` }"></div>
            </div>
            <ul v-if="collector.running && collector.progress?.sources?.length" class="progress-sources">
              <li v-for="source in collector.progress.sources" :key="source.source" :class="`is-${source.status}`">
                <span>{{ sourceLabel(source.source) }}</span>
                <span>{{ source.message }}</span>
              </li>
            </ul>
            <p v-if="collectionFailed" class="onboarding-error" role="alert">{{ failureText() }}</p>
          </div>
        </div>
      </div>

      <footer class="onboarding-footer">
        <div class="onboarding-actions">
          <template v-if="step === 1">
            <button type="button" class="text-btn" data-action="skip-onboarding" :disabled="onboarding.saving" @click="submitDataDir(true)">{{ selectedDataDir ? t("onboarding.saveAndSkip") : t("onboarding.skip") }}</button>
            <button type="button" class="primary-btn" :disabled="onboarding.saving" @click="submitDataDir(false)">{{ onboarding.saving ? t("onboarding.checking") : t("onboarding.continue") }}</button>
          </template>
          <template v-else-if="step === 2">
            <button type="button" class="text-btn" @click="onboarding.go(1)">{{ t("onboarding.previous") }}</button>
            <button type="button" class="text-btn" @click="onboarding.lastError = ''; onboarding.go(3)">{{ t("onboarding.later") }}</button>
            <button type="button" class="primary-btn" :disabled="onboarding.saving" @click="submitProvider">{{ onboarding.saving ? t("onboarding.saving") : t("onboarding.continue") }}</button>
          </template>
          <template v-else-if="step === 3">
            <button type="button" class="text-btn" @click="onboarding.go(2)">{{ t("onboarding.previous") }}</button>
            <button type="button" class="primary-btn" :disabled="!hasEnabledSource" @click="continueFromSources">{{ t("onboarding.continue") }}</button>
          </template>
          <template v-else-if="step === 4">
            <button type="button" class="text-btn" @click="onboarding.go(3)">{{ t("onboarding.previous") }}</button>
            <button type="button" class="primary-btn" @click="continueFromPreset">{{ t("onboarding.continue") }}</button>
          </template>
          <template v-else>
            <button type="button" class="text-btn" @click="onboarding.go(4)">{{ t("onboarding.previous") }}</button>
            <template v-if="!collectionStarted || collectionFailed">
              <button type="button" class="text-btn" @click="enterApp">{{ t("onboarding.enterFirst") }}</button>
              <button type="button" class="primary-btn" :disabled="collector.running || !canStartCollection" @click="startCollection">{{ collector.running ? t("onboarding.collecting") : collectionFailed ? t("onboarding.retrying") : t("onboarding.startCollect") }}</button>
            </template>
            <button v-else-if="collectionDone" type="button" class="primary-btn" @click="enterApp">{{ t("onboarding.enterApp") }}</button>
            <button v-else type="button" class="text-btn" @click="enterApp">{{ t("onboarding.continueBackground") }}</button>
          </template>
        </div>
      </footer>
    </div>
  </section>
</template>
