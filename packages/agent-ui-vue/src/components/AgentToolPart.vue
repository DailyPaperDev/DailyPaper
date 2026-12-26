<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { formatAgentToolName } from "@dailypaper/agent-ui-core";
import type { AgentDynamicToolPart } from "@dailypaper/agent-ui-core";
import {
  AGENT_TOOL_STATE_LABEL_FIELDS,
  resolveAgentUiLabels,
  type AgentUiLabels,
} from "../labels";
import type {
  AgentHighlightActionPayload,
  AgentToolActionPayload,
} from "../types";

const props = withDefaults(defineProps<{
  part: AgentDynamicToolPart;
  labels?: Partial<AgentUiLabels>;
  title?: string;
  defaultOpen?: boolean;
  disabled?: boolean;
}>(), {
  defaultOpen: false,
  disabled: false,
});

const emit = defineEmits<{
  (event: "approve", payload: AgentToolActionPayload): void;
  (event: "reject", payload: AgentToolActionPayload): void;
  (event: "keep", payload: AgentHighlightActionPayload): void;
  (event: "discard", payload: AgentHighlightActionPayload): void;
}>();

const resolvedLabels = computed(() => resolveAgentUiLabels(props.labels));
const expanded = ref(props.defaultOpen);

watch(() => props.part.toolCallId, () => {
  expanded.value = props.defaultOpen;
});

const displayTitle = computed(() => props.title ?? formatAgentToolName(props.part.toolName));

const stateLabel = computed(() => {
  const key = AGENT_TOOL_STATE_LABEL_FIELDS[props.part.state];
  return key ? resolvedLabels.value[key] : resolvedLabels.value.toolStateUnknown;
});

function asRecord(value: unknown): Record<string, unknown> | undefined {
  return typeof value === "object" && value !== null && !Array.isArray(value)
    ? value as Record<string, unknown>
    : undefined;
}

function asString(value: unknown): string | undefined {
  return typeof value === "string" && value.trim() ? value.trim() : undefined;
}

function prettyValue(value: unknown): string {
  if (value === undefined) return "";
  if (typeof value === "string") {
    const trimmed = value.trim();
    if (!trimmed) return "";
    try {
      const parsed: unknown = JSON.parse(trimmed);
      if (parsed !== null && typeof parsed === "object") return JSON.stringify(parsed, null, 2);
      return value;
    } catch {
      return value;
    }
  }
  try {
    return JSON.stringify(value, null, 2) ?? String(value);
  } catch {
    return String(value);
  }
}

const inputText = computed(() => prettyValue(props.part.input));
const outputText = computed(() => prettyValue(props.part.output));
const hasDetails = computed(() => Boolean(
  inputText.value || outputText.value || props.part.errorText || props.part.approval,
));

const pendingHighlight = computed<AgentHighlightActionPayload | null>(() => {
  if (props.part.toolName !== "highlight_passage") return null;
  const output = asRecord(props.part.output);
  if (!output || output.status !== "pending") return null;
  const annotation = asRecord(output.annotation);
  const annotationId = asString(output.annotationId) ?? (annotation ? asString(annotation.id) : undefined);
  if (!annotationId) return null;
  return {
    part: props.part,
    toolCallId: props.part.toolCallId,
    annotationId,
  };
});

function toggle(): void {
  expanded.value = !expanded.value;
}

function actionPayload(): AgentToolActionPayload {
  const payload: AgentToolActionPayload = {
    part: props.part,
    toolCallId: props.part.toolCallId,
  };
  if (props.part.approval?.id) payload.approvalId = props.part.approval.id;
  return payload;
}

function approve(payload?: unknown): void {
  emit("approve", isActionPayload(payload) ? payload : actionPayload());
}

function reject(payload?: unknown): void {
  emit("reject", isActionPayload(payload) ? payload : actionPayload());
}

function keep(payload?: unknown): void {
  const next = pendingHighlight.value;
  if (!next) return;
  emit("keep", isHighlightPayload(payload) ? payload : next);
}

function discard(payload?: unknown): void {
  const next = pendingHighlight.value;
  if (!next) return;
  emit("discard", isHighlightPayload(payload) ? payload : next);
}

function isActionPayload(value: unknown): value is AgentToolActionPayload {
  const record = asRecord(value);
  return Boolean(record && asRecord(record.part) && asString(record.toolCallId));
}

function isHighlightPayload(value: unknown): value is AgentHighlightActionPayload {
  const record = asRecord(value);
  return Boolean(record && asString(record.annotationId) && isActionPayload(value));
}
</script>

<template>
  <article
    class="agent-tool"
    :class="[
      `is-${part.state}`,
      { 'is-expanded': expanded, 'is-pending-highlight': Boolean(pendingHighlight) },
    ]"
    :data-tool-name="part.toolName"
    :data-tool-call-id="part.toolCallId"
  >
    <slot
      v-if="$slots.renderer"
      name="renderer"
      :part="part"
      :labels="resolvedLabels"
      :expanded="expanded"
      :toggle="toggle"
      :approve="approve"
      :reject="reject"
      :keep="keep"
      :discard="discard"
    />
    <template v-else>
      <div class="agent-tool__header">
        <button
          type="button"
          class="agent-tool__toggle"
          :aria-expanded="expanded ? 'true' : 'false'"
          :title="expanded ? resolvedLabels.toolHideDetails : resolvedLabels.toolShowDetails"
          @click="toggle"
        >
          <svg class="agent-tool__chevron" :class="{ 'is-open': expanded }" viewBox="0 0 16 16" aria-hidden="true">
            <path d="M6 3.5 10.5 8 6 12.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
          <span class="agent-tool__title">{{ displayTitle }}</span>
        </button>
        <span class="agent-tool__status" :class="`is-${part.state}`">{{ stateLabel }}</span>
      </div>

      <div v-if="expanded" class="agent-tool__body">
        <template v-if="hasDetails">
          <section v-if="inputText" class="agent-tool__section">
            <div class="agent-tool__section-label">{{ resolvedLabels.toolArguments }}</div>
            <pre class="agent-tool__code">{{ inputText }}</pre>
          </section>
          <section v-if="outputText" class="agent-tool__section">
            <div class="agent-tool__section-label">{{ resolvedLabels.toolOutput }}</div>
            <pre class="agent-tool__code">{{ outputText }}</pre>
          </section>
          <section v-if="part.errorText" class="agent-tool__section is-error">
            <div class="agent-tool__section-label">{{ resolvedLabels.toolError }}</div>
            <p class="agent-tool__error" role="alert">{{ part.errorText }}</p>
          </section>
        </template>
        <p v-else class="agent-tool__empty">{{ resolvedLabels.toolNoDetails }}</p>
        <slot name="details" :part="part" :labels="resolvedLabels" />
      </div>

      <div v-if="pendingHighlight" class="agent-tool__actions">
        <span class="agent-tool__action-note">{{ resolvedLabels.toolPendingHighlight }}</span>
        <button
          type="button"
          class="agent-tool__action is-primary"
          :disabled="disabled"
          @click="keep"
        >
          {{ resolvedLabels.toolKeep }}
        </button>
        <button
          type="button"
          class="agent-tool__action is-danger"
          :disabled="disabled"
          @click="discard"
        >
          {{ resolvedLabels.toolDiscard }}
        </button>
      </div>
      <div v-else-if="part.state === 'approval-requested'" class="agent-tool__actions">
        <button
          type="button"
          class="agent-tool__action is-primary"
          :disabled="disabled"
          @click="approve"
        >
          {{ resolvedLabels.toolApprove }}
        </button>
        <button
          type="button"
          class="agent-tool__action is-danger"
          :disabled="disabled"
          @click="reject"
        >
          {{ resolvedLabels.toolReject }}
        </button>
      </div>
      <div
        v-else-if="part.state === 'approval-responded' && part.approval?.approved !== undefined"
        class="agent-tool__approval-result"
        :class="{ 'is-approved': part.approval.approved }"
      >
        {{ part.approval.approved ? resolvedLabels.toolApproved : resolvedLabels.toolRejected }}
      </div>
    </template>
  </article>
</template>

<style scoped>
.agent-tool {
  margin: 8px 0;
  border: 1px solid var(--agent-border, #dfe3ea);
  border-radius: var(--agent-radius, 10px);
  background: var(--agent-surface, #f7f8fa);
  color: var(--agent-text, #1c2430);
  font-family: var(--agent-font, inherit);
  overflow: hidden;
  transition: border-color 120ms ease, background 120ms ease;
}

.agent-tool.is-pending-highlight {
  border-color: var(--agent-warning, #b45309);
  background: var(--agent-warning-soft, rgba(180, 83, 9, 0.09));
}

.agent-tool.is-output-error {
  border-color: var(--agent-danger, #dc2626);
}

.agent-tool__header {
  display: flex;
  align-items: center;
  gap: 8px;
  min-height: 34px;
  padding: 4px 8px 4px 6px;
}

.agent-tool__toggle {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  min-width: 0;
  flex: 1;
  padding: 4px 5px;
  border: 0;
  border-radius: var(--agent-radius-sm, 6px);
  background: transparent;
  color: inherit;
  font: inherit;
  font-size: 12.5px;
  font-weight: 600;
  text-align: left;
  cursor: pointer;
}

.agent-tool__toggle:hover {
  background: var(--agent-surface-hover, #eef1f5);
}

.agent-tool__toggle:focus-visible,
.agent-tool__action:focus-visible {
  outline: 2px solid var(--agent-accent, #2563eb);
  outline-offset: 1px;
}

.agent-tool__chevron {
  width: 14px;
  height: 14px;
  flex: none;
  transition: transform 120ms ease;
}

.agent-tool__chevron.is-open {
  transform: rotate(90deg);
}

.agent-tool__title {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent-tool__status {
  flex: none;
  padding: 2px 7px;
  border-radius: 999px;
  background: var(--agent-surface-hover, #eef1f5);
  color: var(--agent-muted, #657083);
  font-size: 10.5px;
  line-height: 1.5;
  white-space: nowrap;
}

.agent-tool__status.is-output-available {
  background: var(--agent-success-soft, rgba(21, 128, 61, 0.12));
  color: var(--agent-success, #15803d);
}

.agent-tool__status.is-output-error {
  background: var(--agent-danger-soft, rgba(220, 38, 38, 0.1));
  color: var(--agent-danger, #dc2626);
}

.agent-tool__status.is-approval-requested,
.agent-tool__status.is-input-streaming {
  background: var(--agent-warning-soft, rgba(180, 83, 9, 0.12));
  color: var(--agent-warning, #b45309);
}

.agent-tool__body {
  display: grid;
  gap: 8px;
  padding: 4px 10px 10px;
  border-top: 1px solid var(--agent-border, #dfe3ea);
}

.agent-tool__section {
  display: grid;
  gap: 4px;
}

.agent-tool__section-label {
  color: var(--agent-muted, #657083);
  font-size: 10.5px;
  font-weight: 600;
  letter-spacing: 0.02em;
  text-transform: uppercase;
}

.agent-tool__code {
  margin: 0;
  padding: 8px 9px;
  border: 1px solid var(--agent-border, #dfe3ea);
  border-radius: var(--agent-radius-sm, 6px);
  background: var(--agent-code-bg, #f1f3f6);
  color: var(--agent-text, #1c2430);
  font-family: var(--agent-mono, ui-monospace, SFMono-Regular, Menlo, Consolas, monospace);
  font-size: 11.5px;
  line-height: 1.5;
  max-height: 220px;
  overflow: auto;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.agent-tool__error {
  margin: 0;
  padding: 8px 9px;
  border-radius: var(--agent-radius-sm, 6px);
  background: var(--agent-danger-soft, rgba(220, 38, 38, 0.1));
  color: var(--agent-danger, #dc2626);
  font-size: 12px;
  line-height: 1.45;
  overflow-wrap: anywhere;
}

.agent-tool__empty {
  margin: 4px 0 0;
  color: var(--agent-muted, #657083);
  font-size: 12px;
}

.agent-tool__actions {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
  padding: 6px 10px 9px;
  border-top: 1px solid var(--agent-border, #dfe3ea);
}

.agent-tool__action-note {
  margin-right: auto;
  color: var(--agent-warning, #b45309);
  font-size: 11px;
  font-weight: 600;
}

.agent-tool__action {
  padding: 5px 10px;
  border: 1px solid var(--agent-border, #dfe3ea);
  border-radius: var(--agent-radius-sm, 6px);
  background: var(--agent-bg, #ffffff);
  color: var(--agent-text, #1c2430);
  font: inherit;
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
}

.agent-tool__action:hover:not(:disabled) {
  background: var(--agent-surface-hover, #eef1f5);
}

.agent-tool__action:disabled {
  cursor: not-allowed;
  opacity: 0.55;
}

.agent-tool__action.is-primary {
  border-color: transparent;
  background: var(--agent-accent, #2563eb);
  color: var(--agent-accent-contrast, #ffffff);
}

.agent-tool__action.is-primary:hover:not(:disabled) {
  background: var(--agent-accent-hover, #1d4ed8);
}

.agent-tool__action.is-danger {
  color: var(--agent-danger, #dc2626);
}

.agent-tool__approval-result {
  padding: 6px 10px 8px;
  border-top: 1px solid var(--agent-border, #dfe3ea);
  color: var(--agent-danger, #dc2626);
  font-size: 11.5px;
  font-weight: 600;
}

.agent-tool__approval-result.is-approved {
  color: var(--agent-success, #15803d);
}
</style>
