<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import {
  COLLECT_RANGE_MAX_DAYS,
  COLLECT_RANGE_PRESETS,
  collectRangeError,
  collectRangePreview,
  defaultCollectRangeValue,
  type CollectRangeMode,
  type CollectRangeValue,
} from "../../domain/collectRange";

const props = withDefaults(defineProps<{
  modelValue: CollectRangeValue;
  disabled?: boolean;
}>(), {
  disabled: false,
});

const emit = defineEmits<{
  (event: "update:modelValue", value: CollectRangeValue): void;
}>();

const { t } = useI18n();
const inputId = `collect-range-days-${Math.random().toString(36).slice(2, 8)}`;

const errorKey = computed(() => collectRangeError(props.modelValue));
const preview = computed(() => collectRangePreview(props.modelValue));

function update(patch: Partial<CollectRangeValue>): void {
  emit("update:modelValue", { ...props.modelValue, ...patch });
}

function setMode(mode: CollectRangeMode): void {
  if (props.disabled || props.modelValue.mode === mode) return;
  if (mode === "custom") {
    const base = collectRangePreview(props.modelValue) ?? defaultCollectRangeValue();
    update({ mode, since: base.since, until: base.until });
    return;
  }
  update({ mode, days: defaultCollectRangeValue(props.modelValue.days).days });
}

function selectPreset(days: number): void {
  if (props.disabled) return;
  const base = defaultCollectRangeValue(days);
  update({ mode: "days", days, since: base.since, until: base.until });
}

function onDaysInput(event: Event): void {
  if (!(event.target instanceof HTMLInputElement)) return;
  const raw = event.target.value.trim();
  const days = raw === "" ? 0 : Number(raw);
  update({ mode: "days", days });
}

function onDateInput(field: "since" | "until", event: Event): void {
  if (!(event.target instanceof HTMLInputElement)) return;
  update({ [field]: event.target.value });
}
</script>

<template>
  <div class="collect-range" :class="{ 'is-disabled': disabled }">
    <div class="collect-range-top">
      <div class="collect-range-modes" role="group" :aria-label="t('collectRange.modeAria')">
        <button
          type="button"
          class="collect-range-mode"
          :class="{ 'is-active': modelValue.mode === 'days' }"
          :aria-pressed="modelValue.mode === 'days'"
          :disabled="disabled"
          @click="setMode('days')"
        >{{ t("collectRange.modeDays") }}</button>
        <button
          type="button"
          class="collect-range-mode"
          :class="{ 'is-active': modelValue.mode === 'custom' }"
          :aria-pressed="modelValue.mode === 'custom'"
          :disabled="disabled"
          @click="setMode('custom')"
        >{{ t("collectRange.modeCustom") }}</button>
      </div>
      <label v-if="modelValue.mode === 'days'" class="collect-range-days" :for="inputId">
        <span>{{ t("collectRange.daysLabel") }}</span>
        <input
          :id="inputId"
          class="collect-range-days-input"
          type="number"
          inputmode="numeric"
          min="1"
          :max="COLLECT_RANGE_MAX_DAYS"
          step="1"
          :value="modelValue.days"
          :disabled="disabled"
          :aria-invalid="Boolean(errorKey)"
          @input="onDaysInput"
        >
        <span>{{ t("collectRange.daysUnit") }}</span>
      </label>
    </div>

    <div
      v-if="modelValue.mode === 'days'"
      class="collect-range-presets"
      role="group"
      :aria-label="t('collectRange.presetsAria')"
    >
      <button
        v-for="preset in COLLECT_RANGE_PRESETS"
        :key="preset"
        type="button"
        class="collect-range-chip"
        :class="{ 'is-active': modelValue.days === preset }"
        :aria-pressed="modelValue.days === preset"
        :disabled="disabled"
        @click="selectPreset(preset)"
      >{{ t("collectRange.presetDays", { days: preset }) }}</button>
    </div>

    <div v-else class="collect-range-dates">
      <label class="collect-range-date">
        <span>{{ t("collectRange.startLabel") }}</span>
        <input
          type="date"
          :value="modelValue.since"
          :max="modelValue.until || undefined"
          :disabled="disabled"
          @input="onDateInput('since', $event)"
        >
      </label>
      <span class="collect-range-arrow" aria-hidden="true">→</span>
      <label class="collect-range-date">
        <span>{{ t("collectRange.endLabel") }}</span>
        <input
          type="date"
          :value="modelValue.until"
          :min="modelValue.since || undefined"
          :disabled="disabled"
          @input="onDateInput('until', $event)"
        >
      </label>
    </div>

    <p
      class="collect-range-summary"
      :class="{ 'is-error': Boolean(errorKey) }"
      role="status"
      aria-live="polite"
    >
      <template v-if="errorKey">{{ t(`collectRange.errors.${errorKey}`) }}</template>
      <template v-else-if="preview">
        {{ t("collectRange.rangeSummary", { since: preview.since, until: preview.until, days: preview.days }) }}
      </template>
    </p>
    <p v-if="!errorKey" class="collect-range-hint">{{ t("collectRange.dedupHint") }}</p>
  </div>
</template>
