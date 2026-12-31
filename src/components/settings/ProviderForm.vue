<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { AI_PROVIDER_PRESETS } from "../../domain/aiProviderPresets";
import { providerTypeOption, providerTypeOptions } from "../../domain/providers";
import type { ProviderFormState } from "../../composables/useProviderForm";
import type { AiProviderModelSpec } from "../../types/api";
import AppSelect from "../ui/AppSelect.vue";
import ProviderModelDiscovery from "./ProviderModelDiscovery.vue";
import ProviderModelList from "./ProviderModelList.vue";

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
const isSettings = computed(() => props.variant === "settings");
const labels = computed(() => (
  isSettings.value
    ? {
        providerType: t("settingsPage.ai.providerType"),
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
function onTextInput(key: "name" | "baseUrl" | "apiKey", event: Event): void {
  if (!(event.target instanceof HTMLInputElement)) return;
  props.form[key] = event.target.value;
  if (key !== "apiKey") emit("changed");
}

function onDefaultModelUpdate(value: string): void {
  props.form.model = value;
  emit("changed");
}

function onModelsUpdate(value: string[]): void {
  props.form.models = value;
  emit("changed");
}

function onModelSpecsUpdate(value: AiProviderModelSpec[]): void {
  props.form.modelSpecs = value;
  emit("changed");
}

function onDefaultChange(event: Event): void {
  if (!(event.target instanceof HTMLInputElement)) return;
  props.form.isDefault = event.target.checked;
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
  <ProviderModelList
    :default-model="form.model"
    :models="form.models"
    :model-specs="form.modelSpecs"
    :placeholder="modelHint"
    :disabled="apiKeySaving"
    @update:default-model="onDefaultModelUpdate"
    @update:models="onModelsUpdate"
    @update:model-specs="onModelSpecsUpdate"
  >
    <template #actions>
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
    </template>
  </ProviderModelList>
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

html.onboarding-window-mode .onboarding-provider .provider-preset__label {
  color: var(--ob-secondary);
  font-size: 12.5px;
  font-weight: 500;
  line-height: 18px;
}
</style>
