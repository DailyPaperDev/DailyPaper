<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import {
  MAX_PROVIDER_MODELS,
  validateProviderModels,
} from "../../composables/useProviderForm";

const props = withDefaults(defineProps<{
  defaultModel: string;
  models?: string[];
  placeholder?: string;
  disabled?: boolean;
}>(), {
  models: () => [],
  placeholder: "",
  disabled: false,
});

const emit = defineEmits<{
  (event: "update:defaultModel", value: string): void;
  (event: "update:models", value: string[]): void;
}>();

const { t } = useI18n();

interface ModelRow {
  model: string;
  isDefault: boolean;
}

const rows = computed<ModelRow[]>(() => [
  { model: props.defaultModel, isDefault: true },
  ...props.models.map((model) => ({ model, isDefault: false })),
]);
const validationError = computed(() => validateProviderModels(props.defaultModel, props.models));
const canAdd = computed(() => !props.disabled && rows.value.length < MAX_PROVIDER_MODELS);
const validationMessage = computed(() => {
  if (validationError.value === "max") {
    return t("settingsPage.ai.modelLimitError", { count: MAX_PROVIDER_MODELS });
  }
  if (validationError.value === "duplicate") {
    const seen = new Set<string>();
    const duplicate = rows.value
      .map((row) => row.model.trim())
      .find((model) => {
        if (!model) return false;
        if (seen.has(model)) return true;
        seen.add(model);
        return false;
      });
    return t("settingsPage.ai.modelDuplicateError", { model: duplicate ?? "" });
  }
  if (validationError.value === "empty") return t("settingsPage.ai.modelEmptyError");
  return "";
});

function updateRow(index: number, value: string): void {
  if (index === 0) {
    emit("update:defaultModel", value);
    return;
  }
  const next = [...props.models];
  next[index - 1] = value;
  emit("update:models", next);
}

function onRowInput(index: number, event: Event): void {
  if (!(event.target instanceof HTMLInputElement)) return;
  updateRow(index, event.target.value);
}

function setDefault(index: number): void {
  if (index <= 0 || props.disabled) return;
  const selected = rows.value[index];
  if (!selected) return;
  const rest = rows.value
    .filter((_, rowIndex) => rowIndex !== index)
    .map((row) => row.model);
  emit("update:defaultModel", selected.model);
  emit("update:models", rest);
}

function removeRow(index: number): void {
  if (props.disabled || rows.value.length <= 1) return;
  if (index === 0) {
    const next = rows.value[1];
    if (!next) return;
    emit("update:defaultModel", next.model);
    emit("update:models", rows.value.slice(2).map((row) => row.model));
    return;
  }
  emit("update:models", props.models.filter((_, modelIndex) => modelIndex !== index - 1));
}

function addRow(): void {
  if (!canAdd.value) return;
  emit("update:models", [...props.models, ""]);
}
</script>

<template>
  <section class="ai-model-list" :aria-label="t('settingsPage.ai.modelListTitle')">
    <div class="ai-model-list__head">
      <span class="ai-model-list__title">{{ t("settingsPage.ai.modelListTitle") }}</span>
      <span class="ai-model-list__count" :class="{ 'is-limit': rows.length >= MAX_PROVIDER_MODELS }">
        {{ rows.length }} / {{ MAX_PROVIDER_MODELS }}
      </span>
    </div>

    <div class="ai-model-rows">
      <div
        v-for="(row, index) in rows"
        :key="index"
        class="ai-model-row"
        :class="{ 'is-default': row.isDefault, 'is-invalid': validationError !== null }"
      >
        <input
          class="ai-input ai-model-row__input"
          type="text"
          spellcheck="false"
          :value="row.model"
          :placeholder="placeholder || t('settingsPage.ai.modelPlaceholder')"
          :aria-label="t('settingsPage.ai.modelRowAria', { index: index + 1 })"
          :disabled="disabled"
          @input="onRowInput(index, $event)"
        >
        <button
          type="button"
          class="ai-model-default-btn"
          :class="{ 'is-active': row.isDefault }"
          :disabled="disabled || row.isDefault"
          :aria-label="row.isDefault ? t('settingsPage.ai.defaultBadge') : t('settingsPage.ai.modelSetDefault')"
          :title="row.isDefault ? t('settingsPage.ai.defaultBadge') : t('settingsPage.ai.modelSetDefault')"
          @click="setDefault(index)"
        >
          <svg v-if="row.isDefault" viewBox="0 0 16 16" aria-hidden="true">
            <path d="m3.5 8.2 2.9 2.9 6.1-6.2" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
          <span>{{ row.isDefault ? t("settingsPage.ai.defaultBadge") : t("settingsPage.ai.modelSetDefault") }}</span>
        </button>
        <button
          type="button"
          class="ai-model-remove-btn"
          :disabled="disabled || rows.length <= 1"
          :aria-label="t('settingsPage.ai.modelRemove')"
          :title="t('settingsPage.ai.modelRemove')"
          @click="removeRow(index)"
        >
          <svg viewBox="0 0 16 16" aria-hidden="true">
            <path d="M4 4.5 12 12.5M12 4.5 4 12.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
          </svg>
        </button>
      </div>
    </div>

    <p v-if="validationMessage" class="ai-model-error" role="alert">{{ validationMessage }}</p>

    <button
      type="button"
      class="ai-model-add-btn"
      :disabled="!canAdd"
      @click="addRow"
    >
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <path d="M8 3.5v9M3.5 8h9" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
      </svg>
      <span>{{ t("settingsPage.ai.modelAdd") }}</span>
    </button>
  </section>
</template>

<style scoped>
.ai-model-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
  min-width: 0;
}

.ai-model-list__head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  min-height: 20px;
}

.ai-model-list__title {
  color: var(--muted);
  font-size: 12px;
  font-weight: 500;
  line-height: 18px;
}

.ai-model-list__count {
  color: var(--faint);
  font-size: 11px;
  line-height: 16px;
  font-variant-numeric: tabular-nums;
}

.ai-model-list__count.is-limit {
  color: var(--red);
}

.ai-model-rows {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.ai-model-row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto 28px;
  align-items: center;
  gap: 6px;
  min-height: 44px;
  padding: 6px 6px 6px 12px;
  border: 0.5px solid var(--line-control);
  border-radius: 12px;
  background: var(--input-bg);
  transition: border-color 120ms ease, box-shadow 120ms ease;
}

.ai-model-row:focus-within {
  border-color: var(--blue);
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--blue) 14%, transparent);
}

.ai-model-row.is-invalid {
  border-color: color-mix(in srgb, var(--red) 72%, var(--line-control));
}

.ai-model-row__input {
  min-width: 0;
  width: 100%;
}

html:not(.onboarding-window-mode) .settings-panel .ai-provider-editor .ai-model-row input.ai-model-row__input {
  box-sizing: border-box;
  width: 100%;
  height: 32px;
  padding: 0;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: 14px;
  line-height: 22px;
  outline: none;
  box-shadow: none;
}

html:not(.onboarding-window-mode) .settings-panel .ai-provider-editor .ai-model-row input.ai-model-row__input:focus {
  border: 0;
  outline: none;
  box-shadow: none;
}

.ai-model-default-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 4px;
  height: 28px;
  padding: 0 8px;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: 12px;
  line-height: 18px;
  white-space: nowrap;
  cursor: pointer;
  transition: background-color 120ms ease, color 120ms ease;
}

.ai-model-default-btn svg {
  width: 12px;
  height: 12px;
}

.ai-model-default-btn.is-active {
  color: var(--blue);
  font-weight: 500;
  opacity: 1;
}

.ai-model-default-btn:hover:not(:disabled):not(.is-active) {
  background: var(--surface-hover);
  color: var(--ink);
}

.ai-model-default-btn:disabled {
  cursor: default;
  opacity: 0.48;
}

.ai-model-default-btn.is-active:disabled {
  opacity: 1;
}

.ai-model-remove-btn {
  display: inline-grid;
  place-items: center;
  width: 28px;
  height: 28px;
  padding: 0;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  transition: background-color 120ms ease, color 120ms ease;
}

.ai-model-remove-btn svg {
  width: 13px;
  height: 13px;
}

.ai-model-remove-btn:hover:not(:disabled) {
  background: var(--surface-hover);
  color: var(--ink);
}

.ai-model-remove-btn:disabled {
  cursor: default;
  opacity: 0.32;
}

.ai-model-default-btn:focus-visible,
.ai-model-remove-btn:focus-visible,
.ai-model-add-btn:focus-visible {
  outline: none;
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--blue) 36%, transparent);
}

.ai-model-error {
  margin: -2px 0 0;
  color: var(--red);
  font-size: 12px;
  line-height: 18px;
}

.ai-model-add-btn {
  align-self: flex-start;
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 32px;
  padding: 0 10px;
  border: 0.5px solid var(--line-control);
  border-radius: 10px;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: 12px;
  line-height: 18px;
  cursor: pointer;
  transition: background-color 120ms ease, border-color 120ms ease;
}

.ai-model-add-btn svg {
  width: 13px;
  height: 13px;
}

.ai-model-add-btn:hover:not(:disabled) {
  border-color: var(--line-strong);
  background: var(--surface-hover);
}

.ai-model-add-btn:disabled {
  cursor: default;
  opacity: 0.4;
}

@media (max-width: 460px) {
  .ai-model-row {
    grid-template-columns: minmax(0, 1fr) 28px;
  }

  .ai-model-row__input {
    grid-column: 1 / -1;
  }

  .ai-model-default-btn {
    justify-self: start;
  }
}
</style>
