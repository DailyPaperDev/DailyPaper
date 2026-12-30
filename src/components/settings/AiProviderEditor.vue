<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { AI_PROVIDER_PRESETS } from "../../domain/aiProviderPresets";
import { providerTypeOption, providerTypeOptions } from "../../domain/providers";
import {
  MAX_PROVIDER_MODELS,
  providerModelSpecsForModels,
  validateProviderModelSpecs,
  validateProviderModels,
  type ProviderFormState,
} from "../../composables/useProviderForm";
import type { AiProviderModelSpec } from "../../types/api";
import AppSelect from "../ui/AppSelect.vue";
import AppSwitch from "../ui/AppSwitch.vue";
import ApiKeyField from "./ApiKeyField.vue";
import ProviderModelDiscovery from "./ProviderModelDiscovery.vue";
import ProviderModelList from "./ProviderModelList.vue";

const props = withDefaults(defineProps<{
  form: ProviderFormState;
  isNew: boolean;
  providerId?: string;
  configured?: boolean;
  maskedKeyHint?: string;
  advancedOpen?: boolean;
  saving?: boolean;
  defaultLocked?: boolean;
  error?: string;
}>(), {
  providerId: "",
  configured: false,
  maskedKeyHint: "",
  advancedOpen: false,
  saving: false,
  defaultLocked: false,
  error: "",
});

const emit = defineEmits<{
  (event: "type-change", value: string): void;
  (event: "save", payload: { clearApiKey: boolean }): void;
  (event: "cancel"): void;
  (event: "update:advanced-open", open: boolean): void;
}>();

const { t } = useI18n();
const stagedClear = ref(false);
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
const baseUrlPlaceholder = computed(() => providerTypeOption(props.form.providerType).baseUrl);
const modelError = computed(() => {
  const error = validateProviderModels(props.form.model, props.form.models);
  if (error === "max") {
    return t("settingsPage.ai.modelLimitError", { count: MAX_PROVIDER_MODELS });
  }
  if (error === "duplicate") {
    const seen = new Set<string>();
    const duplicate = [props.form.model, ...props.form.models]
      .map((value) => value.trim())
      .find((value) => {
        if (!value) return false;
        if (seen.has(value)) return true;
        seen.add(value);
        return false;
      });
    return t("settingsPage.ai.modelDuplicateError", { model: duplicate ?? "" });
  }
  if (error === "empty") return t("settingsPage.ai.modelEmptyError");
  return "";
});
const modelSpecError = computed(() => {
  const error = validateProviderModelSpecs(
    providerModelSpecsForModels(props.form.modelSpecs, props.form.model, props.form.models),
  );
  if (!error) return "";
  if (error.type === "invalidPositiveInteger") {
    const field = error.field === "contextWindow"
      ? t("settingsPage.ai.contextWindow")
      : t("settingsPage.ai.maxOutputTokens");
    return t("settingsPage.ai.modelSpecPositiveIntegerError", { field });
  }
  return t("settingsPage.ai.modelSpecOutputLessThanContextError");
});
const fieldsError = computed(() => {
  if (!props.form.name.trim() || !props.form.baseUrl.trim()) {
    return t("settingsPage.ai.fieldsRequired");
  }
  return "";
});
const keyError = computed(() => (
  props.isNew && !props.form.apiKey.trim() ? t("settingsPage.ai.apiKeyRequired") : ""
));
const validationNote = computed(() => fieldsError.value || modelError.value || modelSpecError.value || keyError.value);
const footerNote = computed(() => {
  if (props.saving) return "";
  if (props.error.trim() && !validationNote.value) return props.error.trim();
  return validationNote.value;
});
const canSubmit = computed(() => !props.saving && !validationNote.value);

watch(() => props.isNew, () => {
  stagedClear.value = false;
});

function onNameInput(event: Event): void {
  if (!(event.target instanceof HTMLInputElement)) return;
  props.form.name = event.target.value;
}

function onBaseUrlInput(event: Event): void {
  if (!(event.target instanceof HTMLInputElement)) return;
  props.form.baseUrl = event.target.value;
}

function onTypeChange(value: string): void {
  discoveryResetKey.value += 1;
  emit("type-change", value);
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
}

function onApplyDiscoveredModels(payload: {
  defaultModel: string;
  models: string[];
  modelSpecs: AiProviderModelSpec[];
}): void {
  props.form.model = payload.defaultModel;
  props.form.models = payload.models;
  props.form.modelSpecs = payload.modelSpecs;
}

function onApiKeyInput(value: string): void {
  props.form.apiKey = value;
}

function onStageClear(): void {
  stagedClear.value = true;
  props.form.apiKey = "";
}

function onCancelClear(): void {
  stagedClear.value = false;
}

function onDefaultChange(value: boolean): void {
  props.form.isDefault = value;
}

function toggleAdvanced(): void {
  emit("update:advanced-open", !props.advancedOpen);
}

function submit(): void {
  if (!canSubmit.value) return;
  emit("save", { clearApiKey: stagedClear.value });
}
</script>

<template>
  <form id="provider-form" class="ai-provider-editor" @submit.prevent="submit">
    <label class="ai-provider-editor__field">
      <span class="ai-provider-editor__label">{{ t("settingsPage.ai.providerPreset") }}</span>
      <AppSelect
        id="ai-provider-preset"
        :model-value="selectedPresetId"
        :options="presetOptions"
        :aria-label="t('settingsPage.ai.providerPreset')"
        :disabled="saving"
        @update:model-value="onPresetChange"
      />
    </label>

    <div class="ai-provider-editor__pair">
      <label class="ai-provider-editor__field">
        <span class="ai-provider-editor__label">{{ t("settingsPage.ai.name") }}</span>
        <input
          class="ai-input"
          type="text"
          spellcheck="false"
          :value="form.name"
          :placeholder="t('settingsPage.ai.namePlaceholder')"
          :disabled="saving"
          @input="onNameInput"
        >
      </label>
      <div class="ai-provider-editor__field">
        <span class="ai-provider-editor__label">{{ t("settingsPage.ai.providerType") }}</span>
        <AppSelect
          id="ai-provider-type"
          :model-value="form.providerType"
          :options="selectOptions"
          :aria-label="t('settingsPage.ai.providerType')"
          :disabled="saving"
          @update:model-value="onTypeChange"
        />
      </div>
    </div>

    <ApiKeyField
      :model-value="form.apiKey"
      :configured="configured"
      :masked-key-hint="maskedKeyHint"
      :staged-clear="stagedClear"
      :required="isNew"
      :disabled="saving"
      @update:model-value="onApiKeyInput"
      @stage-clear="onStageClear"
      @cancel-clear="onCancelClear"
    />

    <ProviderModelDiscovery
      :provider-id="providerId"
      :provider-type="form.providerType"
      :base-url="form.baseUrl"
      :api-key="form.apiKey"
      :configured="configured"
      :staged-clear="stagedClear"
      :default-model="form.model"
      :models="form.models"
      :model-specs="form.modelSpecs"
      :disabled="saving"
      :reset-key="discoveryResetKey"
      @apply="onApplyDiscoveredModels"
    />

    <ProviderModelList
      :default-model="form.model"
      :models="form.models"
      :model-specs="form.modelSpecs"
      :disabled="saving"
      @update:default-model="form.model = $event"
      @update:models="form.models = $event"
      @update:model-specs="form.modelSpecs = $event"
    />

    <section class="ai-provider-editor__fold" :aria-label="t('settingsPage.ai.advanced')">
      <button
        type="button"
        class="ai-provider-editor__fold-toggle"
        :aria-expanded="advancedOpen ? 'true' : 'false'"
        @click="toggleAdvanced"
      >
        <svg
          class="ai-provider-editor__fold-chevron"
          :class="{ 'is-open': advancedOpen }"
          viewBox="0 0 16 16"
          aria-hidden="true"
        >
          <path d="m6 3.5 4.5 4.5L6 12.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
        <span>{{ t("settingsPage.ai.advanced") }}</span>
      </button>

      <div class="ai-provider-editor__fold-body" :hidden="!advancedOpen">
        <label class="ai-provider-editor__field">
          <span class="ai-provider-editor__label">{{ t("settingsPage.ai.baseUrl") }}</span>
          <input
            class="ai-input"
            type="text"
            spellcheck="false"
            :value="form.baseUrl"
            :placeholder="baseUrlPlaceholder"
            :disabled="saving"
            @input="onBaseUrlInput"
          >
        </label>
        <label class="ai-provider-editor__switch-row">
          <span>{{ t("settingsPage.ai.setDefaultCheckbox") }}</span>
          <AppSwitch
            :checked="form.isDefault"
            :disabled="saving || defaultLocked"
            :aria-label="t('settingsPage.ai.setDefaultCheckbox')"
            @change="onDefaultChange"
          />
        </label>
      </div>
    </section>

    <div class="ai-provider-editor__footer">
      <p v-if="footerNote" class="ai-provider-editor__note" role="status">{{ footerNote }}</p>
      <div class="ai-provider-editor__actions">
        <button
          type="button"
          class="ai-provider-editor__cancel"
          :disabled="saving"
          @click="emit('cancel')"
        >{{ t("settingsPage.ai.cancel") }}</button>
        <button
          type="submit"
          class="ai-provider-editor__save"
          :disabled="!canSubmit"
        >{{ saving ? t("settingsPage.ai.saving") : t("settingsPage.ai.save") }}</button>
      </div>
    </div>
  </form>
</template>

<style scoped>
.ai-provider-editor {
  display: flex;
  flex-direction: column;
  gap: 14px;
  min-width: 0;
}

.ai-provider-editor__pair {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  align-items: start;
  gap: 12px;
}

.ai-provider-editor__field {
  display: flex;
  flex-direction: column;
  gap: 6px;
  min-width: 0;
}

.ai-provider-editor__label {
  color: var(--muted);
  font-size: 12px;
  font-weight: 500;
  line-height: 18px;
}

html:not(.onboarding-window-mode) .settings-panel .ai-provider-editor input.ai-input {
  box-sizing: border-box;
  width: 100%;
  height: 32px;
  padding: 0 10px;
  border: 0.5px solid var(--line-control);
  border-radius: 10px;
  background: var(--input-bg);
  color: var(--ink);
  font: inherit;
  font-size: 14px;
  line-height: 22px;
}

html:not(.onboarding-window-mode) .settings-panel .ai-provider-editor input.ai-input:focus {
  border-color: var(--blue);
  outline: none;
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--blue) 18%, transparent);
}

html:not(.onboarding-window-mode) .settings-panel .ai-provider-editor input.ai-input[aria-invalid="true"] {
  border-color: var(--red);
}

html:not(.onboarding-window-mode) .settings-panel .ai-provider-editor input.ai-input::placeholder {
  color: var(--placeholder);
}

.ai-provider-editor :deep(.app-select__trigger) {
  box-sizing: border-box;
  height: 32px;
  padding: 0 10px;
  border: 0.5px solid var(--line-control);
  border-radius: 10px;
  background: var(--input-bg);
  color: var(--ink);
  font-size: 14px;
  line-height: 22px;
}

.ai-provider-editor :deep(.app-select__trigger:hover) {
  border-color: var(--line-strong);
  background: var(--input-bg);
}

.ai-provider-editor :deep(.app-select__trigger:focus-visible),
.ai-provider-editor :deep(.app-select__trigger[aria-expanded="true"]) {
  border-color: var(--blue);
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--blue) 18%, transparent);
}

.ai-provider-editor__fold {
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding-top: 12px;
  border-top: 0.5px solid var(--line-soft);
}

.ai-provider-editor__fold-toggle {
  align-self: flex-start;
  display: inline-flex;
  align-items: center;
  gap: 2px;
  margin-left: -4px;
  padding: 2px 4px;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: 13px;
  font-weight: 500;
  line-height: 20px;
  cursor: pointer;
  transition: background-color 120ms ease;
}

.ai-provider-editor__fold-toggle:hover {
  background: var(--surface-hover);
}

.ai-provider-editor__fold-chevron {
  width: 14px;
  height: 14px;
  flex: none;
  transition: transform 180ms cubic-bezier(0.22, 1, 0.36, 1);
}

.ai-provider-editor__fold-chevron.is-open {
  transform: rotate(90deg);
}

.ai-provider-editor__fold-body {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.ai-provider-editor__fold-body[hidden] {
  display: none;
}

.ai-provider-editor__switch-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  color: var(--ink);
  font-size: 13px;
  line-height: 20px;
  cursor: pointer;
}

.ai-provider-editor__footer {
  position: sticky;
  bottom: 0;
  z-index: 2;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 12px;
  margin: 0 -16px -14px;
  padding: 12px 16px;
  border-top: 0.5px solid var(--line-soft);
  background: var(--surface-subtle);
}

.ai-provider-editor__note {
  flex: 1 1 200px;
  margin: 0;
  color: var(--muted);
  font-size: 12px;
  line-height: 18px;
}

.ai-provider-editor__actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  margin-left: auto;
}

.ai-provider-editor__cancel,
.ai-provider-editor__save {
  box-sizing: border-box;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  height: 36px;
  padding: 0 14px;
  border: 0;
  border-radius: 10px;
  font: inherit;
  font-size: 14px;
  line-height: 22px;
  cursor: pointer;
  transition: background-color 120ms ease, box-shadow 120ms ease, opacity 120ms ease;
}

.ai-provider-editor__cancel {
  border: 0.5px solid var(--line-control);
  background: transparent;
  color: var(--ink);
}

.ai-provider-editor__cancel:hover:not(:disabled) {
  background: var(--surface-hover);
}

.ai-provider-editor__save {
  background: var(--blue);
  color: var(--paper);
}

.ai-provider-editor__save:hover:not(:disabled) {
  background: color-mix(in srgb, var(--blue) 84%, var(--ink));
}

.ai-provider-editor__cancel:focus-visible,
.ai-provider-editor__save:focus-visible,
.ai-provider-editor__fold-toggle:focus-visible {
  outline: none;
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--blue) 36%, transparent);
}

.ai-provider-editor__cancel:disabled,
.ai-provider-editor__save:disabled {
  opacity: 0.4;
  cursor: default;
}

.ai-provider-editor :is(input, button, .app-select__trigger) {
  scroll-margin-bottom: 84px;
}

@media (max-width: 560px) {
  .ai-provider-editor__pair {
    grid-template-columns: minmax(0, 1fr);
  }
}

@media (prefers-reduced-motion: reduce) {
  .ai-provider-editor__fold-toggle,
  .ai-provider-editor__fold-chevron,
  .ai-provider-editor__cancel,
  .ai-provider-editor__save {
    transition: none;
  }
}
</style>
