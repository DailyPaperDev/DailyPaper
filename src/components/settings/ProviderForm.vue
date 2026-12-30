<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { AI_PROVIDER_PRESETS } from "../../domain/aiProviderPresets";
import { providerTypeOption, providerTypeOptions } from "../../domain/providers";
import {
  advanceProviderModelSpecRename,
  MAX_PROVIDER_MODEL_LIMIT,
  providerModelSpecsForModels,
  resolveProviderModelSpecRenames,
  validateProviderModelSpecs,
  type ProviderFormState,
  type ProviderModelSpecRenameTracker,
  type ProviderModelSpecField,
} from "../../composables/useProviderForm";
import type { AiProviderModelSpec } from "../../types/api";
import AppSelect from "../ui/AppSelect.vue";
import ProviderModelDiscovery from "./ProviderModelDiscovery.vue";

const props = withDefaults(defineProps<{
  form: ProviderFormState;
  variant?: "settings" | "onboarding";
  apiKeyInputId: string;
  providerId?: string;
  apiKeyConfigured?: boolean;
  apiKeySaving?: boolean;
  canSaveApiKey?: boolean;
  advancedOpen?: boolean;
}>(), {
  variant: "settings",
  providerId: "",
  apiKeyConfigured: false,
  apiKeySaving: false,
  canSaveApiKey: false,
  advancedOpen: undefined,
});

const emit = defineEmits<{
  (event: "type-change", value: string): void;
  (event: "changed"): void;
  (event: "save-api-key"): void;
  (event: "advanced-toggle", open: boolean): void;
}>();

const { t } = useI18n();
let defaultModelRenameTracker: ProviderModelSpecRenameTracker | null = null;
const discoveryResetKey = ref(0);
const customPresetSelected = ref(false);
const selectOptions = computed(() => providerTypeOptions());
const presetOptions = computed(() => [
  { value: "custom", label: t("settingsPage.ai.customProviderPreset") },
  ...AI_PROVIDER_PRESETS.map((preset) => ({ value: preset.id, label: preset.name })),
]);
const selectedPresetId = computed(() => {
  if (customPresetSelected.value) return "custom";
  const match = AI_PROVIDER_PRESETS.find((preset) => (
    preset.name === props.form.name.trim()
    && preset.providerType === props.form.providerType
    && preset.baseUrl === props.form.baseUrl.trim()
  ));
  return match?.id ?? "custom";
});
watch(() => [props.form.name, props.form.providerType, props.form.baseUrl], () => {
  customPresetSelected.value = false;
});
watch(() => props.form.providerType, () => {
  defaultModelRenameTracker = null;
});
const isSettings = computed(() => props.variant === "settings");
const labels = computed(() => (
  isSettings.value
    ? {
        providerType: t("settingsPage.ai.providerType"),
        model: t("settingsPage.ai.model"),
        models: t("settingsPage.ai.models"),
        modelsPlaceholder: t("settingsPage.ai.modelsPlaceholder"),
        modelsHint: t("settingsPage.ai.modelsHint"),
        apiKey: t("settingsPage.ai.apiKey"),
        apiKeyConfiguredPlaceholder: t("settingsPage.ai.apiKeyConfiguredPlaceholder"),
        saveApiKey: t("settingsPage.ai.saveApiKey"),
        savingApiKey: t("settingsPage.ai.savingApiKey"),
        name: t("settingsPage.ai.name"),
        namePlaceholder: t("settingsPage.ai.namePlaceholder"),
        advanced: t("settingsPage.ai.advanced"),
        baseUrl: t("settingsPage.ai.baseUrl"),
        setDefault: t("settingsPage.ai.setDefaultCheckbox"),
      }
    : {
        providerType: t("onboarding.serviceType"),
        model: t("onboarding.model"),
        models: t("onboarding.models"),
        modelsPlaceholder: t("onboarding.modelsPlaceholder"),
        modelsHint: t("onboarding.modelsHint"),
        apiKey: "API Key",
        apiKeyKeep: props.apiKeyConfigured ? t("onboarding.apiKeyKeep") : "",
        name: t("onboarding.displayName"),
        namePlaceholder: t("onboarding.namePlaceholder"),
        advanced: t("onboarding.advanced"),
        baseUrl: "Base URL",
      }
));
const modelHint = computed(() => providerTypeOption(props.form.providerType).modelHint);
const baseUrlHint = computed(() => providerTypeOption(props.form.providerType).baseUrl);
const modelsText = computed(() => props.form.models.join(", "));
const defaultModelSpec = computed(() => {
  const model = props.form.model.trim();
  return props.form.modelSpecs.find((spec) => spec.id.trim() === model);
});
const modelSpecError = computed(() => {
  const relevantSpecs = providerModelSpecsForModels(
    props.form.modelSpecs,
    props.form.model,
    props.form.models,
  );
  const error = validateProviderModelSpecs(relevantSpecs);
  if (!error) return "";
  if (error.type === "invalidPositiveInteger") {
    const field = error.field === "contextWindow"
      ? t("settingsPage.ai.contextWindow")
      : t("settingsPage.ai.maxOutputTokens");
    return t("settingsPage.ai.modelSpecPositiveIntegerError", { field });
  }
  return t("settingsPage.ai.modelSpecOutputLessThanContextError");
});

function defaultModelSpecValue(field: ProviderModelSpecField): string {
  const value = defaultModelSpec.value?.[field];
  return typeof value === "number" && Number.isFinite(value) ? String(value) : "";
}

function parseSpecInput(value: string): number | undefined {
  const trimmed = value.trim();
  if (!trimmed) return undefined;
  const parsed = Number(trimmed);
  return Number.isFinite(parsed) ? parsed : Number.NaN;
}

function renameDefaultModelSpec(previousModel: string, nextModel: string): void {
  const update = advanceProviderModelSpecRename(
    props.form.modelSpecs,
    defaultModelRenameTracker,
    previousModel,
    nextModel,
    props.form.models,
  );
  defaultModelRenameTracker = update.tracker;
  if (update.changed) props.form.modelSpecs = update.specs;
  resolveDefaultModelRenameSpecs();
}

function resolveDefaultModelRenameSpecs(): void {
  if (!defaultModelRenameTracker) return;
  const rowModels = [props.form.model, ...props.form.models];
  const trackers = rowModels.map((_, index) => (
    index === 0 ? defaultModelRenameTracker : null
  ));
  const resolution = resolveProviderModelSpecRenames(
    props.form.modelSpecs,
    trackers,
    rowModels,
  );
  defaultModelRenameTracker = resolution.trackers[0] ?? null;
  if (resolution.changed) props.form.modelSpecs = resolution.specs;
}

function updateDefaultModelSpec(field: ProviderModelSpecField, rawValue: string): void {
  const modelId = props.form.model.trim();
  const specIndex = props.form.modelSpecs.findIndex((spec) => spec.id.trim() === modelId);
  const nextSpec: AiProviderModelSpec = specIndex >= 0
    ? { ...props.form.modelSpecs[specIndex] }
    : { id: modelId };
  const value = parseSpecInput(rawValue);
  if (value === undefined) delete nextSpec[field];
  else nextSpec[field] = value;
  const nextSpecs = [...props.form.modelSpecs];
  if (nextSpec.contextWindow === undefined && nextSpec.maxOutputTokens === undefined) {
    if (specIndex >= 0) nextSpecs.splice(specIndex, 1);
  } else if (specIndex >= 0) {
    nextSpecs[specIndex] = nextSpec;
  } else {
    nextSpecs.push(nextSpec);
  }
  props.form.modelSpecs = nextSpecs;
  emit("changed");
}

function onTextInput(key: "name" | "model" | "baseUrl" | "apiKey", event: Event): void {
  if (!(event.target instanceof HTMLInputElement)) return;
  const previousModel = key === "model" ? props.form.model : "";
  props.form[key] = event.target.value;
  if (key === "model") renameDefaultModelSpec(previousModel, event.target.value);
  if (key !== "apiKey") emit("changed");
}

function onDefaultModelSpecInput(field: ProviderModelSpecField, event: Event): void {
  if (!(event.target instanceof HTMLInputElement)) return;
  updateDefaultModelSpec(field, event.target.value);
}

function onDefaultChange(event: Event): void {
  if (!(event.target instanceof HTMLInputElement)) return;
  props.form.isDefault = event.target.checked;
  emit("changed");
}

function onModelsInput(event: Event): void {
  if (!(event.target instanceof HTMLInputElement)) return;
  const models: string[] = [];
  for (const value of event.target.value.split(/[,，\n]+/)) {
    const model = value.trim();
    if (!model || models.includes(model)) continue;
    models.push(model);
  }
  props.form.models = models;
  resolveDefaultModelRenameSpecs();
  emit("changed");
}

function onDetailsToggle(event: Event): void {
  if (event.target instanceof HTMLDetailsElement) emit("advanced-toggle", event.target.open);
}

function onPresetChange(value: string): void {
  if (value === "custom") {
    customPresetSelected.value = true;
    return;
  }
  const preset = AI_PROVIDER_PRESETS.find((item) => item.id === value);
  if (!preset || selectedPresetId.value === value) return;
  customPresetSelected.value = false;
  discoveryResetKey.value += 1;
  emit("type-change", preset.providerType);
  props.form.providerType = preset.providerType;
  props.form.name = preset.name;
  props.form.baseUrl = preset.baseUrl;
  props.form.model = "";
  props.form.models = [];
  props.form.modelSpecs = [];
  defaultModelRenameTracker = null;
  emit("changed");
}

function onApplyDiscoveredModels(payload: {
  defaultModel: string;
  models: string[];
  modelSpecs: AiProviderModelSpec[];
}): void {
  props.form.model = payload.defaultModel;
  props.form.models = payload.models;
  props.form.modelSpecs = payload.modelSpecs;
  defaultModelRenameTracker = null;
  emit("changed");
}
</script>

<template>
  <div class="provider-grid">
    <label>
      {{ labels.providerType }}
      <AppSelect
        id="onboarding-provider-type"
        :model-value="form.providerType"
        :options="selectOptions"
        @update:model-value="emit('type-change', $event)"
      />
    </label>
    <div class="provider-wide provider-preset">
      <span class="provider-preset__label">{{ t("settingsPage.ai.providerPreset") }}</span>
      <AppSelect
        id="onboarding-provider-preset"
        :model-value="selectedPresetId"
        :options="presetOptions"
        :aria-label="t('settingsPage.ai.providerPreset')"
        @update:model-value="onPresetChange"
      />
    </div>
    <label>
      {{ labels.model }}
      <input :value="form.model" type="text" spellcheck="false" :placeholder="modelHint" @input="onTextInput('model', $event)">
    </label>
    <label class="provider-wide">
      {{ labels.models }}
      <input
        :value="modelsText"
        type="text"
        spellcheck="false"
        :placeholder="labels.modelsPlaceholder"
        :aria-describedby="`${apiKeyInputId}-models-hint`"
        @input="onModelsInput"
      >
      <small :id="`${apiKeyInputId}-models-hint`" class="provider-field-hint">{{ labels.modelsHint }}</small>
    </label>
    <div class="provider-wide provider-model-limits">
      <div class="provider-model-limits__grid">
        <label>
          {{ t("settingsPage.ai.contextWindow") }}
          <input
            :value="defaultModelSpecValue('contextWindow')"
            type="number"
            inputmode="numeric"
            min="1"
            :max="MAX_PROVIDER_MODEL_LIMIT"
            step="1"
            data-model-limit="contextWindow"
            :placeholder="t('settingsPage.ai.contextWindowPlaceholder')"
            :disabled="!form.model.trim()"
            :aria-describedby="modelSpecError ? `${apiKeyInputId}-model-limit-error` : undefined"
            :aria-invalid="modelSpecError ? 'true' : undefined"
            @input="onDefaultModelSpecInput('contextWindow', $event)"
          >
        </label>
        <label>
          {{ t("settingsPage.ai.maxOutputTokens") }}
          <input
            :value="defaultModelSpecValue('maxOutputTokens')"
            type="number"
            inputmode="numeric"
            min="1"
            :max="MAX_PROVIDER_MODEL_LIMIT"
            step="1"
            data-model-limit="maxOutputTokens"
            :placeholder="t('settingsPage.ai.maxOutputTokensPlaceholder')"
            :disabled="!form.model.trim()"
            :aria-describedby="modelSpecError ? `${apiKeyInputId}-model-limit-error` : undefined"
            :aria-invalid="modelSpecError ? 'true' : undefined"
            @input="onDefaultModelSpecInput('maxOutputTokens', $event)"
          >
        </label>
      </div>
      <small class="provider-field-hint">{{ t("settingsPage.ai.modelLimitsHint") }}</small>
      <p
        v-if="modelSpecError"
        :id="`${apiKeyInputId}-model-limit-error`"
        class="provider-model-limits__error"
        role="alert"
      >{{ modelSpecError }}</p>
    </div>
    <div v-if="isSettings" class="provider-field">
      <label :for="apiKeyInputId">{{ labels.apiKey }}</label>
      <div class="provider-key-field">
        <input
          :id="apiKeyInputId"
          :value="form.apiKey"
          type="password"
          autocomplete="off"
          spellcheck="false"
          :placeholder="isSettings && apiKeyConfigured ? labels.apiKeyConfiguredPlaceholder || 'API Key' : 'API Key'"
          @input="onTextInput('apiKey', $event)"
          @keydown.enter.prevent="emit('save-api-key')"
        >
        <button type="button" class="primary-btn" id="ai-save-key-btn" :disabled="!canSaveApiKey" @click="emit('save-api-key')">
          {{ apiKeySaving ? labels.savingApiKey : labels.saveApiKey }}
        </button>
      </div>
    </div>
    <label v-else class="onboarding-wide">
      {{ labels.apiKey }}{{ labels.apiKeyKeep || "" }}
      <input
        :id="apiKeyInputId"
        :value="form.apiKey"
        type="password"
        autocomplete="off"
        spellcheck="false"
        placeholder="API Key"
        @input="onTextInput('apiKey', $event)"
      >
    </label>
    <label v-if="isSettings">
      {{ labels.name }}
      <input :value="form.name" type="text" :placeholder="labels.namePlaceholder" @input="onTextInput('name', $event)">
    </label>
  </div>
  <ProviderModelDiscovery
    :provider-id="providerId"
    :provider-type="form.providerType"
    :base-url="form.baseUrl"
    :api-key="form.apiKey"
    :configured="apiKeyConfigured"
    :default-model="form.model"
    :models="form.models"
    :model-specs="form.modelSpecs"
    :disabled="apiKeySaving"
    :reset-key="discoveryResetKey"
    @apply="onApplyDiscoveredModels"
  />
  <details class="advanced-details" v-bind="advancedOpen === undefined ? {} : { open: advancedOpen }" @toggle="onDetailsToggle">
    <summary>{{ labels.advanced }}</summary>
    <label v-if="!isSettings">
      {{ labels.name }}
      <input :value="form.name" type="text" :placeholder="labels.namePlaceholder" @input="onTextInput('name', $event)">
    </label>
    <label>
      {{ labels.baseUrl }}
      <input :value="form.baseUrl" type="text" spellcheck="false" :placeholder="baseUrlHint" @input="onTextInput('baseUrl', $event)">
    </label>
    <label v-if="isSettings" class="provider-check">
      <input type="checkbox" :checked="form.isDefault" @change="onDefaultChange">
      {{ labels.setDefault }}
    </label>
  </details>
</template>

<style scoped>
.provider-preset {
  display: flex;
  flex-direction: column;
  gap: 6px;
  grid-column: 1 / -1;
  min-width: 0;
}

.provider-preset__label {
  color: var(--muted);
  font-size: 12px;
  font-weight: 500;
  line-height: 18px;
}

.provider-model-limits {
  display: flex;
  flex-direction: column;
  gap: 6px;
  min-width: 0;
}

.provider-model-limits__grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px;
  min-width: 0;
}

.provider-model-limits__error {
  margin: 0;
  color: var(--red);
  font-size: 12px;
  line-height: 18px;
}

html.onboarding-window-mode .onboarding-provider .provider-preset__label {
  color: var(--ob-secondary);
  font-size: 12.5px;
  font-weight: 500;
  line-height: 18px;
}

@media (max-width: 480px) {
  .provider-model-limits__grid {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
