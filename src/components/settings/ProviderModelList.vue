<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import {
  advanceProviderModelSpecRename,
  MAX_PROVIDER_MODEL_LIMIT,
  MAX_PROVIDER_MODELS,
  resolveProviderModelSpecRenames,
  validateProviderModels,
  validateProviderModelSpecs,
  type ProviderModelSpecRenameTracker,
  type ProviderModelSpecField,
  type ProviderModelSpecValidationError,
} from "../../composables/useProviderForm";
import type { AiProviderModelSpec } from "../../types/api";

const props = withDefaults(defineProps<{
  defaultModel: string;
  models?: string[];
  modelSpecs?: AiProviderModelSpec[];
  placeholder?: string;
  disabled?: boolean;
}>(), {
  models: () => [],
  modelSpecs: () => [],
  placeholder: "",
  disabled: false,
});

const emit = defineEmits<{
  (event: "update:defaultModel", value: string): void;
  (event: "update:models", value: string[]): void;
  (event: "update:modelSpecs", value: AiProviderModelSpec[]): void;
}>();

const { t } = useI18n();
let pendingRenames = new Map<number, ProviderModelSpecRenameTracker>();

interface ModelRow {
  model: string;
  isDefault: boolean;
}

const rows = computed<ModelRow[]>(() => [
  { model: props.defaultModel, isDefault: true },
  ...props.models.map((model) => ({ model, isDefault: false })),
]);
const validationError = computed(() => validateProviderModels(props.defaultModel, props.models));
const visibleSpecs = computed(() => {
  const specs = new Set<AiProviderModelSpec>();
  rows.value.forEach((_, index) => {
    const spec = specForRow(index);
    if (spec) specs.add(spec);
  });
  return [...specs];
});
const specValidationError = computed(() => validateProviderModelSpecs(visibleSpecs.value));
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
  if (specValidationError.value) return specErrorMessage(specValidationError.value);
  return "";
});

function normalizeModelKey(value: string): string {
  return value.trim();
}

function specForKey(model: string): AiProviderModelSpec | undefined {
  const key = normalizeModelKey(model);
  if (!key) return undefined;
  return props.modelSpecs.find((spec) => normalizeModelKey(spec.id) === key);
}

function specForRow(index: number): AiProviderModelSpec | undefined {
  const row = rows.value[index];
  if (!row) return undefined;
  const placementId = pendingRenames.get(index)?.placementId;
  if (placementId) {
    const source = specForKey(placementId);
    if (source) return source;
  }
  return specForKey(row.model);
}

function specValue(index: number, field: ProviderModelSpecField): string {
  const value = specForRow(index)?.[field];
  return typeof value === "number" && Number.isFinite(value) ? String(value) : "";
}

function specErrorMessage(error: ProviderModelSpecValidationError): string {
  if (error.type === "invalidPositiveInteger") {
    const field = error.field === "contextWindow"
      ? t("settingsPage.ai.contextWindow")
      : t("settingsPage.ai.maxOutputTokens");
    return t("settingsPage.ai.modelSpecPositiveIntegerError", { field });
  }
  return t("settingsPage.ai.modelSpecOutputLessThanContextError");
}

function rowSpecError(index: number): ProviderModelSpecValidationError | null {
  const spec = specForRow(index);
  return spec ? validateProviderModelSpecs([spec]) : null;
}

function rowSpecErrorText(index: number): string {
  const error = rowSpecError(index);
  return error ? specErrorMessage(error) : "";
}

function isSpecFieldInvalid(index: number, field: ProviderModelSpecField): boolean {
  const error = rowSpecError(index);
  if (!error) return false;
  if (error.type === "invalidPositiveInteger") return error.field === field;
  return true;
}

function specFieldTitle(index: number, field: ProviderModelSpecField): string | undefined {
  if (!isSpecFieldInvalid(index, field)) return undefined;
  const error = rowSpecError(index);
  return error ? specErrorMessage(error) : undefined;
}

function parseSpecInput(value: string): number | undefined {
  const trimmed = value.trim();
  if (!trimmed) return undefined;
  const parsed = Number(trimmed);
  return Number.isFinite(parsed) ? parsed : Number.NaN;
}

function onSpecInput(index: number, field: ProviderModelSpecField, event: Event): void {
  if (!(event.target instanceof HTMLInputElement)) return;
  const row = rows.value[index];
  if (!row) return;
  const modelKey = normalizeModelKey(row.model);
  if (!modelKey) return;
  const currentSpec = specForRow(index);
  const specIndex = currentSpec ? props.modelSpecs.indexOf(currentSpec) : -1;
  const nextSpec: AiProviderModelSpec = currentSpec
    ? { ...currentSpec }
    : { id: pendingRenames.get(index)?.placementId ?? modelKey };
  const value = parseSpecInput(event.target.value);
  if (value === undefined) delete nextSpec[field];
  else nextSpec[field] = value;
  const nextSpecs = [...props.modelSpecs];
  if (nextSpec.contextWindow === undefined && nextSpec.maxOutputTokens === undefined) {
    if (specIndex >= 0) nextSpecs.splice(specIndex, 1);
  } else if (specIndex >= 0) {
    nextSpecs[specIndex] = nextSpec;
  } else {
    nextSpecs.push(nextSpec);
  }
  emit("update:modelSpecs", nextSpecs);
}

function storeTrackers(trackers: readonly (ProviderModelSpecRenameTracker | null)[]): void {
  pendingRenames = new Map();
  trackers.forEach((tracker, index) => {
    if (tracker) pendingRenames.set(index, tracker);
  });
}

function currentTrackers(rowCount: number): (ProviderModelSpecRenameTracker | null)[] {
  return Array.from({ length: rowCount }, (_, index) => pendingRenames.get(index) ?? null);
}

function reconcileRenamedSpecs(
  rowModels: readonly string[],
  specs: readonly AiProviderModelSpec[],
): { specs: AiProviderModelSpec[]; changed: boolean } {
  const resolution = resolveProviderModelSpecRenames(
    specs,
    currentTrackers(rowModels.length),
    rowModels,
  );
  storeTrackers(resolution.trackers);
  return { specs: resolution.specs, changed: resolution.changed };
}

function syncRenamedSpecs(
  rowIndex: number,
  previousModel: string,
  nextModel: string,
  nextRows: readonly string[],
): void {
  const tracker = pendingRenames.get(rowIndex) ?? null;
  const otherModels = nextRows.filter((_, index) => index !== rowIndex);
  const update = advanceProviderModelSpecRename(
    props.modelSpecs,
    tracker,
    previousModel,
    nextModel,
    otherModels,
  );
  if (update.tracker) pendingRenames.set(rowIndex, update.tracker);
  else pendingRenames.delete(rowIndex);
  const resolution = reconcileRenamedSpecs(nextRows, update.specs);
  if (update.changed || resolution.changed) emit("update:modelSpecs", resolution.specs);
}

function updateRow(index: number, value: string): void {
  if (index === 0) {
    const previous = props.defaultModel;
    const nextRows = [value, ...props.models];
    emit("update:defaultModel", value);
    syncRenamedSpecs(index, previous, value, nextRows);
    return;
  }
  const previous = props.models[index - 1] ?? "";
  const next = [...props.models];
  next[index - 1] = value;
  const nextRows = [props.defaultModel, ...next];
  emit("update:models", next);
  syncRenamedSpecs(index, previous, value, nextRows);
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
  const remapped = new Map<number, ProviderModelSpecRenameTracker>();
  for (const [oldIndex, tracker] of pendingRenames) {
    const newIndex = oldIndex === index ? 0 : oldIndex < index ? oldIndex + 1 : oldIndex;
    remapped.set(newIndex, tracker);
  }
  pendingRenames = remapped;
  emit("update:defaultModel", selected.model);
  emit("update:models", rest);
}

function removeRow(index: number): void {
  if (props.disabled || rows.value.length <= 1) return;
  const remainingRows = rows.value.filter((_, rowIndex) => rowIndex !== index);
  if (!remainingRows.length) return;
  const remainingModels = remainingRows.map((row) => row.model);
  const remainingKeys = new Set(remainingModels.map(normalizeModelKey).filter(Boolean));
  const remapped = new Map<number, ProviderModelSpecRenameTracker>();
  for (const [oldIndex, tracker] of pendingRenames) {
    if (oldIndex === index) continue;
    remapped.set(oldIndex < index ? oldIndex : oldIndex - 1, tracker);
  }
  pendingRenames = remapped;
  if (index === 0) {
    const next = remainingRows[0];
    emit("update:defaultModel", next.model);
    emit("update:models", remainingRows.slice(1).map((row) => row.model));
  } else {
    emit("update:models", props.models.filter((_, modelIndex) => modelIndex !== index - 1));
  }
  const pendingPlacementKeys = new Set(
    [...pendingRenames.values()].map((tracker) => normalizeModelKey(tracker.placementId)).filter(Boolean),
  );
  const preservedSpecs = props.modelSpecs.filter((spec) => {
    const key = normalizeModelKey(spec.id);
    return remainingKeys.has(key) || pendingPlacementKeys.has(key);
  });
  const resolution = reconcileRenamedSpecs(remainingModels, preservedSpecs);
  const nextPendingPlacements = new Set(
    [...pendingRenames.values()].map((tracker) => normalizeModelKey(tracker.placementId)).filter(Boolean),
  );
  const nextSpecs = resolution.specs.filter((spec) => {
    const key = normalizeModelKey(spec.id);
    return remainingKeys.has(key) || nextPendingPlacements.has(key);
  });
  const specsChanged = preservedSpecs.length !== props.modelSpecs.length
    || resolution.changed
    || nextSpecs.length !== preservedSpecs.length;
  if (specsChanged) emit("update:modelSpecs", nextSpecs);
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
    <p class="ai-model-list__hint">{{ t("settingsPage.ai.modelLimitsHint") }}</p>

    <div class="ai-model-rows">
      <div
        v-for="(row, index) in rows"
        :key="index"
        class="ai-model-row"
        :class="{ 'is-default': row.isDefault, 'is-invalid': validationError !== null || rowSpecError(index) !== null }"
      >
        <div class="ai-model-row__top">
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
            :aria-label="row.isDefault
              ? t('settingsPage.ai.defaultBadge')
              : `${t('settingsPage.ai.modelSetDefault')} ${t('settingsPage.ai.modelRowAria', { index: index + 1 })}`"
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
            :aria-label="`${t('settingsPage.ai.modelRemove')} ${t('settingsPage.ai.modelRowAria', { index: index + 1 })}`"
            :title="t('settingsPage.ai.modelRemove')"
            @click="removeRow(index)"
          >
            <svg viewBox="0 0 16 16" aria-hidden="true">
              <path d="M4 4.5 12 12.5M12 4.5 4 12.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
            </svg>
          </button>
        </div>
        <div class="ai-model-row__limits">
          <label class="ai-model-row__limit">
            <span class="ai-model-row__limit-label">{{ t("settingsPage.ai.contextWindow") }}</span>
            <input
              class="ai-input ai-model-row__limit-input"
              type="number"
              inputmode="numeric"
              min="1"
              :max="MAX_PROVIDER_MODEL_LIMIT"
              step="1"
              data-limit-field="contextWindow"
              :value="specValue(index, 'contextWindow')"
              :placeholder="t('settingsPage.ai.contextWindowPlaceholder')"
              :disabled="disabled"
              :aria-label="`${t('settingsPage.ai.contextWindow')} ${t('settingsPage.ai.modelRowAria', { index: index + 1 })}`"
              :aria-invalid="isSpecFieldInvalid(index, 'contextWindow') ? 'true' : undefined"
              :aria-describedby="isSpecFieldInvalid(index, 'contextWindow') ? `ai-model-row-error-${index}` : undefined"
              :title="specFieldTitle(index, 'contextWindow')"
              @input="onSpecInput(index, 'contextWindow', $event)"
            >
          </label>
          <label class="ai-model-row__limit">
            <span class="ai-model-row__limit-label">{{ t("settingsPage.ai.maxOutputTokens") }}</span>
            <input
              class="ai-input ai-model-row__limit-input"
              type="number"
              inputmode="numeric"
              min="1"
              :max="MAX_PROVIDER_MODEL_LIMIT"
              step="1"
              data-limit-field="maxOutputTokens"
              :value="specValue(index, 'maxOutputTokens')"
              :placeholder="t('settingsPage.ai.maxOutputTokensPlaceholder')"
              :disabled="disabled"
              :aria-label="`${t('settingsPage.ai.maxOutputTokens')} ${t('settingsPage.ai.modelRowAria', { index: index + 1 })}`"
              :aria-invalid="isSpecFieldInvalid(index, 'maxOutputTokens') ? 'true' : undefined"
              :aria-describedby="isSpecFieldInvalid(index, 'maxOutputTokens') ? `ai-model-row-error-${index}` : undefined"
              :title="specFieldTitle(index, 'maxOutputTokens')"
              @input="onSpecInput(index, 'maxOutputTokens', $event)"
            >
          </label>
        </div>
        <span v-if="rowSpecError(index)" :id="`ai-model-row-error-${index}`" class="sr-only">
          {{ rowSpecErrorText(index) }}
        </span>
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

.ai-model-list__hint {
  margin: -2px 0 0;
  color: var(--muted);
  font-size: 11px;
  line-height: 16px;
}

.ai-model-rows {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.ai-model-row {
  display: flex;
  flex-direction: column;
  gap: 8px;
  min-width: 0;
  padding: 8px 8px 8px 12px;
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

.ai-model-row__top {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto 28px;
  align-items: center;
  gap: 6px;
  min-width: 0;
}

.ai-model-row__input {
  min-width: 0;
  width: 100%;
}

.ai-model-row__limits {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px;
  min-width: 0;
  padding-right: 4px;
}

.ai-model-row__limit {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
}

.ai-model-row__limit-label {
  color: var(--muted);
  font-size: 10px;
  font-weight: 500;
  line-height: 14px;
}

.ai-model-row__limit-input {
  box-sizing: border-box;
  width: 100%;
  min-width: 0;
  height: 28px;
  padding: 0 8px;
  border: 0.5px solid var(--line-control);
  border-radius: 8px;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: 12px;
  line-height: 18px;
  font-variant-numeric: tabular-nums;
  outline: none;
}

.ai-model-row__limit-input:focus {
  border-color: var(--blue);
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--blue) 14%, transparent);
}

.ai-model-row__limit-input[aria-invalid="true"] {
  border-color: var(--red);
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
  .ai-model-row__top {
    grid-template-columns: minmax(0, 1fr) 28px;
  }

  .ai-model-row__input {
    grid-column: 1 / -1;
  }

  .ai-model-default-btn {
    justify-self: start;
  }

  .ai-model-row__limits {
    grid-template-columns: minmax(0, 1fr);
    padding-right: 0;
  }
}
</style>
