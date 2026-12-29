<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import {
  COLLECTOR_PRESETS,
  COLLECTOR_PRESET_FIELDS,
  presetFieldName,
  presetName,
  resolvePresetSelection,
  resolvePresetSelections,
  type CollectorPreset,
  type CollectorPresetFieldId,
} from "../../domain/collectorPresets";

const props = withDefaults(defineProps<{
  availableJournals: string[];
  availableArxiv?: string[];
  availableBiorxiv?: string[];
  variant?: "settings" | "onboarding";
  selectedPresetIds?: string[];
}>(), {
  availableArxiv: () => [],
  availableBiorxiv: () => [],
  variant: "settings",
  selectedPresetIds: () => [],
});

const emit = defineEmits<{
  (event: "apply", payload: {
    presetId: string;
    presetIds: string[];
    journals: string[];
    arxiv: string[];
    biorxiv: string[];
  }): void;
}>();

const { t, locale } = useI18n();
const activeFieldId = ref<CollectorPresetFieldId>(COLLECTOR_PRESET_FIELDS[0].id);
const localSelectedPresetIds = ref<string[]>([...props.selectedPresetIds]);

const availability = computed(() => ({
  journals: props.availableJournals,
  arxiv: props.availableArxiv,
  biorxiv: props.availableBiorxiv,
}));
const currentField = computed(() => (
  COLLECTOR_PRESET_FIELDS.find((field) => field.id === activeFieldId.value) ?? COLLECTOR_PRESET_FIELDS[0]
));
const isOnboarding = computed(() => props.variant === "onboarding");

watch(() => props.selectedPresetIds, (ids) => {
  localSelectedPresetIds.value = [...ids];
}, { deep: true });

function coverage(preset: CollectorPreset): string {
  const resolved = resolvePresetSelection(preset, availability.value);
  return t("collectorPresets.coverageAll", {
    journals: resolved.journals.length,
    arxiv: resolved.arxiv.length,
    biorxiv: resolved.biorxiv.length,
  });
}

function canApply(preset: CollectorPreset): boolean {
  const resolved = resolvePresetSelection(preset, availability.value);
  return resolved.journals.length > 0 || resolved.arxiv.length > 0 || resolved.biorxiv.length > 0;
}

function isPresetSelected(presetId: string): boolean {
  return localSelectedPresetIds.value.includes(presetId);
}

function applyPreset(preset: CollectorPreset): void {
  const nextIds = localSelectedPresetIds.value.includes(preset.id)
    ? localSelectedPresetIds.value.filter((id) => id !== preset.id)
    : [...localSelectedPresetIds.value, preset.id];
  const selectedPresets = nextIds
    .map((id) => COLLECTOR_PRESETS.find((item) => item.id === id))
    .filter((item): item is CollectorPreset => Boolean(item));
  const combined = resolvePresetSelections(selectedPresets, availability.value);
  localSelectedPresetIds.value = nextIds;
  emit("apply", {
    presetId: preset.id,
    presetIds: nextIds,
    journals: [...combined.journals],
    arxiv: [...combined.arxiv],
    biorxiv: [...combined.biorxiv],
  });
}
</script>

<template>
  <section
    class="collector-preset-picker"
    :class="{ 'collector-preset-picker--onboarding': isOnboarding }"
    :aria-label="t('collectorPresets.aria')"
  >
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
        :class="{ 'is-active': isPresetSelected(preset.id) }"
        :disabled="!canApply(preset) && !isPresetSelected(preset.id)"
        :aria-label="t('collectorPresets.applyAria', { name: presetName(preset, locale) })"
        :aria-pressed="isPresetSelected(preset.id)"
        @click="applyPreset(preset)"
      >
        <strong>{{ presetName(preset, locale) }}</strong>
        <span>{{ coverage(preset) }}</span>
      </button>
    </div>
  </section>
</template>
