<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { errorMessage } from "../../domain";
import type { ProviderType } from "../../domain/providers";
import {
  MAX_PROVIDER_MODEL_LIMIT,
  MAX_PROVIDER_MODELS,
  normalizeProviderModelSpecs,
} from "../../composables/useProviderForm";
import { discoverModelsApi } from "../../services/aiproviders";
import type {
  AiDiscoveredModel,
  AiModelDiscoveryInput,
  AiProviderModelSpec,
} from "../../types/api";
import AppModal from "../ui/AppModal.vue";

const props = withDefaults(defineProps<{
  providerId?: string;
  providerType: ProviderType;
  baseUrl: string;
  apiKey: string;
  configured?: boolean;
  stagedClear?: boolean;
  defaultModel: string;
  models?: string[];
  modelSpecs?: AiProviderModelSpec[];
  disabled?: boolean;
  resetKey?: number;
}>(), {
  providerId: "",
  configured: false,
  stagedClear: false,
  models: () => [],
  modelSpecs: () => [],
  disabled: false,
  resetKey: 0,
});

const emit = defineEmits<{
  (event: "apply", payload: {
    defaultModel: string;
    models: string[];
    modelSpecs: AiProviderModelSpec[];
  }): void;
}>();

type DiscoveryStatus = "idle" | "loading" | "success" | "empty" | "error";

const { t } = useI18n();
const status = ref<DiscoveryStatus>("idle");
const modalOpen = ref(false);
const candidates = ref<AiDiscoveredModel[]>([]);
const selectedIds = ref<string[]>([]);
const query = ref("");
const total = ref(0);
const truncated = ref(false);
const errorText = ref("");
let requestSequence = 0;

function normalizeModelNames(values: readonly (string | undefined)[]): string[] {
  const models: string[] = [];
  for (const value of values) {
    const model = (value ?? "").trim();
    if (!model || models.includes(model)) continue;
    models.push(model);
  }
  return models;
}

function normalizeCandidates(models: readonly AiDiscoveredModel[] | undefined): AiDiscoveredModel[] {
  const byId = new Map<string, AiDiscoveredModel>();
  for (const model of models ?? []) {
    const id = typeof model?.id === "string" ? model.id.trim() : "";
    if (!id || byId.has(id)) continue;
    const normalized: AiDiscoveredModel = { id };
    const name = typeof model.name === "string" ? model.name.trim() : "";
    if (name) normalized.name = name;
    if (typeof model.contextWindow === "number" && Number.isFinite(model.contextWindow)) {
      normalized.contextWindow = model.contextWindow;
    }
    if (typeof model.maxOutputTokens === "number" && Number.isFinite(model.maxOutputTokens)) {
      normalized.maxOutputTokens = model.maxOutputTokens;
    }
    if (typeof model.kind === "string" && model.kind.trim()) normalized.kind = model.kind.trim();
    byId.set(id, normalized);
  }
  return [...byId.values()];
}

function positiveLimit(value: number | undefined): number | undefined {
  return typeof value === "number"
    && Number.isSafeInteger(value)
    && value > 0
    && value <= MAX_PROVIDER_MODEL_LIMIT
    ? value
    : undefined;
}

function mergeModelSpec(
  id: string,
  existing: AiProviderModelSpec | undefined,
  discovered: AiDiscoveredModel | undefined,
): AiProviderModelSpec | null {
  const discoveredContext = positiveLimit(discovered?.contextWindow);
  const discoveredMaxOutput = positiveLimit(discovered?.maxOutputTokens);
  const contextWindow = discoveredContext ?? positiveLimit(existing?.contextWindow);
  let maxOutputTokens = positiveLimit(existing?.maxOutputTokens);
  if (discoveredMaxOutput !== undefined && (contextWindow === undefined || discoveredMaxOutput < contextWindow)) {
    maxOutputTokens = discoveredMaxOutput;
  }
  if (contextWindow !== undefined && maxOutputTokens !== undefined && maxOutputTokens >= contextWindow) {
    maxOutputTokens = undefined;
  }
  if (contextWindow === undefined && maxOutputTokens === undefined) return null;
  const spec: AiProviderModelSpec = { id };
  if (contextWindow !== undefined) spec.contextWindow = contextWindow;
  if (maxOutputTokens !== undefined) spec.maxOutputTokens = maxOutputTokens;
  return spec;
}

function mergeSelectedModelSpecs(orderedModels: readonly string[]): AiProviderModelSpec[] {
  const existingSpecs = new Map(
    normalizeProviderModelSpecs(props.modelSpecs).map((spec) => [spec.id, spec]),
  );
  const candidatesById = new Map(candidates.value.map((model) => [model.id, model]));
  const merged: AiProviderModelSpec[] = [];
  for (const id of orderedModels) {
    const spec = mergeModelSpec(id, existingSpecs.get(id), candidatesById.get(id));
    if (!spec) continue;
    merged.push(spec);
  }
  return normalizeProviderModelSpecs(merged, orderedModels);
}

const currentModels = computed(() => normalizeModelNames([props.defaultModel, ...(props.models ?? [])]));
const candidateIds = computed(() => new Set(candidates.value.map((model) => model.id)));
const preservedModels = computed(() => currentModels.value.filter((model) => !candidateIds.value.has(model)));
const selectedSet = computed(() => new Set(selectedIds.value));
const selectedCount = computed(() => preservedModels.value.length + selectedIds.value.length);
const filteredCandidates = computed(() => {
  const term = query.value.trim().toLocaleLowerCase();
  if (!term) return candidates.value;
  return candidates.value.filter((model) => (
    model.id.toLocaleLowerCase().includes(term)
    || (model.name ?? "").toLocaleLowerCase().includes(term)
  ));
});
const allFilteredSelected = computed(() => (
  filteredCandidates.value.length > 0
  && filteredCandidates.value.every((model) => selectedSet.value.has(model.id))
));
const hasSavedCredential = computed(() => Boolean(
  props.providerId.trim() && props.configured && !props.stagedClear,
));
const hasCredential = computed(() => Boolean(props.apiKey.trim()) || hasSavedCredential.value);
const isBusy = computed(() => status.value === "loading");
const canFetch = computed(() => (
  !props.disabled
  && !isBusy.value
  && Boolean(props.baseUrl.trim())
  && hasCredential.value
));
const remainingSlots = computed(() => Math.max(0, MAX_PROVIDER_MODELS - selectedCount.value));
const atModelLimit = computed(() => selectedCount.value >= MAX_PROVIDER_MODELS);
const canToggleVisible = computed(() => {
  if (props.disabled || !filteredCandidates.value.length) return false;
  if (allFilteredSelected.value) return true;
  return remainingSlots.value > 0
    && filteredCandidates.value.some((model) => !selectedSet.value.has(model.id));
});
const showTruncated = computed(() => truncated.value || total.value > candidates.value.length);
const totalCount = computed(() => Math.max(total.value, candidates.value.length));
const fetchHint = computed(() => {
  if (props.disabled) return "";
  if (!props.baseUrl.trim()) return t("settingsPage.ai.discoverModelsNeedBaseUrl");
  if (!hasCredential.value) return t("settingsPage.ai.discoverModelsNeedKey");
  if (isBusy.value) return t("settingsPage.ai.discoverModelsLoading");
  return t("settingsPage.ai.discoverModelsHint");
});
const applyDisabled = computed(() => (
  props.disabled
  || selectedCount.value <= 0
  || selectedCount.value > MAX_PROVIDER_MODELS
));

function resetDiscovery(): void {
  requestSequence += 1;
  status.value = "idle";
  modalOpen.value = false;
  candidates.value = [];
  selectedIds.value = [];
  query.value = "";
  total.value = 0;
  truncated.value = false;
  errorText.value = "";
}

function initializeSelection(nextCandidates: AiDiscoveredModel[]): void {
  const existing = currentModels.value;
  const existingSet = new Set(existing);
  const nextCandidateIds = new Set(nextCandidates.map((model) => model.id));
  const preserved = existing.filter((model) => !nextCandidateIds.has(model));
  const room = Math.max(0, MAX_PROVIDER_MODELS - preserved.length);
  if (existing.length === 0) {
    selectedIds.value = nextCandidates.slice(0, room).map((model) => model.id);
    return;
  }
  selectedIds.value = nextCandidates
    .filter((model) => existingSet.has(model.id))
    .slice(0, room)
    .map((model) => model.id);
}

async function fetchModels(): Promise<void> {
  if (!canFetch.value) return;
  const sequence = requestSequence + 1;
  requestSequence = sequence;
  modalOpen.value = true;
  status.value = "loading";
  candidates.value = [];
  selectedIds.value = [];
  query.value = "";
  total.value = 0;
  truncated.value = false;
  errorText.value = "";

  const input: AiModelDiscoveryInput = {
    providerType: props.providerType,
    baseUrl: props.baseUrl.trim(),
  };
  if (props.providerId.trim()) input.providerId = props.providerId.trim();
  if (props.apiKey.trim()) input.apiKey = props.apiKey.trim();

  try {
    const response = await discoverModelsApi(input);
    if (sequence !== requestSequence) return;
    const nextCandidates = normalizeCandidates(response?.models);
    const responseTotal = Number(response?.total);
    candidates.value = nextCandidates;
    total.value = Number.isFinite(responseTotal) && responseTotal > nextCandidates.length
      ? Math.floor(responseTotal)
      : nextCandidates.length;
    truncated.value = Boolean(response?.truncated) || total.value > nextCandidates.length;
    initializeSelection(nextCandidates);
    status.value = nextCandidates.length ? "success" : "empty";
  } catch (error) {
    if (sequence !== requestSequence) return;
    status.value = "error";
    errorText.value = errorMessage(error) || t("common.unknownError");
  }
}

function closePicker(): void {
  resetDiscovery();
}

function onCandidateChange(id: string, event: Event): void {
  if (!(event.target instanceof HTMLInputElement)) return;
  if (props.disabled) return;
  if (event.target.checked) {
    if (selectedSet.value.has(id) || selectedCount.value >= MAX_PROVIDER_MODELS) return;
    selectedIds.value = [...selectedIds.value, id];
    return;
  }
  selectedIds.value = selectedIds.value.filter((model) => model !== id);
}

function toggleVisibleSelection(): void {
  if (!canToggleVisible.value) return;
  const visibleIds = filteredCandidates.value.map((model) => model.id);
  if (allFilteredSelected.value) {
    const visible = new Set(visibleIds);
    selectedIds.value = selectedIds.value.filter((id) => !visible.has(id));
    return;
  }
  const additions = visibleIds
    .filter((id) => !selectedSet.value.has(id))
    .slice(0, remainingSlots.value);
  if (additions.length) selectedIds.value = [...selectedIds.value, ...additions];
}

function applySelection(): void {
  if (applyDisabled.value) return;
  const selectedDiscovered = candidates.value
    .filter((model) => selectedSet.value.has(model.id))
    .map((model) => model.id);
  const selectedAll = new Set([...preservedModels.value, ...selectedDiscovered]);
  const ordered = normalizeModelNames([
    ...currentModels.value.filter((model) => selectedAll.has(model)),
    ...selectedDiscovered,
  ]);
  if (!ordered.length) return;
  const existingDefault = props.defaultModel.trim();
  const defaultModel = existingDefault && ordered.includes(existingDefault) ? existingDefault : ordered[0];
  const models = ordered.filter((model) => model !== defaultModel);
  const modelSpecs = mergeSelectedModelSpecs(ordered);
  emit("apply", { defaultModel, models, modelSpecs });
  resetDiscovery();
}

watch(
  () => [
    props.providerId,
    props.providerType,
    props.baseUrl,
    props.apiKey,
    props.configured,
    props.stagedClear,
    props.resetKey,
  ],
  () => resetDiscovery(),
);

onBeforeUnmount(() => {
  requestSequence += 1;
});
</script>

<template>
  <div class="provider-model-discovery">
    <button
      type="button"
      class="provider-model-discovery__trigger"
      data-action="discover-models"
      :disabled="!canFetch"
      :aria-busy="isBusy ? 'true' : 'false'"
      :title="fetchHint || undefined"
      @click="fetchModels"
    >
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <path d="M13 8a5 5 0 1 1-1.5-3.55M13 3.2v2.9h-2.9" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
      </svg>
      <span>{{ isBusy ? t("settingsPage.ai.discoverModelsLoading") : t("settingsPage.ai.discoverModels") }}</span>
    </button>

    <AppModal
      :open="modalOpen"
      :title="t('settingsPage.ai.discoverModelsTitle')"
      width="min(520px, 100%)"
      dialog-class="provider-model-discovery__dialog"
      @close="closePicker"
    >
      <div class="provider-model-discovery__modal-body">
        <p class="provider-model-discovery__description">{{ t("settingsPage.ai.discoverModelsDescription") }}</p>

        <p v-if="status === 'loading'" class="provider-model-discovery__state" role="status">
          {{ t("settingsPage.ai.discoverModelsLoading") }}
        </p>
        <p v-else-if="status === 'error'" class="provider-model-discovery__error" role="alert">
          {{ t("settingsPage.ai.discoverModelsFailed", { error: errorText }) }}
        </p>
        <p v-else-if="status === 'empty'" class="provider-model-discovery__state" role="status">
          {{ t("settingsPage.ai.discoverModelsEmpty") }}
        </p>

        <template v-else-if="status === 'success'">
          <p v-if="showTruncated" class="provider-model-discovery__notice" role="status">
            {{ t("settingsPage.ai.discoverModelsTruncated", { total: totalCount, max: MAX_PROVIDER_MODELS }) }}
          </p>

          <div class="provider-model-discovery__toolbar">
            <input
              v-model="query"
              class="provider-model-discovery__search"
              type="search"
              spellcheck="false"
              :placeholder="t('settingsPage.ai.discoverModelsSearchPlaceholder')"
              :aria-label="t('settingsPage.ai.discoverModelsSearchPlaceholder')"
              :disabled="disabled"
              @keydown.enter.prevent
            >
            <button
              type="button"
              class="provider-model-discovery__text-btn"
              :data-action="allFilteredSelected ? 'clear-all' : 'select-all'"
              :disabled="!canToggleVisible"
              @click="toggleVisibleSelection"
            >{{ allFilteredSelected ? t("settingsPage.ai.discoverModelsClearAll") : t("settingsPage.ai.discoverModelsSelectAll") }}</button>
          </div>

          <div class="provider-model-discovery__meta">
            <span>{{ t("settingsPage.ai.discoverModelsTotal", { count: totalCount }) }}</span>
            <span>{{ t("settingsPage.ai.discoverModelsSelected", { selected: selectedCount, max: MAX_PROVIDER_MODELS }) }}</span>
          </div>

          <div v-if="preservedModels.length" class="provider-model-discovery__preserved">
            <span class="provider-model-discovery__preserved-label">{{ t("settingsPage.ai.discoverModelsPreserved") }}</span>
            <span
              v-for="model in preservedModels"
              :key="model"
              class="provider-model-discovery__preserved-chip"
            >{{ model }}</span>
          </div>

          <p v-if="!filteredCandidates.length" class="provider-model-discovery__state is-centered" role="status">
            {{ t("settingsPage.ai.discoverModelsNoMatches") }}
          </p>
          <ul v-else class="provider-model-discovery__candidates">
            <li
              v-for="model in filteredCandidates"
              :key="model.id"
              class="ai-model-candidate"
              :class="{ 'is-selected': selectedSet.has(model.id) }"
              :data-model-id="model.id"
            >
              <label class="ai-model-candidate__label">
                <input
                  type="checkbox"
                  :checked="selectedSet.has(model.id)"
                  :disabled="disabled || (atModelLimit && !selectedSet.has(model.id))"
                  @change="onCandidateChange(model.id, $event)"
                >
                <span class="ai-model-candidate__text">
                  <span class="ai-model-candidate__id">{{ model.id }}</span>
                  <span v-if="model.name && model.name !== model.id" class="ai-model-candidate__name">{{ model.name }}</span>
                </span>
              </label>
            </li>
          </ul>

          <p v-if="atModelLimit" class="provider-model-discovery__notice" role="status">
            {{ t("settingsPage.ai.discoverModelsLimitReached", { max: MAX_PROVIDER_MODELS }) }}
          </p>
        </template>
      </div>

      <template #footer>
        <button
          type="button"
          class="provider-model-discovery__button"
          data-action="close-discovery"
          @click="closePicker"
        >{{ status === "success" ? t("settingsPage.ai.discoverModelsCancel") : t("common.close") }}</button>
        <button
          v-if="status === 'success'"
          type="button"
          class="provider-model-discovery__button is-primary"
          data-action="apply-models"
          :disabled="applyDisabled"
          :title="selectedCount <= 0 ? t('settingsPage.ai.discoverModelsKeepOne') : undefined"
          @click="applySelection"
        >{{ t("settingsPage.ai.discoverModelsApply", { count: selectedCount }) }}</button>
      </template>
    </AppModal>
  </div>
</template>

<style scoped>
.provider-model-discovery {
  display: inline-flex;
  min-width: 0;
}

.provider-model-discovery__trigger,
.provider-model-discovery__button {
  box-sizing: border-box;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  height: 28px;
  padding: 0 10px;
  border: 0.5px solid var(--line-control);
  border-radius: 8px;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: 12px;
  line-height: 18px;
  white-space: nowrap;
  cursor: pointer;
  transition: background-color 120ms ease, border-color 120ms ease, opacity 120ms ease;
}

.provider-model-discovery__trigger svg {
  width: 13px;
  height: 13px;
  flex: none;
}

.provider-model-discovery__button {
  height: 32px;
  padding: 0 12px;
  border-radius: 9px;
  font-size: 12.5px;
}

.provider-model-discovery__trigger:hover:not(:disabled),
.provider-model-discovery__button:hover:not(:disabled) {
  border-color: var(--line-strong);
  background: var(--surface-hover);
}

.provider-model-discovery__button.is-primary {
  border-color: transparent;
  background: var(--blue);
  color: var(--paper);
}

.provider-model-discovery__button.is-primary:hover:not(:disabled) {
  background: color-mix(in srgb, var(--blue) 84%, var(--ink));
}

.provider-model-discovery__trigger:disabled,
.provider-model-discovery__button:disabled,
.provider-model-discovery__text-btn:disabled {
  cursor: default;
  opacity: 0.4;
}

.provider-model-discovery__trigger:focus-visible,
.provider-model-discovery__button:focus-visible,
.provider-model-discovery__text-btn:focus-visible,
.provider-model-discovery__search:focus {
  outline: none;
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--blue) 34%, transparent);
}

.provider-model-discovery__modal-body {
  display: flex;
  flex-direction: column;
  gap: 10px;
  min-width: 0;
}

.provider-model-discovery__description,
.provider-model-discovery__state,
.provider-model-discovery__error,
.provider-model-discovery__notice {
  margin: 0;
  font-size: 12px;
  line-height: 18px;
}

.provider-model-discovery__description,
.provider-model-discovery__state,
.provider-model-discovery__notice {
  color: var(--muted);
}

.provider-model-discovery__other-note {
  color: var(--muted);
}

.provider-model-discovery__error {
  color: var(--red);
}

.provider-model-discovery__state.is-centered {
  padding: 24px 0;
  text-align: center;
}

.provider-model-discovery__toolbar {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.provider-model-discovery__search {
  box-sizing: border-box;
  flex: 1 1 220px;
  min-width: 0;
  height: 32px;
  padding: 0 10px;
  border: 0.5px solid var(--line-control);
  border-radius: 10px;
  background: var(--input-bg);
  color: var(--ink);
  font: inherit;
  font-size: 13px;
  line-height: 20px;
}

.provider-model-discovery__search::placeholder {
  color: var(--placeholder);
}

.provider-model-discovery__text-btn {
  flex: none;
  padding: 4px 6px;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: 12px;
  line-height: 18px;
  cursor: pointer;
}

.provider-model-discovery__text-btn:hover:not(:disabled) {
  background: var(--surface-hover);
  color: var(--ink);
}

.provider-model-discovery__meta {
  display: flex;
  flex-wrap: wrap;
  justify-content: space-between;
  gap: 4px 12px;
  color: var(--faint);
  font-size: 11px;
  line-height: 16px;
  font-variant-numeric: tabular-nums;
}

.provider-model-discovery__preserved {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 5px;
  min-width: 0;
}

.provider-model-discovery__preserved-label {
  color: var(--muted);
  font-size: 11px;
  line-height: 16px;
}

.provider-model-discovery__preserved-chip {
  max-width: 100%;
  padding: 1px 6px;
  border: 0.5px solid var(--line-control);
  border-radius: 6px;
  color: var(--muted);
  font-size: 11px;
  line-height: 16px;
  overflow-wrap: anywhere;
}

.provider-model-discovery__candidates {
  display: flex;
  flex-direction: column;
  gap: 2px;
  max-height: 320px;
  margin: 0;
  padding: 0;
  overflow-y: auto;
  list-style: none;
}

.ai-model-candidate {
  border-radius: 8px;
  transition: background-color 120ms ease;
}

.ai-model-candidate:hover,
.ai-model-candidate.is-selected {
  background: var(--surface-subtle);
}

.ai-model-candidate__label {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  padding: 6px 8px;
  cursor: pointer;
}

.ai-model-candidate__label input[type="checkbox"] {
  flex: none;
  width: 14px;
  height: 14px;
  margin: 0;
  accent-color: var(--blue);
}

.ai-model-candidate__text {
  display: flex;
  flex: 1 1 auto;
  flex-direction: column;
  gap: 1px;
  min-width: 0;
}

.ai-model-candidate__id {
  color: var(--ink);
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 13px;
  line-height: 18px;
  overflow-wrap: anywhere;
}

.ai-model-candidate__name {
  color: var(--muted);
  font-size: 11px;
  line-height: 16px;
  overflow-wrap: anywhere;
}

@media (prefers-reduced-motion: reduce) {
  .provider-model-discovery__trigger,
  .provider-model-discovery__button,
  .ai-model-candidate {
    transition: none;
  }
}

@media (max-height: 620px) {
  .provider-model-discovery__candidates {
    max-height: 180px;
  }
}
</style>
