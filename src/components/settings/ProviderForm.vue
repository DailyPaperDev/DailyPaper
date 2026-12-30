<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { AI_PROVIDER_PRESETS } from "../../domain/aiProviderPresets";
import { providerTypeOption, providerTypeOptions } from "../../domain/providers";
import type { ProviderFormState } from "../../composables/useProviderForm";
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

function onTextInput(key: "name" | "model" | "baseUrl" | "apiKey", event: Event): void {
  if (!(event.target instanceof HTMLInputElement)) return;
  props.form[key] = event.target.value;
  if (key !== "apiKey") emit("changed");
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
  emit("changed");
}

function onApplyDiscoveredModels(payload: { defaultModel: string; models: string[] }): void {
  props.form.model = payload.defaultModel;
  props.form.models = payload.models;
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

html.onboarding-window-mode .onboarding-provider .provider-preset__label {
  color: var(--ob-secondary);
  font-size: 12.5px;
  font-weight: 500;
  line-height: 18px;
}
</style>
