<script setup lang="ts">
import { computed, ref, watch } from "vue";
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
import SettingsFoldSection from "./SettingsFoldSection.vue";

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
const listOpen = ref(true);
const draggingIndex = ref<number | null>(null);
const dropTarget = ref<{ index: number; position: "before" | "after" } | null>(null);

interface ModelRow {
  model: string;
  isDefault: boolean;
}

const rows = computed<ModelRow[]>(() => [
  { model: props.defaultModel, isDefault: true },
  ...props.models.map((model) => ({ model, isDefault: false })),
]);
const expandedIndexes = ref(new Set<number>(
  rows.value.flatMap((row, index) => (row.model.trim() ? [] : [index])),
));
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

watch(() => rows.value.length, (length) => {
  const next = new Set([...expandedIndexes.value].filter((index) => index < length));
  if (next.size !== expandedIndexes.value.size) expandedIndexes.value = next;
});
watch(
  () => rows.value.map((row) => row.model),
  (models, previous = []) => {
    const next = new Set(expandedIndexes.value);
    let changed = false;
    models.forEach((model, index) => {
      const isNew = index >= previous.length;
      const wasNamed = !isNew && Boolean(previous[index]?.trim());
      if (!model.trim() && (isNew || wasNamed) && !next.has(index)) {
        next.add(index);
        changed = true;
      }
    });
    if (changed) expandedIndexes.value = next;
  },
);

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

function compactCapacity(value: number | undefined): string {
  if (value === undefined) return "";
  if (value >= 1_000_000) return `${Number((value / 1_000_000).toFixed(1))}M`;
  if (value >= 1_000) return `${Number((value / 1_000).toFixed(1))}K`;
  return String(value);
}

function rowMeta(index: number): string {
  const spec = specForRow(index);
  const values = [compactCapacity(spec?.contextWindow), compactCapacity(spec?.maxOutputTokens)]
    .filter(Boolean);
  return values.join(" / ");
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

function rowLabel(index: number): string {
  return t("settingsPage.ai.modelRowAria", { index: index + 1 });
}

function isExpanded(index: number): boolean {
  return expandedIndexes.value.has(index);
}

function toggleRow(index: number): void {
  const next = new Set(expandedIndexes.value);
  if (next.has(index)) next.delete(index);
  else next.add(index);
  expandedIndexes.value = next;
}

function remapIndexMap(oldCount: number, map: Map<number, number>): void {
  const nextExpanded = new Set<number>();
  for (const index of expandedIndexes.value) {
    if (index >= oldCount) continue;
    const mapped = map.get(index);
    if (mapped !== undefined) nextExpanded.add(mapped);
  }
  expandedIndexes.value = nextExpanded;

  const nextTrackers = new Map<number, ProviderModelSpecRenameTracker>();
  for (const [index, tracker] of pendingRenames) {
    if (index >= oldCount) continue;
    const mapped = map.get(index);
    if (mapped !== undefined) nextTrackers.set(mapped, tracker);
  }
  pendingRenames = nextTrackers;
}

function setDefault(index: number): void {
  if (index <= 0 || props.disabled) return;
  const selected = rows.value[index];
  if (!selected) return;
  const oldCount = rows.value.length;
  const rest = rows.value
    .filter((_, rowIndex) => rowIndex !== index)
    .map((row) => row.model);
  const map = new Map<number, number>();
  for (let oldIndex = 0; oldIndex < oldCount; oldIndex += 1) {
    map.set(oldIndex, oldIndex === index ? 0 : oldIndex < index ? oldIndex + 1 : oldIndex);
  }
  remapIndexMap(oldCount, map);
  emit("update:defaultModel", selected.model);
  emit("update:models", rest);
}

function removeRow(index: number): void {
  if (props.disabled || rows.value.length <= 1) return;
  const remainingRows = rows.value.filter((_, rowIndex) => rowIndex !== index);
  if (!remainingRows.length) return;
  const oldCount = rows.value.length;
  const remainingModels = remainingRows.map((row) => row.model);
  const remainingKeys = new Set(remainingModels.map(normalizeModelKey).filter(Boolean));
  const map = new Map<number, number>();
  for (let oldIndex = 0; oldIndex < oldCount; oldIndex += 1) {
    if (oldIndex === index) continue;
    map.set(oldIndex, oldIndex < index ? oldIndex : oldIndex - 1);
  }
  remapIndexMap(oldCount, map);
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
  const nextIndex = rows.value.length;
  expandedIndexes.value = new Set([...expandedIndexes.value, nextIndex]);
  emit("update:models", [...props.models, ""]);
}

function canDrag(index: number): boolean {
  return !props.disabled && index > 0 && !isExpanded(index);
}

function dragPosition(event: DragEvent, target: EventTarget | null): "before" | "after" {
  if (target instanceof HTMLElement) {
    const rect = target.getBoundingClientRect();
    if (event.clientY < rect.top + rect.height / 2) return "before";
  }
  return "after";
}

function onDragStart(index: number, event: DragEvent): void {
  if (!canDrag(index)) return;
  draggingIndex.value = index;
  dropTarget.value = null;
  if (event.dataTransfer) {
    event.dataTransfer.effectAllowed = "move";
    event.dataTransfer.setData("text/plain", String(index));
  }
}

function onDragOver(index: number, event: DragEvent): void {
  if (draggingIndex.value === null || draggingIndex.value === index || index <= 0 || props.disabled) return;
  event.preventDefault();
  if (event.dataTransfer) event.dataTransfer.dropEffect = "move";
  dropTarget.value = { index, position: dragPosition(event, event.currentTarget) };
}

function onDragLeave(index: number, event: DragEvent): void {
  const current = event.currentTarget;
  if (current instanceof HTMLElement && event.relatedTarget instanceof Node && current.contains(event.relatedTarget)) return;
  if (dropTarget.value?.index === index) dropTarget.value = null;
}

function clearDrag(): void {
  draggingIndex.value = null;
  dropTarget.value = null;
}

function onDrop(index: number, event: DragEvent): void {
  const from = draggingIndex.value;
  if (from === null || from <= 0 || index <= 0 || from === index || props.disabled) {
    clearDrag();
    return;
  }
  event.preventDefault();
  const position = dropTarget.value?.index === index
    ? dropTarget.value.position
    : dragPosition(event, event.currentTarget);
  const oldCount = rows.value.length;
  const entries = props.models.map((model, modelIndex) => ({
    model,
    oldIndex: modelIndex + 1,
  }));
  const fromPosition = from - 1;
  const targetPosition = index - 1;
  const [moved] = entries.splice(fromPosition, 1);
  let insertPosition = targetPosition + (position === "after" ? 1 : 0);
  if (insertPosition > fromPosition) insertPosition -= 1;
  entries.splice(insertPosition, 0, moved);
  const map = new Map<number, number>([[0, 0]]);
  entries.forEach((entry, entryIndex) => {
    map.set(entry.oldIndex, entryIndex + 1);
  });
  remapIndexMap(oldCount, map);
  clearDrag();
  if (entries.every((entry, entryIndex) => entry.model === props.models[entryIndex])) return;
  emit("update:models", entries.map((entry) => entry.model));
}

function moveRowByKeyboard(index: number, delta: -1 | 1): void {
  if (!canDrag(index)) return;
  const target = index + delta;
  if (target <= 0 || target >= rows.value.length) return;
  const entries = props.models.map((model, modelIndex) => ({
    model,
    oldIndex: modelIndex + 1,
  }));
  const [moved] = entries.splice(index - 1, 1);
  entries.splice(target - 1, 0, moved);
  const map = new Map<number, number>([[0, 0]]);
  entries.forEach((entry, entryIndex) => {
    map.set(entry.oldIndex, entryIndex + 1);
  });
  remapIndexMap(rows.value.length, map);
  emit("update:models", entries.map((entry) => entry.model));
}
</script>

<template>
  <SettingsFoldSection
    class="ai-model-list"
    :title="t('settingsPage.ai.modelListTitle')"
    :open="listOpen"
    @toggle="listOpen = $event"
  >
    <template #status>
      <span
        class="ai-model-list__count"
        :class="{ 'is-limit': rows.length >= MAX_PROVIDER_MODELS }"
      >{{ rows.length }} / {{ MAX_PROVIDER_MODELS }}</span>
    </template>
    <template v-if="$slots.actions" #actions>
      <slot name="actions" />
    </template>

    <div class="ai-model-rows" role="list">
      <div
        v-for="(row, index) in rows"
        :key="index"
        class="ai-model-row"
        :class="{
          'is-default': row.isDefault,
          'is-invalid': validationError !== null || rowSpecError(index) !== null,
          'is-dragging': draggingIndex === index,
          'is-drop-before': dropTarget?.index === index && dropTarget.position === 'before',
          'is-drop-after': dropTarget?.index === index && dropTarget.position === 'after',
        }"
        :data-expanded="isExpanded(index) ? 'true' : 'false'"
        :data-model-index="index"
        :draggable="canDrag(index) ? 'true' : undefined"
        :tabindex="canDrag(index) ? 0 : undefined"
        :aria-label="canDrag(index) ? t('settingsPage.ai.modelReorderAria', { index: index + 1 }) : undefined"
        role="listitem"
        @dragstart="onDragStart(index, $event)"
        @dragend="clearDrag"
        @dragover="onDragOver(index, $event)"
        @dragleave="onDragLeave(index, $event)"
        @drop="onDrop(index, $event)"
        @keydown.self.up.prevent="moveRowByKeyboard(index, -1)"
        @keydown.self.down.prevent="moveRowByKeyboard(index, 1)"
      >
        <span v-if="canDrag(index) || draggingIndex === index" class="ai-model-row__grip" aria-hidden="true">
          <svg viewBox="0 0 12 16">
            <circle cx="3" cy="3" r="1.2" /><circle cx="9" cy="3" r="1.2" />
            <circle cx="3" cy="8" r="1.2" /><circle cx="9" cy="8" r="1.2" />
            <circle cx="3" cy="13" r="1.2" /><circle cx="9" cy="13" r="1.2" />
          </svg>
        </span>

        <div class="ai-model-row__top">
          <input
            v-if="isExpanded(index)"
            class="ai-input ai-model-row__input"
            type="text"
            spellcheck="false"
            :value="row.model"
            :placeholder="placeholder || t('settingsPage.ai.modelPlaceholder')"
            :aria-label="t('settingsPage.ai.modelRowAria', { index: index + 1 })"
            :aria-invalid="validationError !== null ? 'true' : undefined"
            :disabled="disabled"
            @input="onRowInput(index, $event)"
          >
          <div
            v-else
            class="ai-model-row__summary"
            @click="toggleRow(index)"
          >
            <span
              class="ai-model-row__summary-id"
              :data-unnamed="row.model.trim() ? undefined : 'true'"
            >{{ row.model.trim() || t("settingsPage.ai.modelPlaceholder") }}</span>
            <span v-if="row.isDefault" class="ai-model-row__summary-tag">{{ t("settingsPage.ai.defaultBadge") }}</span>
            <span v-if="rowMeta(index)" class="ai-model-row__summary-meta">{{ rowMeta(index) }}</span>
          </div>

          <button
            type="button"
            class="ai-model-row__icon-btn ai-model-row__toggle"
            :aria-label="`${t('settingsPage.ai.modelAdvanced')} ${rowLabel(index)}`"
            :aria-expanded="isExpanded(index) ? 'true' : 'false'"
            :title="t('settingsPage.ai.modelAdvanced')"
            @click="toggleRow(index)"
          >
            <svg
              class="ai-model-row__chevron"
              :class="{ 'is-open': isExpanded(index) }"
              viewBox="0 0 16 16"
              aria-hidden="true"
            >
              <path d="m6 3.5 4.5 4.5L6 12.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          </button>
          <button
            type="button"
            class="ai-model-row__icon-btn ai-model-remove-btn"
            :disabled="disabled || rows.length <= 1"
            :aria-label="`${t('settingsPage.ai.modelRemove')} ${rowLabel(index)}`"
            :title="t('settingsPage.ai.modelRemove')"
            @click="removeRow(index)"
          >
            <svg viewBox="0 0 16 16" aria-hidden="true">
              <path d="M3.5 5h9M6 5V3.8h4V5m-5.2 0 .5 7.2h5.4l.5-7.2M6.7 7.2v3.2m2.6-3.2v3.2" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          </button>
        </div>

        <div v-if="isExpanded(index)" class="ai-model-row__details">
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
                :aria-label="`${t('settingsPage.ai.contextWindow')} ${rowLabel(index)}`"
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
                :aria-label="`${t('settingsPage.ai.maxOutputTokens')} ${rowLabel(index)}`"
                :aria-invalid="isSpecFieldInvalid(index, 'maxOutputTokens') ? 'true' : undefined"
                :aria-describedby="isSpecFieldInvalid(index, 'maxOutputTokens') ? `ai-model-row-error-${index}` : undefined"
                :title="specFieldTitle(index, 'maxOutputTokens')"
                @input="onSpecInput(index, 'maxOutputTokens', $event)"
              >
            </label>
          </div>

          <div class="ai-model-row__default-row">
            <button
              type="button"
              class="ai-model-default-btn"
              :class="{ 'is-active': row.isDefault }"
              :disabled="disabled || row.isDefault"
              :aria-label="row.isDefault
                ? t('settingsPage.ai.defaultBadge')
                : `${t('settingsPage.ai.modelSetDefault')} ${rowLabel(index)}`"
              :title="row.isDefault ? t('settingsPage.ai.defaultBadge') : t('settingsPage.ai.modelSetDefault')"
              @click="setDefault(index)"
            >
              <svg v-if="row.isDefault" viewBox="0 0 16 16" aria-hidden="true">
                <path d="m3.5 8.2 2.9 2.9 6.1-6.2" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
              </svg>
              <span>{{ row.isDefault ? t("settingsPage.ai.defaultBadge") : t("settingsPage.ai.modelSetDefault") }}</span>
            </button>
          </div>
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
  </SettingsFoldSection>
</template>

<style scoped>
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
  gap: 12px;
}

.ai-model-row {
  position: relative;
  display: flex;
  flex-direction: column;
  gap: 0;
  min-width: 0;
  padding: 6px 6px 6px 12px;
  border: 0.5px solid var(--line-control);
  border-radius: 12px;
  background: var(--paper);
  transition: border-color 120ms ease, background-color 120ms ease, opacity 120ms ease;
}

.ai-model-row.is-invalid {
  border-color: color-mix(in srgb, var(--red) 72%, var(--line-control));
}

.ai-model-row:focus-visible {
  outline: none;
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--blue) 36%, transparent);
}

.ai-model-row[draggable="true"] {
  cursor: grab;
}

.ai-model-row.is-dragging {
  opacity: 0.5;
}

.ai-model-row.is-drop-before::before,
.ai-model-row.is-drop-after::after {
  content: "";
  position: absolute;
  z-index: 2;
  left: 8px;
  right: 8px;
  height: 2px;
  border-radius: 999px;
  background: var(--blue);
  pointer-events: none;
}

.ai-model-row.is-drop-before::before {
  top: -7px;
}

.ai-model-row.is-drop-after::after {
  bottom: -7px;
}

.ai-model-row__grip {
  position: absolute;
  top: 50%;
  left: 7px;
  display: inline-flex;
  color: var(--faint);
  opacity: 0;
  pointer-events: none;
  transform: translateY(-50%);
}

.ai-model-row__grip svg {
  width: 8px;
  height: 13px;
  fill: currentColor;
}

.ai-model-row[draggable="true"]:hover .ai-model-row__grip,
.ai-model-row.is-dragging .ai-model-row__grip {
  opacity: 1;
}

.ai-model-row__top {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 28px 28px;
  align-items: center;
  gap: 6px;
  min-width: 0;
}

.ai-model-row__summary {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  min-height: 32px;
  padding-left: 10px;
  cursor: pointer;
}

.ai-model-row__summary-id,
.ai-model-row__summary-meta {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.ai-model-row__summary-id {
  flex: 0 1 auto;
  color: var(--ink);
  font-size: 14px;
  line-height: 22px;
}

.ai-model-row__summary-id[data-unnamed="true"] {
  color: var(--faint);
}

.ai-model-row__summary-tag {
  flex: none;
  padding: 1px 6px;
  border: 0.5px solid var(--line-control);
  border-radius: 6px;
  color: var(--muted);
  font-size: 11px;
  line-height: 16px;
}

.ai-model-row__summary-meta {
  flex: 1 1 auto;
  color: var(--faint);
  font-size: 11px;
  line-height: 16px;
  font-variant-numeric: tabular-nums;
  text-align: right;
}

.ai-model-row__toggle {
  scroll-margin-bottom: 84px;
}

.ai-model-row__icon-btn {
  box-sizing: border-box;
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

.ai-model-row__icon-btn svg {
  width: 14px;
  height: 14px;
}

.ai-model-row__icon-btn:hover:not(:disabled) {
  background: var(--surface-hover);
  color: var(--ink);
}

.ai-model-row__remove-btn:hover:not(:disabled) {
  background: var(--red-soft);
  color: var(--red);
}

.ai-model-row__icon-btn:disabled {
  cursor: default;
  opacity: 0.35;
}

.ai-model-row__chevron {
  transition: transform 150ms ease;
}

.ai-model-row__chevron.is-open {
  transform: rotate(90deg);
}

.ai-model-row__details {
  display: flex;
  flex-direction: column;
  gap: 10px;
  min-width: 0;
  padding: 10px 0 6px 10px;
}

.ai-model-row__limits {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px;
  min-width: 0;
}

.ai-model-row__limit {
  display: flex;
  flex-direction: column;
  gap: 6px;
  min-width: 0;
}

.ai-model-row__limit-label {
  color: var(--muted);
  font-size: 12px;
  font-weight: 500;
  line-height: 18px;
}

html:not(.onboarding-window-mode) .settings-panel .ai-provider-editor input.ai-input.ai-model-row__input,
html:not(.onboarding-window-mode) .settings-panel .ai-provider-editor input.ai-input.ai-model-row__limit-input {
  box-sizing: border-box;
  width: 100%;
  height: 32px;
  min-height: 32px;
  padding: 0 10px;
  border: 0.5px solid var(--line-control);
  border-radius: 10px;
  background: var(--input-bg);
  color: var(--ink);
  font: inherit;
  font-size: 13px;
  line-height: 20px;
  font-variant-numeric: tabular-nums;
  outline: none;
  box-shadow: none;
}

html:not(.onboarding-window-mode) .settings-panel .ai-provider-editor input.ai-input.ai-model-row__input {
  padding-left: 10px;
}

html:not(.onboarding-window-mode) .settings-panel .ai-provider-editor input.ai-input.ai-model-row__input:focus,
html:not(.onboarding-window-mode) .settings-panel .ai-provider-editor input.ai-input.ai-model-row__limit-input:focus {
  border-color: var(--blue);
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--blue) 18%, transparent);
}

html:not(.onboarding-window-mode) .settings-panel .ai-provider-editor input.ai-input.ai-model-row__input[aria-invalid="true"],
html:not(.onboarding-window-mode) .settings-panel .ai-provider-editor input.ai-input.ai-model-row__limit-input[aria-invalid="true"] {
  border-color: var(--red);
}

html:not(.onboarding-window-mode) .settings-panel .ai-provider-editor input.ai-input.ai-model-row__input::placeholder,
html:not(.onboarding-window-mode) .settings-panel .ai-provider-editor input.ai-input.ai-model-row__limit-input::placeholder {
  color: var(--placeholder);
}

.ai-model-row__default-row {
  display: flex;
  align-items: center;
  min-height: 24px;
}

.ai-model-default-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 4px;
  height: 26px;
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

.ai-model-row__icon-btn:focus-visible,
.ai-model-default-btn:focus-visible,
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
  gap: 6px;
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

@media (max-width: 520px) {
  .ai-model-row__summary-meta {
    display: none;
  }

  .ai-model-row__limits {
    grid-template-columns: minmax(0, 1fr);
  }
}

@media (prefers-reduced-motion: reduce) {
  .ai-model-row,
  .ai-model-row__chevron,
  .ai-model-row__icon-btn,
  .ai-model-default-btn,
  .ai-model-add-btn {
    transition: none;
  }
}
</style>
