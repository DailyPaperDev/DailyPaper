<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";

const props = withDefaults(defineProps<{
  modelValue: string;
  configured?: boolean;
  maskedKeyHint?: string;
  stagedClear?: boolean;
  required?: boolean;
  disabled?: boolean;
  inputId?: string;
  invalid?: boolean;
}>(), {
  configured: false,
  maskedKeyHint: "",
  stagedClear: false,
  required: false,
  disabled: false,
  inputId: "ai-api-key-input",
  invalid: false,
});

const emit = defineEmits<{
  (event: "update:modelValue", value: string): void;
  (event: "stage-clear"): void;
  (event: "cancel-clear"): void;
}>();

const { t } = useI18n();
const editing = ref(false);
const revealed = ref(false);

const showSavedKey = computed(() => (
  props.configured && !props.stagedClear && !editing.value
));
const savedMask = computed(() => props.maskedKeyHint.trim() || "••••••••");
const placeholder = computed(() => {
  if (props.stagedClear) return t("settingsPage.ai.apiKeyClearPending");
  if (props.configured) return t("settingsPage.ai.apiKeyReplacementPlaceholder");
  return t("settingsPage.ai.apiKeyPlaceholder");
});
const inputType = computed(() => (revealed.value ? "text" : "password"));
const canReveal = computed(() => !props.disabled && props.modelValue.length > 0);

watch(() => props.configured, (configured) => {
  if (!configured) {
    editing.value = false;
    revealed.value = false;
  }
});

watch(() => props.stagedClear, (staged) => {
  if (staged) editing.value = true;
});

function startReplace(): void {
  if (props.disabled) return;
  editing.value = true;
  revealed.value = false;
}

function stageClear(): void {
  if (props.disabled) return;
  editing.value = true;
  revealed.value = false;
  emit("stage-clear");
}

function onInput(event: Event): void {
  if (!(event.target instanceof HTMLInputElement)) return;
  emit("update:modelValue", event.target.value);
  if (event.target.value.trim() && props.stagedClear) emit("cancel-clear");
  if (!event.target.value) revealed.value = false;
}

function onBlur(event: FocusEvent): void {
  if (!props.configured || props.stagedClear || props.modelValue.trim()) return;
  const current = event.currentTarget;
  const next = event.relatedTarget;
  if (current instanceof HTMLElement && next instanceof Node && current.contains(next)) return;
  if (typeof document !== "undefined" && !document.hasFocus()) return;
  editing.value = false;
  revealed.value = false;
}
</script>

<template>
  <div class="ai-key-field">
    <span class="ai-key-field__label">{{ t("settingsPage.ai.apiKey") }}</span>

    <div v-if="showSavedKey" class="ai-key-display">
      <span class="ai-key-display__value" :title="savedMask">{{ savedMask }}</span>
      <button
        type="button"
        class="ai-key-icon-btn"
        :aria-label="t('settingsPage.ai.apiKeyReplace')"
        :title="t('settingsPage.ai.apiKeyReplace')"
        :disabled="disabled"
        @click="startReplace"
      >
        <svg viewBox="0 0 16 16" aria-hidden="true">
          <path d="M11.2 2.7a1.8 1.8 0 0 1 2.6 2.6l-7.1 7.1-3.1.8.8-3.1Z" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" />
          <path d="m10 4 2.1 2.1" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
        </svg>
      </button>
      <button
        type="button"
        class="ai-key-icon-btn is-danger"
        :aria-label="t('settingsPage.ai.apiKeyClear')"
        :title="t('settingsPage.ai.apiKeyClear')"
        :disabled="disabled"
        @click="stageClear"
      >
        <svg viewBox="0 0 16 16" aria-hidden="true">
          <path d="M3.5 5h9M6 5V3.8h4V5m-5.2 0 .5 7.2h5.4l.5-7.2M6.7 7.2v3.2m2.6-3.2v3.2" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
      </button>
    </div>

    <div v-else class="ai-key-input-field" @focusout="onBlur">
      <input
        :id="inputId"
        class="ai-input"
        :class="{ 'has-toggle': canReveal }"
        :value="modelValue"
        :type="inputType"
        autocomplete="new-password"
        spellcheck="false"
        :placeholder="placeholder"
        :required="required"
        :disabled="disabled"
        :aria-invalid="invalid ? 'true' : undefined"
        @input="onInput"
      >
      <button
        v-if="canReveal"
        type="button"
        class="ai-key-toggle"
        :aria-label="t(revealed ? 'settingsPage.ai.apiKeyHide' : 'settingsPage.ai.apiKeyReveal')"
        :title="t(revealed ? 'settingsPage.ai.apiKeyHide' : 'settingsPage.ai.apiKeyReveal')"
        :aria-pressed="revealed ? 'true' : 'false'"
        @mousedown.prevent
        @click="revealed = !revealed"
      >
        <svg viewBox="0 0 16 16" aria-hidden="true">
          <path d="M1.5 8C2.9 5.25 5.25 3.5 8 3.5s5.1 1.75 6.5 4.5C13.1 10.75 10.75 12.5 8 12.5S2.9 10.75 1.5 8Z" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round" />
          <path v-if="!revealed" d="M10 8a2 2 0 1 1-4 0 2 2 0 0 1 4 0Z" fill="none" stroke="currentColor" stroke-width="1.25" />
          <path v-else d="m2.5 2.5 11 11" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" />
        </svg>
      </button>
    </div>
  </div>
</template>

<style scoped>
.ai-key-field {
  display: flex;
  flex-direction: column;
  gap: 6px;
  min-width: 0;
}

.ai-key-field__label {
  color: var(--muted);
  font-size: 12px;
  font-weight: 500;
  line-height: 18px;
}

.ai-key-display {
  display: flex;
  align-items: center;
  gap: 4px;
  min-height: 32px;
  min-width: 0;
}

.ai-key-display__value {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  color: var(--ink);
  font-size: 14px;
  line-height: 22px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.ai-key-icon-btn {
  display: inline-grid;
  place-items: center;
  width: 28px;
  height: 28px;
  flex: none;
  padding: 0;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  transition: background-color 120ms ease, color 120ms ease;
}

.ai-key-icon-btn svg {
  width: 15px;
  height: 15px;
}

.ai-key-icon-btn:hover:not(:disabled) {
  background: var(--surface-hover);
  color: var(--ink);
}

.ai-key-icon-btn.is-danger:hover:not(:disabled) {
  background: var(--red-soft);
  color: var(--red);
}

.ai-key-icon-btn:focus-visible,
.ai-key-toggle:focus-visible {
  outline: none;
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--blue) 36%, transparent);
}

.ai-key-icon-btn:disabled {
  cursor: default;
  opacity: 0.45;
}

.ai-key-input-field {
  position: relative;
  min-width: 0;
}

html:not(.onboarding-window-mode) .settings-panel .ai-provider-editor .ai-key-input-field input.ai-input {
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

html:not(.onboarding-window-mode) .settings-panel .ai-provider-editor .ai-key-input-field input.ai-input.has-toggle {
  padding-right: 40px;
}

html:not(.onboarding-window-mode) .settings-panel .ai-provider-editor .ai-key-input-field input.ai-input:focus {
  border-color: var(--blue);
  outline: none;
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--blue) 18%, transparent);
}

html:not(.onboarding-window-mode) .settings-panel .ai-provider-editor .ai-key-input-field input.ai-input[aria-invalid="true"] {
  border-color: var(--red);
}

html:not(.onboarding-window-mode) .settings-panel .ai-provider-editor .ai-key-input-field input.ai-input::placeholder {
  color: var(--placeholder);
}

.ai-key-toggle {
  position: absolute;
  inset: 1px 1px 1px auto;
  display: inline-grid;
  place-items: center;
  width: 30px;
  padding: 0;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
}

.ai-key-toggle svg {
  width: 16px;
  height: 16px;
}

.ai-key-toggle:hover {
  color: var(--ink);
}
</style>
