<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import CollectRangePicker from "../collector/CollectRangePicker.vue";
import ToggleRow from "../ui/ToggleRow.vue";
import CollectorCategoryPicker from "./CollectorCategoryPicker.vue";
import CollectorPresetPicker from "./CollectorPresetPicker.vue";
import JournalPicker from "./JournalPicker.vue";
import { COLLECT_SOURCE_OPTIONS } from "./sources";
import {
  collectRangeError,
  collectRangeRequest,
  defaultCollectRangeValue,
  type CollectRangeValue,
} from "../../domain/collectRange";
import { activePresetId } from "../../domain/collectorPresets";
import { useCollectorStore } from "../../stores/collector";
import { useConfigStore } from "../../stores/config";
import { useUiStore } from "../../stores/ui";
import { sourceLabel } from "../../domain";

const props = withDefaults(defineProps<{
  showJournals?: boolean;
  showSchedule?: boolean;
  migrating?: boolean;
}>(), {
  showJournals: true,
  showSchedule: false,
  migrating: false,
});

const emit = defineEmits<{
  (event: "update:showJournals", value: boolean): void;
  (event: "update:showSchedule", value: boolean): void;
}>();

const { t } = useI18n();
const config = useConfigStore();
const collector = useCollectorStore();
const ui = useUiStore();

const collectorConcurrency = ref(config.config.collector.concurrency);
const collectorMaxPerSource = ref(config.config.collector.maxPerSource);
const collectorSources = ref<Record<string, boolean>>({ ...config.config.collector.sources });
const collectRange = ref<CollectRangeValue>(defaultCollectRangeValue());
const scheduleDraft = ref<string[]>([]);
const scheduleEnabled = ref(true);
const scheduleError = ref("");
const selectedPresetIds = ref<string[]>(detectActivePresetIds());
let presetStateInitialized = collector.availableJournals.length > 0;

function detectActivePresetIds(): string[] {
  const presetId = activePresetId(
    {
      journals: collector.selectedJournals,
      arxiv: collector.selectedArxivCategories,
      biorxiv: collector.selectedBiorxivCategories,
    },
    {
      journals: collector.availableJournals,
      arxiv: collector.availableArxivCategories,
      biorxiv: collector.availableBiorxivCategories,
    },
    "all",
  );
  return presetId ? [presetId] : [];
}

const coreJournals = computed(() => collector.journalGroups.core);
const extendedJournals = computed(() => collector.journalGroups.extended);
const totalJournals = computed(() => (
  collector.availableJournals.length || coreJournals.value.length + extendedJournals.value.length
));

watch(
  () => config.config.collector,
  (value) => {
    collectorConcurrency.value = value.concurrency;
    collectorMaxPerSource.value = value.maxPerSource;
    collectorSources.value = { ...value.sources };
  },
  { deep: true },
);

watch(() => props.showSchedule, (open) => {
  if (open) initScheduleDraft();
  else scheduleError.value = "";
}, { immediate: true });

watch(
  () => [
    collector.availableJournals.length,
    collector.availableArxivCategories.length,
    collector.availableBiorxivCategories.length,
  ],
  ([journals, arxiv, biorxiv]) => {
    if (presetStateInitialized || !journals || !arxiv || !biorxiv) return;
    presetStateInitialized = true;
    selectedPresetIds.value = detectActivePresetIds();
  },
);

function initScheduleDraft(): void {
  scheduleError.value = "";
  const configured = collector.schedule.times || [];
  scheduleDraft.value = configured.length ? [...configured] : ["06:00"];
  scheduleEnabled.value = collector.schedule.enabled;
}

async function saveCollectorPrefs(silent = false): Promise<void> {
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

function onCollectorSourceChange(sourceId: string, wanted: boolean): void {
  const next = { ...collectorSources.value, [sourceId]: wanted };
  if (!Object.values(next).some(Boolean)) {
    ui.showToast(t("settingsPage.toasts.atLeastOneSource"), true);
    return;
  }
  collectorSources.value = next;
  void saveCollectorPrefs();
}

async function saveJournalsAuto(): Promise<void> {
  if (!collector.selectedJournals.length) {
    ui.showToast(t("settingsPage.toasts.keepOneJournal"), true);
    return;
  }
  await collector.saveJournals(true);
}

function onJournalsChange(next: string[]): void {
  selectedPresetIds.value = [];
  collector.selectedJournals = next;
  void saveJournalsAuto();
}

async function selectJournals(kind: "all" | "core"): Promise<void> {
  selectedPresetIds.value = [];
  if (kind === "all") collector.selectAll();
  else collector.selectCore();
  await saveJournalsAuto();
}

function clearJournalsAuto(): void {
  selectedPresetIds.value = [];
  collector.clearJournals();
  void saveJournalsAuto();
}

async function saveArxivCategoriesAuto(): Promise<boolean> {
  if (!collector.selectedArxivCategories.length) return false;
  return collector.saveArxivCategories(true);
}

function onArxivCategoriesChange(next: string[]): void {
  selectedPresetIds.value = [];
  collector.selectedArxivCategories = next;
  void saveArxivCategoriesAuto();
}

async function saveBiorxivCategoriesAuto(): Promise<boolean> {
  if (!collector.selectedBiorxivCategories.length) return false;
  return collector.saveBiorxivCategories(true);
}

function onBiorxivCategoriesChange(next: string[]): void {
  selectedPresetIds.value = [];
  collector.selectedBiorxivCategories = next;
  void saveBiorxivCategoriesAuto();
}

async function onPresetApply(payload: {
  presetId: string;
  presetIds: string[];
  journals: string[];
  arxiv: string[];
  biorxiv: string[];
}): Promise<void> {
  const saves: Promise<boolean>[] = [];
  const arxiv = payload.arxiv.slice(0, collector.maxSelectedArxivCategories);
  const biorxiv = payload.biorxiv.slice(0, collector.maxSelectedBiorxivCategories);
  presetStateInitialized = true;
  selectedPresetIds.value = [...payload.presetIds];
  collector.selectedJournals = [...payload.journals];
  collector.selectedArxivCategories = [...arxiv];
  collector.selectedBiorxivCategories = [...biorxiv];
  if (payload.journals.length) {
    saves.push(collector.saveJournals(true));
  }
  if (arxiv.length) {
    saves.push(collector.saveArxivCategories(true));
  }
  if (biorxiv.length) {
    saves.push(collector.saveBiorxivCategories(true));
  }
  await Promise.all(saves);
}

function toggleSchedule(): void {
  if (props.showSchedule) {
    scheduleError.value = "";
    emit("update:showSchedule", false);
    return;
  }
  initScheduleDraft();
  emit("update:showSchedule", true);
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

function onScheduleCommit(): void {
  void saveSchedule(true);
}

async function saveSchedule(silent = false): Promise<void> {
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

async function collectNow(): Promise<void> {
  if (collector.running || props.migrating) return;
  if (!collector.selectedJournals.length) {
    ui.showToast(t("settingsPage.toasts.needJournal"), true);
    return;
  }
  if (!(await collector.saveJournals(true))) return;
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
</script>

<template>
  <div class="settings-panel" id="collector-settings">
    <section class="settings-group">
      <div class="settings-group-head">
        <h3 class="settings-group-title">{{ t("settingsPage.collector.sections.scope") }}</h3>
        <p class="settings-group-hint">{{ t("settingsPage.collector.sections.scopeHint") }}</p>
      </div>

      <div class="settings-card" id="collector-sources-settings">
        <h3 class="settings-card-title">{{ t("settingsPage.collector.sourcesTitle") }}</h3>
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

      <section class="collection-preset-section" id="collection-preset-settings">
        <h3 class="settings-card-title">{{ t("collectorPresets.title") }}</h3>
        <CollectorPresetPicker
          :available-journals="collector.availableJournals"
          :available-arxiv="collector.availableArxivCategories"
          :available-biorxiv="collector.availableBiorxivCategories"
          :selected-preset-ids="selectedPresetIds"
          @apply="onPresetApply"
        />
      </section>

      <div class="settings-card" id="journal-scope-settings">
        <div class="settings-card-head">
          <h3 class="settings-card-title">{{ t("settingsPage.collector.journalsTitle") }}</h3>
          <div class="settings-card-actions">
            <span class="settings-status" id="journal-scope-count">
              {{ t("settingsPage.collector.journalsCount", {
                selected: collector.selectedJournals.length,
                total: totalJournals,
              }) }}
            </span>
            <button type="button" class="text-btn" id="toggle-journals-btn" @click="emit('update:showJournals', !showJournals)">
              {{ showJournals ? t("settingsPage.collector.scheduleCollapse") : t("settingsPage.collector.expand") }}
            </button>
          </div>
        </div>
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

      <div v-if="collectorSources.arxiv" class="settings-card" id="arxiv-category-settings">
        <h3 class="settings-card-title">{{ t("settingsPage.collector.arxivCategoriesTitle") }}</h3>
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
        <h3 class="settings-card-title">{{ t("settingsPage.collector.biorxivCategoriesTitle") }}</h3>
        <CollectorCategoryPicker
          source="biorxiv"
          :groups="collector.biorxivCategoryGroups"
          :selected="collector.selectedBiorxivCategories"
          :defaults="collector.biorxivCategoryDefaults"
          :max-selected="collector.maxSelectedBiorxivCategories"
          @update:selected="onBiorxivCategoriesChange"
        />
      </div>
    </section>

    <section class="settings-group">
      <div class="settings-group-head">
        <h3 class="settings-group-title">{{ t("settingsPage.collector.sections.run") }}</h3>
        <p class="settings-group-hint">{{ t("settingsPage.collector.sections.runHint") }}</p>
      </div>

      <div class="settings-card" id="collector-params-settings">
        <h3 class="settings-card-title">{{ t("settingsPage.collector.paramsTitle") }}</h3>
        <div class="settings-grid-2">
          <label class="settings-field" for="collector-concurrency">
            <span class="settings-field-label">{{ t("settingsPage.collector.concurrency") }}</span>
            <input id="collector-concurrency" v-model.number="collectorConcurrency" type="number" min="1" max="32" @change="saveCollectorPrefs()">
          </label>
          <label class="settings-field" for="collector-max-per-source">
            <span class="settings-field-label">{{ t("settingsPage.collector.maxPerSource") }}</span>
            <input id="collector-max-per-source" v-model.number="collectorMaxPerSource" type="number" min="1" max="200" @change="saveCollectorPrefs()">
          </label>
        </div>
      </div>

      <div class="settings-card" id="collector-schedule-settings">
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
              <input v-model="scheduleDraft[index]" type="time" :aria-label="t('settingsPage.collector.scheduleTimeAria', { index: index + 1 })" @change="onScheduleCommit">
              <button type="button" class="text-btn" :disabled="scheduleDraft.length <= 1" @click="removeScheduleTime(index)">{{ t("settingsPage.collector.remove") }}</button>
            </div>
          </div>
          <p v-else class="settings-status">{{ t("settingsPage.collector.noSchedule") }}</p>
          <button v-if="scheduleDraft.length < 12" type="button" class="text-btn" id="add-schedule-time-btn" @click="addScheduleTime">{{ t("settingsPage.collector.addTime") }}</button>
          <p v-if="scheduleError" class="settings-status settings-error" role="alert">{{ scheduleError }}</p>
        </div>
      </div>

      <div class="settings-card" id="collector-run-settings">
        <h3 class="settings-card-title">{{ t("collectRange.title") }}</h3>
        <CollectRangePicker v-model="collectRange" :disabled="collector.running || migrating" />
        <p v-for="source in collector.failedSources" :key="source.source" class="settings-status settings-error" role="status">{{ t("settingsPage.toasts.failedSource", { source: sourceLabel(source.source), error: source.error || t("common.unknownError") }) }}</p>
        <div class="settings-actions">
          <button type="button" class="primary-btn" id="collect-apply-btn" :disabled="collector.running || migrating" @click="collectNow">{{ collector.running ? t("settingsPage.collector.collecting") : t("settingsPage.collector.collectNow") }}</button>
        </div>
      </div>
    </section>
  </div>
</template>
