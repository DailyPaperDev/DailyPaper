<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { providerOption, providerOptions } from "../../domain/providers";
import type { ProviderFormState } from "../../composables/useProviderForm";
import AppSelect from "../ui/AppSelect.vue";

const props = withDefaults(defineProps<{
  form: ProviderFormState;
  variant?: "settings" | "onboarding";
  apiKeyInputId: string;
  apiKeyConfigured?: boolean;
  apiKeySaving?: boolean;
  canSaveApiKey?: boolean;
  advancedOpen?: boolean;
}>(), {
  variant: "settings",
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
const selectOptions = computed(() => providerOptions());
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
const modelHint = computed(() => providerOption(props.form.providerType).modelHint);
const baseUrlHint = computed(() => providerOption(props.form.providerType).baseUrl);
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
</script>

<template>
  <div class="provider-grid">
    <label>
      {{ labels.providerType }}
      <AppSelect
        :model-value="form.providerType"
        :options="selectOptions"
        @update:model-value="emit('type-change', $event)"
      />
    </label>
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
