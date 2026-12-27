<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { formatAgentToolName } from "@dailypaper/agent-ui-core";
import type {
  AgentDynamicToolPart,
  AgentSnapshotRect,
} from "@dailypaper/agent-ui-core";
import {
  AGENT_TOOL_STATE_LABEL_FIELDS,
  formatAgentUiLabel,
  resolveAgentUiLabels,
  type AgentUiLabels,
} from "../labels";
import type {
  AgentHighlightActionPayload,
  AgentSourceFocusPayload,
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
  (event: "focus-source", payload: AgentSourceFocusPayload): void;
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

function finiteNumber(value: unknown): number | undefined {
  return typeof value === "number" && Number.isFinite(value) ? value : undefined;
}

function snapshotRectFromUnknown(value: unknown): AgentSnapshotRect | undefined {
  const record = asRecord(value);
  if (record) {
    const x = finiteNumber(record.x);
    const y = finiteNumber(record.y);
    const width = finiteNumber(record.width);
    const height = finiteNumber(record.height);
    if (
      x !== undefined
      && y !== undefined
      && width !== undefined
      && height !== undefined
      && width >= 0
      && height >= 0
    ) {
      return { x, y, width, height };
    }
  }
  if (!Array.isArray(value) || value.length < 4) return undefined;
  const x0 = finiteNumber(value[0]);
  const y0 = finiteNumber(value[1]);
  const x1 = finiteNumber(value[2]);
  const y1 = finiteNumber(value[3]);
  if (x0 === undefined || y0 === undefined || x1 === undefined || y1 === undefined) {
    return undefined;
  }
  const minX = Math.min(x0, x1);
  const minY = Math.min(y0, y1);
  const maxX = Math.max(x0, x1);
  const maxY = Math.max(y0, y1);
  return { x: minX, y: minY, width: maxX - minX, height: maxY - minY };
}

function quadsBoundingRect(value: unknown): AgentSnapshotRect | undefined {
  if (!Array.isArray(value)) return undefined;
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const quad of value) {
    if (!Array.isArray(quad) || quad.length < 8) continue;
    for (let index = 0; index + 1 < quad.length; index += 2) {
      const x = finiteNumber(quad[index]);
      const y = finiteNumber(quad[index + 1]);
      if (x === undefined || y === undefined) continue;
      if (x < minX) minX = x;
      if (y < minY) minY = y;
      if (x > maxX) maxX = x;
      if (y > maxY) maxY = y;
    }
  }
  if (!Number.isFinite(minX) || !Number.isFinite(minY) || !Number.isFinite(maxX) || !Number.isFinite(maxY)) {
    return undefined;
  }
  return { x: minX, y: minY, width: maxX - minX, height: maxY - minY };
}

function pendingHighlightPage(
  output: Record<string, unknown>,
  annotation: Record<string, unknown> | undefined,
): number | undefined {
  for (const value of [output.pageIndex, annotation?.pageIndex]) {
    const page = finiteNumber(value);
    if (page !== undefined && page >= 0) return Math.floor(page);
  }
  for (const value of [output.pageNumber, annotation?.pageNumber]) {
    const page = finiteNumber(value);
    if (page !== undefined && page >= 1) return Math.floor(page - 1);
  }
  return undefined;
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

const pendingHighlightTarget = computed<AgentSourceFocusPayload | null>(() => {
  if (!pendingHighlight.value) return null;
  const output = asRecord(props.part.output);
  if (!output) return null;
  const annotation = asRecord(output.annotation);
  const pageIndex = pendingHighlightPage(output, annotation);
  if (pageIndex === undefined) return null;
  const target: AgentSourceFocusPayload = { pageIndex, kind: "passage" };
  const rect = snapshotRectFromUnknown(output.bbox)
    ?? quadsBoundingRect(output.quads)
    ?? quadsBoundingRect(annotation?.quads);
  if (rect) target.rect = rect;
  const quote = asString(annotation?.quote) ?? asString(output.quote);
  if (quote) target.quote = quote;
  return target;
});

const pendingHighlightJumpLabel = computed(() => {
  const target = pendingHighlightTarget.value;
  if (!target) return resolvedLabels.value.toolPendingHighlight;
  return formatAgentUiLabel(resolvedLabels.value.sourceJumpPassage, {
    page: target.pageIndex + 1,
  });
});

function focusPendingHighlight(): void {
  const target = pendingHighlightTarget.value;
  if (target) emit("focus-source", target);
}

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
      {
        'is-expanded': expanded,
        'is-running': part.state === 'input-streaming' || part.state === 'input-available',
        'is-pending-highlight': Boolean(pendingHighlight),
      },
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

      <Transition name="agent-tool-body">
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
      </Transition>

      <div v-if="pendingHighlight" class="agent-tool__actions">
        <button
          type="button"
          class="agent-tool__action-note"
          :class="{ 'is-jumpable': Boolean(pendingHighlightTarget) }"
          :disabled="!pendingHighlightTarget"
          :aria-label="pendingHighlightJumpLabel"
          :title="pendingHighlightJumpLabel"
          @click="focusPendingHighlight"
        >
          <svg class="agent-tool__action-note-icon" viewBox="0 0 16 16" aria-hidden="true">
            <circle cx="8" cy="8" r="2.75" fill="none" stroke="currentColor" stroke-width="1.4" />
            <path d="M8 2.25v2M8 11.75v2M2.25 8h2M11.75 8h2" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
          </svg>
          <span>{{ resolvedLabels.toolPendingHighlight }}</span>
          <span v-if="pendingHighlightTarget" class="agent-tool__action-note-hint">
            {{ resolvedLabels.toolPendingHighlightJump }}
          </span>
          <svg v-if="pendingHighlightTarget" class="agent-tool__action-note-arrow" viewBox="0 0 16 16" aria-hidden="true">
            <path d="M4.5 11.5 11.5 4.5M6 4.5h5.5V10" fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </button>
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
  position: relative;
  display: flex;
  flex-direction: column;
  min-width: 0;
  overflow: visible;
  margin: 0;
  color: var(--agent-text, #1c2430);
  font-family: var(--agent-font, inherit);
}

.agent-tool.is-pending-highlight {
  border-radius: 12px;
  background: color-mix(in srgb, var(--agent-surface, #f7f8fa) 72%, transparent);
}

.agent-tool__header {
  position: sticky;
  top: 0;
  z-index: 2;
  display: flex;
  align-items: center;
  gap: 8px;
  box-sizing: border-box;
  min-width: 0;
  min-height: 32px;
  padding: 4px 0;
  background: var(--agent-bg, #ffffff);
}

.agent-tool__toggle {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  flex: 1;
  height: 24px;
  padding: 0;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--agent-muted, #657083);
  font: inherit;
  font-size: 13px;
  font-weight: 400;
  line-height: 24px;
  text-align: left;
  cursor: pointer;
  transition: color 100ms ease;
}

.agent-tool__toggle:hover {
  color: var(--agent-text, #1c2430);
}

.agent-tool__toggle:focus-visible,
.agent-tool__action:focus-visible {
  outline: none;
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--agent-accent, #2563eb) 58%, transparent);
}

.agent-tool__chevron {
  box-sizing: border-box;
  width: 16px;
  height: 16px;
  flex: none;
  padding: 2px;
  color: currentColor;
  transition: transform 160ms cubic-bezier(0.22, 1, 0.36, 1);
}

.agent-tool__chevron.is-open {
  transform: rotate(90deg);
}

.agent-tool__title {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent-tool.is-running .agent-tool__title {
  background: linear-gradient(
    90deg,
    var(--agent-muted, #657083),
    var(--agent-text, #1c2430),
    var(--agent-muted, #657083)
  );
  background-size: 200% 100%;
  color: transparent;
  -webkit-background-clip: text;
  background-clip: text;
  animation: agent-tool-title-shimmer 1.8s linear infinite;
}

.agent-tool__status {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  flex: none;
  padding: 0;
  border-radius: 0;
  background: transparent;
  color: var(--agent-muted, #657083);
  font-size: 11px;
  font-weight: 500;
  line-height: 18px;
  white-space: nowrap;
  transition: color 160ms ease;
}

.agent-tool__status::before {
  width: 5px;
  height: 5px;
  flex: none;
  border-radius: 50%;
  background: currentColor;
  content: "";
}

.agent-tool__status.is-output-available {
  color: var(--agent-success, #15803d);
}

.agent-tool__status.is-output-error {
  color: var(--agent-danger, #dc2626);
}

.agent-tool__status.is-approval-requested,
.agent-tool__status.is-input-streaming,
.agent-tool__status.is-input-available {
  color: var(--agent-warning, #b45309);
}

.agent-tool__status.is-approval-requested {
  animation: agent-tool-status-blink 1.8s ease-in-out infinite;
}

.agent-tool.is-running .agent-tool__status::before {
  width: 6px;
  height: 6px;
  border: 1.5px solid color-mix(in srgb, currentColor 28%, transparent);
  border-top-color: currentColor;
  background: transparent;
  animation: agent-tool-spin 0.78s linear infinite;
}

.agent-tool__body {
  display: grid;
  gap: 8px;
  min-width: 0;
  padding: 4px 0 4px 22px;
}

.agent-tool-body-enter-active,
.agent-tool-body-leave-active {
  max-height: 680px;
  overflow: hidden;
  transition: opacity 180ms ease, transform 200ms cubic-bezier(0.22, 1, 0.36, 1), max-height 220ms ease;
}

.agent-tool-body-enter-from,
.agent-tool-body-leave-to {
  max-height: 0;
  opacity: 0;
  transform: translateY(-5px);
}

.agent-tool__section {
  display: grid;
  gap: 4px;
}

.agent-tool__section-label {
  color: var(--agent-muted, #657083);
  font-size: 11px;
  font-weight: 500;
  letter-spacing: 0.02em;
  text-transform: uppercase;
}

.agent-tool__code {
  margin: 0;
  padding: 10px 12px;
  border: 0.5px solid var(--agent-border, #dfe3ea);
  border-radius: 12px;
  background: var(--agent-code-bg, #f1f3f6);
  color: var(--agent-text, #1c2430);
  font-family: var(--agent-mono, ui-monospace, SFMono-Regular, Menlo, Consolas, monospace);
  font-size: 11.5px;
  line-height: 1.55;
  max-height: 260px;
  overflow: auto;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  scrollbar-color: transparent transparent;
  scrollbar-width: thin;
  transition: scrollbar-color 160ms ease;
}

.agent-tool__code:hover,
.agent-tool__code:focus-within {
  scrollbar-color: var(--agent-scrollbar-thumb, rgba(100, 116, 139, 0.35)) transparent;
}

.agent-tool__error {
  margin: 0;
  padding: 8px 10px;
  border-radius: 9px;
  background: var(--agent-danger-soft, rgba(220, 38, 38, 0.1));
  color: var(--agent-danger, #dc2626);
  font-size: 12px;
  line-height: 1.45;
  overflow-wrap: anywhere;
}

.agent-tool__empty {
  margin: 0;
  color: var(--agent-muted, #657083);
  font-size: 12px;
  line-height: 18px;
}

.agent-tool__actions {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
  padding: 4px 0 6px 22px;
  animation: agent-tool-actions-in 240ms cubic-bezier(0.22, 1, 0.36, 1) both;
}

.agent-tool__action-note {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  min-height: 28px;
  margin-right: auto;
  padding: 0 6px;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--agent-warning, #b45309);
  font: inherit;
  font-size: 11.5px;
  font-weight: 500;
  line-height: 24px;
  cursor: default;
  transition: background 120ms ease, color 120ms ease;
}

.agent-tool__action-note.is-jumpable {
  cursor: pointer;
}

.agent-tool__action-note.is-jumpable:hover {
  background: var(--agent-surface-hover, #eef1f5);
  color: var(--agent-text, #1c2430);
}

.agent-tool__action-note:focus-visible {
  outline: none;
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--agent-accent, #2563eb) 58%, transparent);
}

.agent-tool__action-note:disabled {
  opacity: 1;
}

.agent-tool__action-note-icon,
.agent-tool__action-note-arrow {
  width: 14px;
  height: 14px;
  flex: none;
}

.agent-tool__action-note-hint {
  color: var(--agent-text, #1c2430);
  font-size: 10.5px;
  font-weight: 600;
  opacity: 0.72;
  white-space: nowrap;
}

.agent-tool__action-note.is-jumpable:hover .agent-tool__action-note-hint {
  opacity: 1;
}

.agent-tool__action {
  min-height: 28px;
  padding: 0 10px;
  border: 0.5px solid var(--agent-border, #dfe3ea);
  border-radius: 8px;
  background: var(--agent-bg, #ffffff);
  color: var(--agent-text, #1c2430);
  font: inherit;
  font-size: 12px;
  font-weight: 500;
  cursor: pointer;
  transition: background 120ms ease, border-color 120ms ease, transform 120ms ease;
}

.agent-tool__action:hover:not(:disabled) {
  background: var(--agent-surface-hover, #eef1f5);
}

.agent-tool__action:active:not(:disabled) {
  transform: scale(0.97);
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
  border-color: color-mix(in srgb, var(--agent-danger, #dc2626) 24%, var(--agent-border, #dfe3ea));
  color: var(--agent-danger, #dc2626);
}

.agent-tool__action.is-danger:hover:not(:disabled) {
  background: var(--agent-danger-soft, rgba(220, 38, 38, 0.1));
}

.agent-tool.is-pending-highlight .agent-tool__action-note {
  color: var(--agent-muted, #657083);
}

.agent-tool.is-pending-highlight .agent-tool__action-note.is-jumpable:hover {
  color: var(--agent-text, #1c2430);
}

.agent-tool.is-pending-highlight .agent-tool__action.is-primary {
  border-color: color-mix(in srgb, var(--agent-border, #dfe3ea) 72%, var(--agent-text, #1c2430) 28%);
  background: var(--agent-bg, #ffffff);
  color: var(--agent-text, #1c2430);
  font-weight: 600;
}

.agent-tool.is-pending-highlight .agent-tool__action.is-primary:hover:not(:disabled) {
  background: var(--agent-surface-hover, #eef1f5);
}

.agent-tool.is-pending-highlight .agent-tool__action.is-danger {
  background: var(--agent-bg, #ffffff);
}

.agent-tool__approval-result {
  padding: 4px 0 6px 22px;
  color: var(--agent-danger, #dc2626);
  font-size: 11.5px;
  font-weight: 500;
  animation: agent-tool-actions-in 220ms cubic-bezier(0.22, 1, 0.36, 1) both;
}

.agent-tool__approval-result.is-approved {
  color: var(--agent-success, #15803d);
}

@keyframes agent-tool-spin {
  to {
    transform: rotate(360deg);
  }
}

@keyframes agent-tool-status-blink {
  0%, 100% {
    opacity: 1;
  }
  50% {
    opacity: 0.55;
  }
}

@keyframes agent-tool-title-shimmer {
  0% {
    background-position: 200% 0;
  }
  100% {
    background-position: -200% 0;
  }
}

@keyframes agent-tool-actions-in {
  from {
    opacity: 0;
    transform: translateY(-4px);
  }
  to {
    opacity: 1;
    transform: translateY(0);
  }
}

@media (prefers-reduced-motion: reduce) {
  .agent-tool,
  .agent-tool__toggle,
  .agent-tool__chevron,
  .agent-tool__status,
  .agent-tool__action-note,
  .agent-tool__action,
  .agent-tool__code,
  .agent-tool-body-enter-active,
  .agent-tool-body-leave-active {
    transition: none;
  }

  .agent-tool.is-running .agent-tool__title,
  .agent-tool__status,
  .agent-tool__status::before,
  .agent-tool__actions,
  .agent-tool__approval-result {
    animation: none;
  }

  .agent-tool.is-running .agent-tool__title {
    background: none;
    color: inherit;
  }
}
</style>
