<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import {
  COLLECTOR_PRESETS,
  COLLECTOR_PRESET_FIELDS,
  activePresetId,
  fieldForPreset,
  presetFieldName,
  presetName,
  resolvePresetSelection,
  type CollectorPreset,
  type CollectorPresetFieldId,
  type CollectorPresetScope,
} from "../../domain/collectorPresets";

const props = withDefaults(defineProps<{
  availableJournals: string[];
  availableArxiv?: string[];
  availableBiorxiv?: string[];
  selectedJournals: string[];
  selectedArxiv?: string[];
  selectedBiorxiv?: string[];
  scope?: CollectorPresetScope;
  variant?: "settings" | "onboarding";
}>(), {
  availableArxiv: () => [],
  availableBiorxiv: () => [],
  selectedArxiv: () => [],
  selectedBiorxiv: () => [],
  scope: "all",
  variant: "settings",
});

const emit = defineEmits<{
  (event: "apply", payload: {
    presetId: string;
    journals: string[];
    arxiv: string[];
    biorxiv: string[];
  }): void;
}>();

const { t, locale } = useI18n();
const activeFieldId = ref<CollectorPresetFieldId>(COLLECTOR_PRESET_FIELDS[0].id);

const availability = computed(() => ({
  journals: props.availableJournals,
  arxiv: props.availableArxiv,
  biorxiv: props.availableBiorxiv,
}));
const selection = computed(() => ({
  journals: props.selectedJournals,
  arxiv: props.selectedArxiv,
  biorxiv: props.selectedBiorxiv,
}));
const currentPresetId = computed(() => activePresetId(selection.value, availability.value, props.scope));
const currentPreset = computed<CollectorPreset | null>(() => {
  if (!currentPresetId.value) return null;
  return COLLECTOR_PRESETS.find((preset) => preset.id === currentPresetId.value) ?? null;
});
const currentField = computed(() => (
  COLLECTOR_PRESET_FIELDS.find((field) => field.id === activeFieldId.value) ?? COLLECTOR_PRESET_FIELDS[0]
));
const isOnboarding = computed(() => props.variant === "onboarding");
const activeLabel = computed(() => (
  currentPreset.value
    ? t("collectorPresets.active", { name: presetName(currentPreset.value, locale.value) })
    : t("collectorPresets.custom")
));
const summary = computed(() => {
  if (props.scope === "journals") {
    return t("collectorPresets.summaryJournals", { journals: props.selectedJournals.length });
  }
  if (props.scope === "categories") {
    return t("collectorPresets.summaryCategories", {
      arxiv: props.selectedArxiv.length,
      biorxiv: props.selectedBiorxiv.length,
    });
  }
  return t("collectorPresets.summaryAll", {
    journals: props.selectedJournals.length,
    arxiv: props.selectedArxiv.length,
    biorxiv: props.selectedBiorxiv.length,
  });
});

watch(currentPresetId, (presetId) => {
  const field = fieldForPreset(presetId);
  if (field) activeFieldId.value = field;
}, { immediate: true });

function coverage(preset: CollectorPreset): string {
  const resolved = resolvePresetSelection(preset, availability.value);
  if (props.scope === "journals") {
    return t("collectorPresets.coverageJournals", { journals: resolved.journals.length });
  }
  if (props.scope === "categories") {
    return t("collectorPresets.coverageCategories", {
      arxiv: resolved.arxiv.length,
      biorxiv: resolved.biorxiv.length,
    });
  }
  return t("collectorPresets.coverageAll", {
    journals: resolved.journals.length,
    arxiv: resolved.arxiv.length,
    biorxiv: resolved.biorxiv.length,
  });
}

function canApply(preset: CollectorPreset): boolean {
  const resolved = resolvePresetSelection(preset, availability.value);
  if (props.scope === "journals") return resolved.journals.length > 0;
  if (props.scope === "categories") return resolved.arxiv.length > 0 || resolved.biorxiv.length > 0;
  return resolved.journals.length > 0 || resolved.arxiv.length > 0 || resolved.biorxiv.length > 0;
}

function applyPreset(preset: CollectorPreset): void {
  if (!canApply(preset)) return;
  const resolved = resolvePresetSelection(preset, availability.value);
  emit("apply", {
    presetId: preset.id,
    journals: [...resolved.journals],
    arxiv: [...resolved.arxiv],
    biorxiv: [...resolved.biorxiv],
  });
}
</script>

<template>
  <section
    class="collector-preset-picker"
    :class="{ 'collector-preset-picker--onboarding': isOnboarding }"
    :aria-label="t('collectorPresets.aria')"
  >
    <div class="collector-preset-head">
      <div class="collector-preset-heading">
        <p class="collector-preset-title">{{ t("collectorPresets.title") }}</p>
        <p class="collector-preset-summary">{{ summary }}</p>
      </div>
      <span class="collector-preset-active" :class="{ 'is-custom': !currentPreset }">{{ activeLabel }}</span>
    </div>
    <div class="collector-preset-fields" role="tablist" :aria-label="t('collectorPresets.fieldAria')">
      <button
        v-for="field in COLLECTOR_PRESET_FIELDS"
        :key="field.id"
        type="button"
        role="tab"
        class="collector-preset-field"
        :class="{ 'is-active': activeFieldId === field.id }"
        :aria-selected="activeFieldId === field.id"
        @click="activeFieldId = field.id"
      >{{ presetFieldName(field, locale) }}</button>
    </div>
    <div class="collector-preset-grid">
      <button
        v-for="preset in currentField.presets"
        :key="preset.id"
        type="button"
        class="collector-preset-option"
        :class="{ 'is-active': currentPresetId === preset.id }"
        :disabled="!canApply(preset)"
        :aria-label="t('collectorPresets.applyAria', { name: presetName(preset, locale) })"
        :aria-pressed="currentPresetId === preset.id"
        @click="applyPreset(preset)"
      >
        <strong>{{ presetName(preset, locale) }}</strong>
        <span>{{ coverage(preset) }}</span>
      </button>
    </div>
  </section>
</template>
