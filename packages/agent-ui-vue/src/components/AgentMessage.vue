<script setup lang="ts">
import { computed } from "vue";
import {
  formatAgentToolName,
  isToolPart,
} from "@dailypaper/agent-ui-core";
import type {
  AgentDynamicToolPart,
  AgentMessagePart,
  AgentUIMessage,
} from "@dailypaper/agent-ui-core";
import {
  formatAgentUiLabel,
  resolveAgentUiLabels,
  type AgentUiLabels,
} from "../labels";
import type {
  AgentHighlightActionPayload,
  AgentToolActionPayload,
  AgentToolRendererRegistry,
} from "../types";
import AgentToolPart from "./AgentToolPart.vue";

const props = defineProps<{
  message: AgentUIMessage;
  labels?: Partial<AgentUiLabels>;
  toolRenderers?: AgentToolRendererRegistry;
  toolTitles?: Record<string, string>;
}>();

const emit = defineEmits<{
  (event: "approve", payload: AgentToolActionPayload): void;
  (event: "reject", payload: AgentToolActionPayload): void;
  (event: "keep", payload: AgentHighlightActionPayload): void;
  (event: "discard", payload: AgentHighlightActionPayload): void;
}>();

const resolvedLabels = computed(() => resolveAgentUiLabels(props.labels));

const roleLabel = computed(() => {
  const labels = resolvedLabels.value;
  if (props.message.role === "user") return labels.roleUser;
  if (props.message.role === "system") return labels.roleSystem;
  return labels.roleAssistant;
});

const messageError = computed(() => {
  const value = props.message.metadata?.errorText;
  return typeof value === "string" && value.trim() ? value.trim() : "";
});

function asRecord(value: unknown): Record<string, unknown> | undefined {
  return typeof value === "object" && value !== null && !Array.isArray(value)
    ? value as Record<string, unknown>
    : undefined;
}

function asString(value: unknown): string | undefined {
  return typeof value === "string" && value.trim() ? value.trim() : undefined;
}

function isHttpUrl(value: unknown): value is string {
  return typeof value === "string" && /^https?:\/\//i.test(value);
}

function isImagePreview(part: Extract<AgentMessagePart, { type: "file" }>): boolean {
  return Boolean(part.previewUrl && part.mediaType.toLowerCase().startsWith("image/"));
}

function formatSourcePage(pageIndex: number): string {
  return formatAgentUiLabel(resolvedLabels.value.sourcePage, { page: pageIndex + 1 });
}

function partKey(part: AgentMessagePart, index: number): string {
  switch (part.type) {
    case "text":
      return `text-${part.id ?? index}`;
    case "reasoning":
      return `reasoning-${part.id ?? index}`;
    case "file":
      return `file-${part.artifactId ?? part.filename ?? index}`;
    case "source-document":
      return `source-${part.sourceId}`;
    case "dynamic-tool":
      return `tool-${part.toolCallId}`;
    case "step-start":
      return `step-${index}`;
  }
}

function rendererFor(part: AgentDynamicToolPart) {
  return props.toolRenderers?.[part.toolName];
}

function toolTitle(part: AgentDynamicToolPart): string | undefined {
  return props.toolTitles?.[part.toolName];
}

function isActionPayload(value: unknown): value is AgentToolActionPayload {
  const record = asRecord(value);
  return Boolean(record && asRecord(record.part) && asString(record.toolCallId));
}

function isHighlightPayload(value: unknown): value is AgentHighlightActionPayload {
  const record = asRecord(value);
  return Boolean(record && asString(record.annotationId) && isActionPayload(value));
}

function normalizeActionPayload(part: AgentDynamicToolPart, payload?: unknown): AgentToolActionPayload {
  if (isActionPayload(payload)) return payload;
  const normalized: AgentToolActionPayload = {
    part,
    toolCallId: part.toolCallId,
  };
  if (part.approval?.id) normalized.approvalId = part.approval.id;
  return normalized;
}

function pendingAnnotationId(part: AgentDynamicToolPart): string | undefined {
  if (part.toolName !== "highlight_passage") return undefined;
  const output = asRecord(part.output);
  if (!output) return undefined;
  const annotation = asRecord(output.annotation);
  return asString(output.annotationId) ?? (annotation ? asString(annotation.id) : undefined);
}

function normalizeHighlightPayload(part: AgentDynamicToolPart, payload?: unknown): AgentHighlightActionPayload {
  if (isHighlightPayload(payload)) return payload;
  return {
    ...normalizeActionPayload(part, payload),
    annotationId: pendingAnnotationId(part) ?? "",
  };
}

function forwardApprove(part: AgentDynamicToolPart, payload?: unknown): void {
  emit("approve", normalizeActionPayload(part, payload));
}

function forwardReject(part: AgentDynamicToolPart, payload?: unknown): void {
  emit("reject", normalizeActionPayload(part, payload));
}

function forwardKeep(part: AgentDynamicToolPart, payload?: unknown): void {
  emit("keep", normalizeHighlightPayload(part, payload));
}

function forwardDiscard(part: AgentDynamicToolPart, payload?: unknown): void {
  emit("discard", normalizeHighlightPayload(part, payload));
}

interface ToolSlotHandlers {
  approve: (payload?: unknown) => void;
  reject: (payload?: unknown) => void;
  keep: (payload?: unknown) => void;
  discard: (payload?: unknown) => void;
}

function toolSlotHandlers(part: AgentDynamicToolPart): ToolSlotHandlers {
  return {
    approve: (payload?: unknown) => forwardApprove(part, payload),
    reject: (payload?: unknown) => forwardReject(part, payload),
    keep: (payload?: unknown) => forwardKeep(part, payload),
    discard: (payload?: unknown) => forwardDiscard(part, payload),
  };
}
</script>

<template>
  <article
    class="agent-message"
    :class="`is-${message.role}`"
    :data-message-id="message.id"
  >
    <header class="agent-message__header">
      <span class="agent-message__role">{{ roleLabel }}</span>
    </header>

    <div class="agent-message__parts">
      <template v-for="(part, index) in message.parts" :key="partKey(part, index)">
        <div
          v-if="part.type === 'text'"
          class="agent-message__text"
          :class="{ 'is-streaming': part.state === 'streaming' }"
        >{{ part.text }}</div>

        <details
          v-else-if="part.type === 'reasoning'"
          class="agent-reasoning"
          :class="{ 'is-streaming': part.state === 'streaming' }"
        >
          <summary class="agent-reasoning__summary">
            {{ part.state === "streaming" ? resolvedLabels.reasoningStreamingTitle : resolvedLabels.reasoningTitle }}
          </summary>
          <div class="agent-reasoning__body">{{ part.text }}</div>
        </details>

        <div v-else-if="part.type === 'file'" class="agent-message__card agent-message__file">
          <img
            v-if="isImagePreview(part)"
            :src="part.previewUrl"
            :alt="part.filename ?? resolvedLabels.fileLabel"
            class="agent-message__preview"
          >
          <div class="agent-message__card-body">
            <a
              v-if="isHttpUrl(part.url)"
              class="agent-message__card-title"
              :href="part.url"
              target="_blank"
              rel="noopener noreferrer"
            >{{ part.filename ?? resolvedLabels.fileLabel }}</a>
            <span v-else class="agent-message__card-title">{{ part.filename ?? resolvedLabels.fileLabel }}</span>
            <span class="agent-message__card-meta">
              {{ part.mediaType }}<template v-if="part.artifactId"> · {{ part.artifactId }}</template>
            </span>
          </div>
        </div>

        <div v-else-if="part.type === 'source-document'" class="agent-message__card agent-message__source">
          <span class="agent-message__source-badge">{{ resolvedLabels.sourceLabel }}</span>
          <div class="agent-message__card-body">
            <a
              v-if="isHttpUrl(part.url)"
              class="agent-message__card-title"
              :href="part.url"
              target="_blank"
              rel="noopener noreferrer"
            >{{ part.title ?? part.sourceId }}</a>
            <span v-else class="agent-message__card-title">{{ part.title ?? part.sourceId }}</span>
            <span v-if="part.pageIndex !== undefined || part.mediaType" class="agent-message__card-meta">
              <template v-if="part.pageIndex !== undefined">{{ formatSourcePage(part.pageIndex) }}</template>
              <template v-if="part.pageIndex !== undefined && part.mediaType"> · </template>
              <template v-if="part.mediaType">{{ part.mediaType }}</template>
            </span>
          </div>
        </div>

        <template v-else-if="isToolPart(part)">
          <slot
            v-if="$slots.tool"
            name="tool"
            :part="part"
            :message="message"
            :labels="resolvedLabels"
            v-bind="toolSlotHandlers(part)"
          />
          <component
            :is="rendererFor(part)"
            v-else-if="rendererFor(part)"
            :part="part"
            :message="message"
            :labels="resolvedLabels"
            :tool-title="toolTitle(part) ?? formatAgentToolName(part.toolName)"
            @approve="forwardApprove(part, $event)"
            @reject="forwardReject(part, $event)"
            @keep="forwardKeep(part, $event)"
            @discard="forwardDiscard(part, $event)"
          />
          <AgentToolPart
            v-else
            :part="part"
            :labels="resolvedLabels"
            :title="toolTitle(part)"
            @approve="forwardApprove(part, $event)"
            @reject="forwardReject(part, $event)"
            @keep="forwardKeep(part, $event)"
            @discard="forwardDiscard(part, $event)"
          />
        </template>

        <div v-else-if="part.type === 'step-start'" class="agent-message__step" aria-hidden="true" />
      </template>
    </div>

    <p v-if="messageError" class="agent-message__error" role="alert">{{ messageError }}</p>
  </article>
</template>

<style scoped>
.agent-message {
  display: grid;
  gap: 5px;
  padding: 7px 0;
  color: var(--agent-text, #1c2430);
  font-family: var(--agent-font, inherit);
}

.agent-message__header {
  display: flex;
  align-items: center;
}

.agent-message__role {
  color: var(--agent-muted, #657083);
  font-size: 10.5px;
  font-weight: 700;
  letter-spacing: 0.05em;
  text-transform: uppercase;
}

.agent-message__parts {
  display: grid;
  gap: 7px;
  min-width: 0;
}

.agent-message.is-user .agent-message__parts {
  justify-self: end;
  max-width: 92%;
  padding: 8px 11px;
  border-radius: var(--agent-radius, 10px);
  background: var(--agent-accent-soft, rgba(37, 99, 235, 0.1));
}

.agent-message__text {
  font-size: 13px;
  line-height: 1.55;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.agent-message__text.is-streaming::after {
  display: inline-block;
  width: 4px;
  height: 1em;
  margin-left: 2px;
  border-radius: 1px;
  background: currentColor;
  vertical-align: -0.12em;
  content: "";
  animation: agent-ui-blink 1s steps(2, start) infinite;
}

.agent-reasoning {
  border-left: 2px solid var(--agent-border, #dfe3ea);
  padding-left: 9px;
  color: var(--agent-muted, #657083);
  font-size: 12px;
}

.agent-reasoning__summary {
  cursor: pointer;
  font-weight: 600;
  line-height: 1.5;
  user-select: none;
}

.agent-reasoning__summary:hover {
  color: var(--agent-text, #1c2430);
}

.agent-reasoning__body {
  margin-top: 4px;
  line-height: 1.5;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.agent-reasoning.is-streaming .agent-reasoning__summary {
  color: var(--agent-accent, #2563eb);
}

.agent-message__card {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  padding: 7px 8px;
  border: 1px solid var(--agent-border, #dfe3ea);
  border-radius: var(--agent-radius, 10px);
  background: var(--agent-surface, #f7f8fa);
}

.agent-message__preview {
  width: 64px;
  height: 48px;
  flex: none;
  border-radius: var(--agent-radius-sm, 6px);
  object-fit: cover;
  background: var(--agent-surface-hover, #eef1f5);
}

.agent-message__card-body {
  display: grid;
  gap: 2px;
  min-width: 0;
}

.agent-message__card-title {
  overflow: hidden;
  color: var(--agent-text, #1c2430);
  font-size: 12px;
  font-weight: 600;
  text-decoration: none;
  text-overflow: ellipsis;
  white-space: nowrap;
}

a.agent-message__card-title:hover {
  color: var(--agent-accent, #2563eb);
  text-decoration: underline;
}

.agent-message__card-meta {
  overflow: hidden;
  color: var(--agent-muted, #657083);
  font-size: 10.5px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent-message__source-badge {
  flex: none;
  padding: 2px 6px;
  border-radius: 999px;
  background: var(--agent-accent-soft, rgba(37, 99, 235, 0.1));
  color: var(--agent-accent, #2563eb);
  font-size: 10px;
  font-weight: 700;
}

.agent-message__step {
  height: 1px;
  background: var(--agent-border, #dfe3ea);
}

.agent-message__error {
  margin: 2px 0 0;
  padding: 7px 9px;
  border-radius: var(--agent-radius-sm, 6px);
  background: var(--agent-danger-soft, rgba(220, 38, 38, 0.1));
  color: var(--agent-danger, #dc2626);
  font-size: 12px;
  line-height: 1.45;
  overflow-wrap: anywhere;
}

@keyframes agent-ui-blink {
  to {
    visibility: hidden;
  }
}

@media (prefers-reduced-motion: reduce) {
  .agent-message__text.is-streaming::after {
    animation: none;
  }
}
</style>
