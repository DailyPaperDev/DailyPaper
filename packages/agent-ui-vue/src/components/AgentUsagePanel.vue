<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, useId, watch } from "vue";
import type { AgentTokenUsage } from "@dailypaper/agent-ui-core";
import {
  agentUsageCacheHitPercent,
  agentUsageTotal,
  formatAgentExactTokenCount,
  formatAgentUiLabel,
  formatAgentUsageSummary,
  type AgentUiLabels,
} from "../labels";

const props = defineProps<{
  usage: AgentTokenUsage;
  labels: AgentUiLabels;
  model?: string;
}>();

const open = ref(false);
const rootRef = ref<HTMLSpanElement | null>(null);
const triggerRef = ref<HTMLButtonElement | null>(null);
const panelRef = ref<HTMLDivElement | null>(null);
const panelStyle = ref<Record<string, string>>({});
const panelId = `agent-usage-${useId().replace(/[^\w-]/g, "")}`;

function nonNegativeNumber(value: unknown): number | undefined {
  return typeof value === "number" && Number.isFinite(value) && value >= 0 ? value : undefined;
}

const summary = computed(() => formatAgentUsageSummary(props.usage, props.labels));
const total = computed(() => agentUsageTotal(props.usage));
const input = computed(() => nonNegativeNumber(props.usage.inputTokens));
const cachedInput = computed(() => nonNegativeNumber(props.usage.cachedInputTokens));
const cacheWrite = computed(() => nonNegativeNumber(props.usage.cacheCreationInputTokens));
const output = computed(() => nonNegativeNumber(props.usage.outputTokens));
const reasoning = computed(() => nonNegativeNumber(props.usage.reasoningTokens));
const cacheHit = computed(() => agentUsageCacheHitPercent(props.usage));
const uncachedInput = computed(() => {
  const inputTokens = input.value;
  if (inputTokens === undefined) return undefined;
  return Math.max(0, inputTokens - (cachedInput.value ?? 0));
});

function formatCount(value: number): string {
  return formatAgentUiLabel(props.labels.tokenCount, {
    count: formatAgentExactTokenCount(value),
  });
}

function updatePosition(): void {
  const trigger = triggerRef.value;
  if (!trigger) return;
  const rect = trigger.getBoundingClientRect();
  const viewportWidth = window.innerWidth || 1024;
  const viewportHeight = window.innerHeight || 768;
  const margin = 12;
  const gap = 8;
  const width = Math.min(440, Math.max(300, viewportWidth - margin * 2));
  const left = Math.min(
    Math.max(margin, rect.left),
    Math.max(margin, viewportWidth - margin - width),
  );
  const spaceAbove = rect.top - margin - gap;
  const spaceBelow = viewportHeight - rect.bottom - margin - gap;
  const placeAbove = spaceAbove >= 160 || spaceAbove >= spaceBelow;
  const style: Record<string, string> = {
    left: `${Math.round(left)}px`,
    width: `${Math.round(width)}px`,
    maxHeight: `${Math.round(Math.max(120, placeAbove ? spaceAbove : spaceBelow))}px`,
  };
  if (placeAbove) style.bottom = `${Math.round(viewportHeight - rect.top + gap)}px`;
  else style.top = `${Math.round(rect.bottom + gap)}px`;
  panelStyle.value = style;
}

function closePanel(restoreFocus = false): void {
  if (!open.value) return;
  open.value = false;
  if (restoreFocus) triggerRef.value?.focus();
}

function togglePanel(): void {
  open.value = !open.value;
}

function onDocumentPointerDown(event: PointerEvent): void {
  const target = event.target;
  if (!(target instanceof Node)) return;
  if (rootRef.value?.contains(target) || panelRef.value?.contains(target)) return;
  closePanel();
}

function onDocumentClick(event: MouseEvent): void {
  const target = event.target;
  if (!(target instanceof Node)) return;
  if (rootRef.value?.contains(target) || panelRef.value?.contains(target)) return;
  closePanel();
}

function onDocumentKeyDown(event: KeyboardEvent): void {
  if (event.key !== "Escape") return;
  event.preventDefault();
  event.stopPropagation();
  closePanel(true);
}

function removeOpenListeners(): void {
  window.removeEventListener("resize", updatePosition);
  window.removeEventListener("scroll", updatePosition, true);
  document.removeEventListener("pointerdown", onDocumentPointerDown, true);
  document.removeEventListener("click", onDocumentClick, true);
  document.removeEventListener("keydown", onDocumentKeyDown, true);
}

watch(open, (isOpen) => {
  if (!isOpen) {
    removeOpenListeners();
    return;
  }
  void nextTick(updatePosition);
  window.addEventListener("resize", updatePosition);
  window.addEventListener("scroll", updatePosition, true);
  document.addEventListener("pointerdown", onDocumentPointerDown, true);
  document.addEventListener("click", onDocumentClick, true);
  document.addEventListener("keydown", onDocumentKeyDown, true);
});

onBeforeUnmount(removeOpenListeners);
</script>

<template>
  <span ref="rootRef" class="agent-message__usage">
    <button
      ref="triggerRef"
      type="button"
      class="agent-message__usage-trigger"
      aria-haspopup="dialog"
      :aria-expanded="open ? 'true' : 'false'"
      :aria-controls="open ? panelId : undefined"
      :aria-label="summary"
      @click.stop="togglePanel"
    >
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <ellipse cx="8" cy="3.5" rx="4.5" ry="2" fill="none" stroke="currentColor" stroke-width="1.2" />
        <path d="M3.5 3.5v4.5c0 1.1 2 2 4.5 2s4.5-.9 4.5-2V3.5M3.5 8v4.5c0 1.1 2 2 4.5 2s4.5-.9 4.5-2V8" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" />
      </svg>
      <span class="agent-message__usage-label">{{ summary }}</span>
    </button>
  </span>

  <Teleport to="body">
    <Transition name="agent-usage-panel">
      <div
        v-if="open"
        :id="panelId"
        ref="panelRef"
        class="agent-message__usage-panel"
        role="dialog"
        :aria-label="labels.usageDialogTitle"
        :style="panelStyle"
      >
        <div class="agent-message__usage-panel-header">
          <span class="agent-message__usage-panel-title">
            <svg viewBox="0 0 16 16" aria-hidden="true">
              <ellipse cx="8" cy="3.5" rx="4.5" ry="2" fill="none" stroke="currentColor" stroke-width="1.2" />
              <path d="M3.5 3.5v4.5c0 1.1 2 2 4.5 2s4.5-.9 4.5-2V3.5M3.5 8v4.5c0 1.1 2 2 4.5 2s4.5-.9 4.5-2V8" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" />
            </svg>
            {{ labels.usageDialogTitle }}
          </span>
          <span v-if="total !== undefined" class="agent-message__usage-panel-total">
            {{ formatCount(total) }}
          </span>
        </div>
        <div class="agent-message__usage-panel-rule" aria-hidden="true" />
        <dl class="agent-message__usage-panel-details">
          <template v-if="model">
            <dt>{{ labels.usageModelLabel }}</dt>
            <dd class="agent-message__usage-panel-route">{{ model }}</dd>
          </template>
          <template v-if="cacheHit !== undefined">
            <dt>{{ labels.usageCacheHitLabel }}</dt>
            <dd>{{ cacheHit }}%</dd>
          </template>
          <template v-if="uncachedInput !== undefined">
            <dt>{{ labels.usageUncachedInputLabel }}</dt>
            <dd>{{ formatCount(uncachedInput) }}</dd>
          </template>
          <template v-if="cachedInput !== undefined">
            <dt>{{ labels.usageCachedInputLabel }}</dt>
            <dd>{{ formatCount(cachedInput) }}</dd>
          </template>
          <template v-if="cacheWrite !== undefined">
            <dt>{{ labels.usageCacheWriteLabel }}</dt>
            <dd>{{ formatCount(cacheWrite) }}</dd>
          </template>
          <template v-if="output !== undefined || reasoning !== undefined">
            <dt>{{ labels.usageOutputLabel }}</dt>
            <dd>
              <template v-if="output !== undefined">{{ formatCount(output) }}</template>
              <span v-if="reasoning !== undefined" class="agent-message__usage-panel-reasoning">
                {{ formatAgentUiLabel(labels.usageReasoningInline, { tokens: formatCount(reasoning) }) }}
              </span>
            </dd>
          </template>
        </dl>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
.agent-message__usage {
  display: inline-flex;
  min-width: 0;
}

.agent-message__usage-trigger {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  min-width: 0;
  height: 28px;
  padding: 4px 6px;
  border: 0;
  border-radius: var(--agent-radius-sm, 6px);
  background: transparent;
  color: var(--agent-muted, #657083);
  font: inherit;
  font-size: 12px;
  font-variant-numeric: tabular-nums;
  line-height: 20px;
  white-space: nowrap;
  cursor: pointer;
  transition: background 140ms ease, color 140ms ease;
}

.agent-message__usage-trigger svg {
  width: 15px;
  height: 15px;
  flex: none;
}

.agent-message__usage-label {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
}

.agent-message__usage-trigger:hover,
.agent-message__usage-trigger[aria-expanded="true"] {
  background: var(--agent-surface-hover, #eef1f5);
  color: var(--agent-text, #1c2430);
}

.agent-message__usage-trigger:focus-visible {
  outline: 2px solid var(--agent-accent, #2563eb);
  outline-offset: 1px;
}

.agent-message__usage-panel {
  position: fixed;
  z-index: 1100;
  box-sizing: border-box;
  min-width: min(300px, calc(100vw - 24px));
  max-width: min(440px, calc(100vw - 24px));
  padding: 14px 16px;
  overflow-x: hidden;
  overflow-y: auto;
  border: 1px solid var(--line, #dfe3ea);
  border-radius: 13px;
  background: var(--paper, #ffffff);
  box-shadow: 0 12px 30px rgba(15, 23, 42, 0.18);
  color: var(--ink, #1c2430);
  font-family: var(--sans, inherit);
  font-size: 12px;
  line-height: 18px;
  cursor: default;
}

.agent-message__usage-panel-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  color: var(--ink, #1c2430);
  font-weight: 550;
}

.agent-message__usage-panel-title {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}

.agent-message__usage-panel-title svg {
  width: 14px;
  height: 14px;
  flex: none;
}

.agent-message__usage-panel-total {
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.agent-message__usage-panel-rule {
  margin: 8px 0 10px;
  border-top: 1px solid var(--line, #dfe3ea);
  opacity: 0.72;
}

.agent-message__usage-panel-details {
  display: grid;
  grid-template-columns: minmax(76px, auto) minmax(0, 1fr);
  gap: 6px 16px;
  margin: 0;
  color: var(--muted, #657083);
}

.agent-message__usage-panel-details dt,
.agent-message__usage-panel-details dd {
  min-width: 0;
  margin: 0;
}

.agent-message__usage-panel-details dd {
  color: var(--ink, #1c2430);
  font-variant-numeric: tabular-nums;
  text-align: right;
}

.agent-message__usage-panel-route {
  overflow-wrap: anywhere;
}

.agent-message__usage-panel-reasoning {
  margin-left: 4px;
  color: var(--muted, #657083);
  white-space: nowrap;
}

.agent-usage-panel-enter-active,
.agent-usage-panel-leave-active {
  transition: opacity 120ms ease, transform 120ms cubic-bezier(0.22, 1, 0.36, 1);
}

.agent-usage-panel-enter-from,
.agent-usage-panel-leave-to {
  opacity: 0;
  transform: translateY(4px) scale(0.985);
}

@media (max-width: 480px) {
  .agent-message__usage-trigger {
    justify-content: center;
    width: 28px;
    padding: 4px;
  }

  .agent-message__usage-label {
    display: none;
  }
}

@media (prefers-reduced-motion: reduce) {
  .agent-message__usage-trigger,
  .agent-usage-panel-enter-active,
  .agent-usage-panel-leave-active {
    transition: none;
  }

  .agent-usage-panel-enter-from,
  .agent-usage-panel-leave-to {
    transform: none;
  }
}
</style>
