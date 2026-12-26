<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from "vue";
import {
  AGENT_REASONING_EFFORTS,
  type AgentReasoningEffort,
} from "@dailypaper/agent-ui-core";
import {
  formatAgentUiLabel,
  reasoningEffortLabelKey,
  resolveAgentUiLabels,
  type AgentUiLabels,
} from "../labels";
import type {
  AgentComposerContext,
  AgentComposerSubmitPayload,
} from "../types";

const props = withDefaults(defineProps<{
  modelValue?: string;
  busy?: boolean;
  disabled?: boolean;
  reasoning?: AgentReasoningEffort;
  reasoningOptions?: readonly AgentReasoningEffort[];
  contexts?: AgentComposerContext[];
  labels?: Partial<AgentUiLabels>;
  placeholder?: string;
  maxRows?: number;
  autofocus?: boolean;
}>(), {
  modelValue: "",
  busy: false,
  disabled: false,
  reasoning: "medium",
  reasoningOptions: () => [...AGENT_REASONING_EFFORTS],
  contexts: () => [],
  maxRows: 8,
  autofocus: false,
});

const emit = defineEmits<{
  (event: "update:modelValue", value: string): void;
  (event: "update:reasoning", value: AgentReasoningEffort): void;
  (event: "send", payload: AgentComposerSubmitPayload): void;
  (event: "stop"): void;
  (event: "remove-context", id: string): void;
}>();

const resolvedLabels = computed(() => resolveAgentUiLabels(props.labels));
const placeholderText = computed(() => props.placeholder ?? resolvedLabels.value.composerPlaceholder);
const canSend = computed(() => props.modelValue.trim().length > 0 && !props.busy && !props.disabled);
const maxTextareaHeight = computed(() => Math.max(44, Math.round(props.maxRows) * 22 + 16));

const textareaRef = ref<HTMLTextAreaElement | null>(null);
const composing = ref(false);

function resizeTextarea(): void {
  const element = textareaRef.value;
  if (!element) return;
  element.style.height = "auto";
  const nextHeight = element.scrollHeight;
  if (Number.isFinite(nextHeight) && nextHeight > 0) {
    const clamped = Math.min(nextHeight, maxTextareaHeight.value);
    element.style.height = `${clamped}px`;
    element.style.overflowY = nextHeight > maxTextareaHeight.value ? "auto" : "hidden";
  } else {
    element.style.height = "";
    element.style.overflowY = "";
  }
}

watch(() => props.modelValue, () => {
  void nextTick(resizeTextarea);
});

watch(() => props.maxRows, () => {
  void nextTick(resizeTextarea);
});

onMounted(() => {
  resizeTextarea();
  if (props.autofocus) textareaRef.value?.focus();
});

function onInput(event: Event): void {
  const target = event.target as HTMLTextAreaElement;
  emit("update:modelValue", target.value);
  resizeTextarea();
}

function onCompositionStart(): void {
  composing.value = true;
}

function onCompositionEnd(): void {
  composing.value = false;
}

function submit(): void {
  if (!canSend.value) return;
  emit("send", {
    text: props.modelValue.trim(),
    reasoning: props.reasoning,
    contexts: props.contexts.map((context) => ({ ...context })),
  });
}

function stop(): void {
  emit("stop");
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key !== "Enter" || event.shiftKey) return;
  if (event.isComposing || composing.value || event.keyCode === 229) return;
  if (event.ctrlKey || event.metaKey || event.altKey) return;
  event.preventDefault();
  submit();
}

function onReasoningChange(event: Event): void {
  const value = (event.target as HTMLSelectElement).value as AgentReasoningEffort;
  if ((AGENT_REASONING_EFFORTS as readonly string[]).includes(value)) {
    emit("update:reasoning", value);
  }
}

function reasoningLabel(effort: AgentReasoningEffort): string {
  return resolvedLabels.value[reasoningEffortLabelKey(effort)];
}

function removeContext(id: string): void {
  emit("remove-context", id);
}

function contextRemoveLabel(label: string): string {
  return formatAgentUiLabel(resolvedLabels.value.removeContext, { label });
}
</script>

<template>
  <form class="agent-composer" @submit.prevent="submit">
    <div
      v-if="contexts.length > 0"
      class="agent-composer__contexts"
      :aria-label="resolvedLabels.contextLabel"
    >
      <span class="agent-composer__contexts-label">{{ resolvedLabels.contextLabel }}</span>
      <span v-for="context in contexts" :key="context.id" class="agent-composer__chip">
        <span class="agent-composer__chip-label">{{ context.label }}</span>
        <button
          v-if="context.removable !== false"
          type="button"
          class="agent-composer__chip-remove"
          :aria-label="contextRemoveLabel(context.label)"
          :title="contextRemoveLabel(context.label)"
          @click="removeContext(context.id)"
        >
          ×
        </button>
      </span>
    </div>

    <div
      class="agent-composer__field"
      :class="{ 'is-disabled': disabled, 'is-busy': busy }"
    >
      <textarea
        ref="textareaRef"
        class="agent-composer__textarea"
        :value="modelValue"
        :placeholder="placeholderText"
        :aria-label="placeholderText"
        :disabled="disabled"
        rows="1"
        :style="{ maxHeight: `${maxTextareaHeight}px` }"
        @input="onInput"
        @keydown="onKeydown"
        @compositionstart="onCompositionStart"
        @compositionend="onCompositionEnd"
      />

      <div class="agent-composer__footer">
        <label class="agent-composer__reasoning">
          <span class="agent-composer__sr-only">{{ resolvedLabels.reasoningLabel }}</span>
          <select
            class="agent-composer__reasoning-select"
            :value="reasoning"
            :aria-label="resolvedLabels.reasoningLabel"
            :disabled="disabled"
            @change="onReasoningChange"
          >
            <option v-for="option in reasoningOptions" :key="option" :value="option">
              {{ reasoningLabel(option) }}
            </option>
          </select>
          <svg class="agent-composer__reasoning-chevron" viewBox="0 0 16 16" aria-hidden="true">
            <path d="m4 6 4 4 4-4" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </label>

        <span class="agent-composer__hint" aria-hidden="true">{{ resolvedLabels.composerHint }}</span>

        <button
          v-if="busy"
          type="button"
          class="agent-composer__action is-stop"
          :aria-label="resolvedLabels.composerStop"
          :title="resolvedLabels.composerStop"
          @click="stop"
        >
          <svg viewBox="0 0 16 16" aria-hidden="true">
            <rect x="4.5" y="4.5" width="7" height="7" rx="1.2" fill="currentColor" />
          </svg>
        </button>
        <button
          v-else
          type="button"
          class="agent-composer__action"
          :disabled="!canSend"
          :aria-label="resolvedLabels.composerSend"
          :title="resolvedLabels.composerSend"
          @click="submit"
        >
          <svg viewBox="0 0 16 16" aria-hidden="true">
            <path d="M8 12.5V4M4.5 7.2 8 3.7l3.5 3.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </button>
      </div>
    </div>
  </form>
</template>

<style scoped>
.agent-composer {
  display: grid;
  gap: 7px;
  color: var(--agent-text, #1c2430);
  font-family: var(--agent-font, inherit);
}

.agent-composer__contexts {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 5px;
}

.agent-composer__contexts-label {
  color: var(--agent-muted, #657083);
  font-size: 10.5px;
  font-weight: 600;
}

.agent-composer__chip {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  max-width: 100%;
  padding: 2px 4px 2px 7px;
  border-radius: 999px;
  background: var(--agent-accent-soft, rgba(37, 99, 235, 0.1));
  color: var(--agent-accent, #2563eb);
  font-size: 10.5px;
  line-height: 1.5;
}

.agent-composer__chip-label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent-composer__chip-remove {
  display: grid;
  place-items: center;
  width: 15px;
  height: 15px;
  padding: 0;
  border: 0;
  border-radius: 50%;
  background: transparent;
  color: inherit;
  font-size: 12px;
  line-height: 1;
  cursor: pointer;
}

.agent-composer__chip-remove:hover {
  background: var(--agent-accent-soft, rgba(37, 99, 235, 0.18));
}

.agent-composer__field {
  border: 1px solid var(--agent-border, #dfe3ea);
  border-radius: var(--agent-radius, 10px);
  background: var(--agent-surface, #f7f8fa);
  transition: border-color 120ms ease, box-shadow 120ms ease;
}

.agent-composer__field:focus-within {
  border-color: var(--agent-accent, #2563eb);
  box-shadow: 0 0 0 2px var(--agent-accent-soft, rgba(37, 99, 235, 0.12));
}

.agent-composer__field.is-disabled {
  opacity: 0.65;
}

.agent-composer__textarea {
  display: block;
  width: 100%;
  min-height: 40px;
  padding: 8px 10px 2px;
  border: 0;
  outline: 0;
  background: transparent;
  color: inherit;
  font: inherit;
  font-size: 13px;
  line-height: 1.5;
  resize: none;
  overflow-y: hidden;
}

.agent-composer__textarea::placeholder {
  color: var(--agent-muted, #657083);
}

.agent-composer__footer {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 4px 6px 6px;
}

.agent-composer__reasoning {
  position: relative;
  display: inline-flex;
  align-items: center;
  flex: none;
}

.agent-composer__reasoning-select {
  appearance: none;
  height: 24px;
  padding: 0 22px 0 8px;
  border: 1px solid var(--agent-border, #dfe3ea);
  border-radius: 999px;
  background: var(--agent-bg, #ffffff);
  color: var(--agent-muted, #657083);
  font: inherit;
  font-size: 10.5px;
  font-weight: 600;
  cursor: pointer;
}

.agent-composer__reasoning-select:focus-visible {
  outline: 2px solid var(--agent-accent, #2563eb);
  outline-offset: 1px;
}

.agent-composer__reasoning-select:disabled {
  cursor: not-allowed;
}

.agent-composer__reasoning-chevron {
  position: absolute;
  right: 6px;
  width: 12px;
  height: 12px;
  color: var(--agent-muted, #657083);
  pointer-events: none;
}

.agent-composer__hint {
  min-width: 0;
  margin-left: auto;
  overflow: hidden;
  color: var(--agent-muted, #657083);
  font-size: 10px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent-composer__action {
  display: grid;
  place-items: center;
  width: 28px;
  height: 28px;
  flex: none;
  padding: 0;
  border: 0;
  border-radius: 50%;
  background: var(--agent-accent, #2563eb);
  color: var(--agent-accent-contrast, #ffffff);
  cursor: pointer;
  transition: background 120ms ease, opacity 120ms ease;
}

.agent-composer__action svg {
  width: 15px;
  height: 15px;
}

.agent-composer__action:hover:not(:disabled) {
  background: var(--agent-accent-hover, #1d4ed8);
}

.agent-composer__action:focus-visible {
  outline: 2px solid var(--agent-accent, #2563eb);
  outline-offset: 2px;
}

.agent-composer__action:disabled {
  cursor: not-allowed;
  opacity: 0.4;
}

.agent-composer__action.is-stop {
  background: var(--agent-danger-soft, rgba(220, 38, 38, 0.12));
  color: var(--agent-danger, #dc2626);
}

.agent-composer__action.is-stop:hover {
  background: var(--agent-danger-soft-strong, rgba(220, 38, 38, 0.2));
}

.agent-composer__sr-only {
  position: absolute;
  width: 1px;
  height: 1px;
  padding: 0;
  margin: -1px;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
  border: 0;
}

@media (max-width: 360px) {
  .agent-composer__hint {
    display: none;
  }
}
</style>
