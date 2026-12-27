<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import type { AgentUIMessage } from "@dailypaper/agent-ui-core";
import { resolveAgentUiLabels, type AgentUiLabels } from "../labels";
import type {
  AgentHighlightActionPayload,
  AgentSourceFocusPayload,
  AgentToolActionPayload,
  AgentToolRendererRegistry,
} from "../types";
import AgentMessage from "./AgentMessage.vue";

const props = withDefaults(defineProps<{
  messages: AgentUIMessage[];
  busy?: boolean;
  labels?: Partial<AgentUiLabels>;
  toolRenderers?: AgentToolRendererRegistry;
  toolTitles?: Record<string, string>;
  autoScroll?: boolean;
  columnWidth?: number | null;
  resizable?: boolean;
}>(), {
  busy: false,
  autoScroll: true,
  columnWidth: null,
  resizable: false,
});

const emit = defineEmits<{
  (event: "approve", payload: AgentToolActionPayload): void;
  (event: "reject", payload: AgentToolActionPayload): void;
  (event: "keep", payload: AgentHighlightActionPayload): void;
  (event: "discard", payload: AgentHighlightActionPayload): void;
  (event: "focus-source", payload: AgentSourceFocusPayload): void;
  (event: "column-width-change", width: number): void;
  (event: "column-width-reset"): void;
}>();

const resolvedLabels = computed(() => resolveAgentUiLabels(props.labels));
const scroller = ref<HTMLElement | null>(null);
const columnRef = ref<HTMLElement | null>(null);
const composerRef = ref<HTMLElement | null>(null);
const composerHeight = ref(0);
const atBottom = ref(true);
let pinnedToBottom = true;
let composerObserver: ResizeObserver | null = null;
let columnResizeStart: { clientX: number; width: number } | null = null;

const MIN_COLUMN_WIDTH = 320;
const MAX_COLUMN_WIDTH = 1200;
const DEFAULT_COLUMN_WIDTH = 748;
const COLUMN_VIEWPORT_GUTTER = 32;

function columnWidthCapacity(): number {
  const element = scroller.value;
  if (!element) return MAX_COLUMN_WIDTH;
  const available = element.clientWidth - COLUMN_VIEWPORT_GUTTER;
  if (!Number.isFinite(available) || available <= 0) return MAX_COLUMN_WIDTH;
  return Math.max(1, Math.min(MAX_COLUMN_WIDTH, Math.floor(available)));
}

function clampColumnWidth(value: number): number {
  const max = columnWidthCapacity();
  const min = Math.min(MIN_COLUMN_WIDTH, max);
  if (!Number.isFinite(value)) return Math.min(max, Math.max(min, DEFAULT_COLUMN_WIDTH));
  return Math.round(Math.min(max, Math.max(min, value)));
}

const columnStyle = computed(() => {
  if (!props.resizable || props.columnWidth === null || !Number.isFinite(props.columnWidth)) return {};
  return {
    width: `${clampColumnWidth(props.columnWidth)}px`,
    maxWidth: "100%",
  };
});

function startColumnResize(event: PointerEvent): void {
  if (!props.resizable || event.button > 0) return;
  event.preventDefault();
  const measured = columnRef.value?.getBoundingClientRect().width ?? 0;
  const initialWidth = props.columnWidth !== null && Number.isFinite(props.columnWidth)
    ? clampColumnWidth(props.columnWidth)
    : Number.isFinite(measured) && measured > 0
      ? clampColumnWidth(measured)
      : DEFAULT_COLUMN_WIDTH;
  columnResizeStart = { clientX: event.clientX, width: initialWidth };
  document.documentElement.classList.add("agent-column-resizing");
  window.addEventListener("pointermove", onColumnResizeMove);
  window.addEventListener("pointerup", stopColumnResize);
  window.addEventListener("pointercancel", stopColumnResize);
}

function onColumnResizeMove(event: PointerEvent): void {
  if (!columnResizeStart) return;
  const delta = event.clientX - columnResizeStart.clientX;
  emit("column-width-change", clampColumnWidth(columnResizeStart.width + delta));
}

function stopColumnResize(): void {
  columnResizeStart = null;
  document.documentElement.classList.remove("agent-column-resizing");
  window.removeEventListener("pointermove", onColumnResizeMove);
  window.removeEventListener("pointerup", stopColumnResize);
  window.removeEventListener("pointercancel", stopColumnResize);
}

function resetColumnWidth(): void {
  if (!props.resizable) return;
  emit("column-width-reset");
}

function measureComposer(): void {
  const element = composerRef.value;
  if (!element) {
    composerHeight.value = 0;
    return;
  }
  const height = element.getBoundingClientRect().height;
  composerHeight.value = Number.isFinite(height) && height > 0 ? Math.round(height) : 0;
}

function updatePinnedState(): void {
  const element = scroller.value;
  if (!element) return;
  const distance = element.scrollHeight - element.scrollTop - element.clientHeight;
  pinnedToBottom = distance <= 80;
  atBottom.value = pinnedToBottom;
}

function scrollToBottom(force = false, smooth = force): void {
  const element = scroller.value;
  if (!element) return;
  if (!force && (!props.autoScroll || !pinnedToBottom)) return;
  let behavior: ScrollBehavior = "auto";
  if (smooth) {
    const distance = element.scrollHeight - element.scrollTop - element.clientHeight;
    if (distance > 0 && distance <= 1600) behavior = "smooth";
  }
  if (typeof element.scrollTo === "function") {
    element.scrollTo({ top: element.scrollHeight, behavior });
  } else {
    element.scrollTop = element.scrollHeight;
  }
  pinnedToBottom = true;
  atBottom.value = true;
}

watch(() => props.messages.length, (nextLength, previousLength) => {
  if (nextLength <= previousLength) return;
  pinnedToBottom = true;
  atBottom.value = true;
  scrollToBottom(true);
  measureComposer();
}, { flush: "post" });

watch(() => props.messages, () => {
  scrollToBottom();
}, { flush: "post" });

watch(() => props.busy, (busy) => {
  if (busy) void nextTick(() => scrollToBottom());
});

onMounted(() => {
  void nextTick(() => {
    scrollToBottom(true);
    measureComposer();
  });
  if (typeof ResizeObserver !== "undefined") {
    composerObserver = new ResizeObserver(() => measureComposer());
    if (composerRef.value) composerObserver.observe(composerRef.value);
  }
});

onBeforeUnmount(() => {
  composerObserver?.disconnect();
  composerObserver = null;
  stopColumnResize();
});

watch(() => [props.resizable, props.columnWidth] as const, ([resizable, width]) => {
  if (!resizable || width === null) stopColumnResize();
});

function forwardApprove(payload: AgentToolActionPayload): void {
  emit("approve", payload);
}

function forwardReject(payload: AgentToolActionPayload): void {
  emit("reject", payload);
}

function forwardKeep(payload: AgentHighlightActionPayload): void {
  emit("keep", payload);
}

function forwardDiscard(payload: AgentHighlightActionPayload): void {
  emit("discard", payload);
}

function forwardFocusSource(payload: AgentSourceFocusPayload): void {
  emit("focus-source", payload);
}

defineExpose({ scrollToBottom, updatePinnedState });
</script>

<template>
  <section class="agent-conversation" :aria-label="resolvedLabels.conversationLabel">
    <header v-if="$slots.header" class="agent-conversation__header">
      <slot name="header" />
    </header>

    <div
      class="agent-conversation__viewport"
      :style="{ '--agent-composer-height': `${composerHeight}px` }"
    >
      <div
        ref="scroller"
        class="agent-conversation__scroller"
        @scroll.passive="updatePinnedState"
      >
        <div
          ref="columnRef"
          class="agent-conversation__column"
          :class="{ 'is-empty': messages.length === 0 }"
          :style="columnStyle"
        >
          <div v-if="messages.length === 0" class="agent-conversation__empty">
            <slot name="empty" :labels="resolvedLabels">
              <div class="agent-conversation__empty-icon" aria-hidden="true">
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path d="M12 2.8 14.3 9.7 21.2 12l-6.9 2.3L12 21.2 9.7 14.3 2.8 12l6.9-2.3Z" fill="currentColor" />
                </svg>
              </div>
              <h3 class="agent-conversation__empty-title">{{ resolvedLabels.emptyTitle }}</h3>
              <p class="agent-conversation__empty-description">{{ resolvedLabels.emptyDescription }}</p>
            </slot>
          </div>

          <div
            v-else
            class="agent-conversation__messages"
            role="log"
            aria-live="polite"
            :aria-busy="busy ? 'true' : 'false'"
            :aria-label="resolvedLabels.conversationLabel"
          >
            <template v-for="message in messages" :key="message.id">
              <AgentMessage
                v-if="!$slots.tool"
                v-memo="[message, resolvedLabels, toolRenderers, toolTitles]"
                :message="message"
                :labels="resolvedLabels"
                :tool-renderers="toolRenderers"
                :tool-titles="toolTitles"
                @approve="forwardApprove"
                @reject="forwardReject"
                @keep="forwardKeep"
                @discard="forwardDiscard"
                @focus-source="forwardFocusSource"
              />
              <AgentMessage
                v-else
                v-memo="[message, resolvedLabels, toolRenderers, toolTitles, $slots.tool]"
                :message="message"
                :labels="resolvedLabels"
                :tool-renderers="toolRenderers"
                :tool-titles="toolTitles"
                @approve="forwardApprove"
                @reject="forwardReject"
                @keep="forwardKeep"
                @discard="forwardDiscard"
                @focus-source="forwardFocusSource"
              >
                <template #tool="scope">
                  <slot name="tool" v-bind="scope" />
                </template>
              </AgentMessage>
            </template>
          </div>

          <div v-if="busy" class="agent-conversation__busy" role="status" aria-live="polite">
            <span class="agent-conversation__dots" aria-hidden="true"><i /><i /><i /></span>
            <span class="agent-conversation__busy-text">{{ resolvedLabels.streaming }}</span>
          </div>

          <footer
            v-if="$slots.composer"
            ref="composerRef"
            class="agent-conversation__composer"
            :class="{ 'is-hero': messages.length === 0 }"
          >
            <slot name="composer" :hero="messages.length === 0" />
          </footer>

          <div
            v-if="resizable"
            class="agent-conversation__column-resizer"
            role="separator"
            aria-orientation="vertical"
            tabindex="0"
            :aria-label="resolvedLabels.conversationResize"
            :title="resolvedLabels.conversationResize"
            @pointerdown="startColumnResize"
            @dblclick="resetColumnWidth"
          ></div>
        </div>
      </div>

      <Transition name="agent-scroll-button">
        <button
          v-if="messages.length > 0 && !atBottom"
          type="button"
          class="agent-conversation__scroll-bottom"
          :aria-label="resolvedLabels.scrollToBottom"
          :title="resolvedLabels.scrollToBottom"
          @click="scrollToBottom(true)"
        >
          <svg viewBox="0 0 16 16" aria-hidden="true">
            <path d="M8 3.5v8M4.8 8.8 8 12l3.2-3.2" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </button>
      </Transition>
    </div>
  </section>
</template>

<style scoped>
.agent-conversation {
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
  height: 100%;
  background: var(--agent-bg, #ffffff);
  color: var(--agent-text, #1c2430);
  font-family: var(--agent-font, inherit);
}

.agent-conversation__header {
  flex: none;
  padding: 10px 14px;
  border-bottom: 1px solid var(--agent-border, #dfe3ea);
  background: color-mix(in srgb, var(--agent-bg, #ffffff) 92%, transparent);
}

.agent-conversation__viewport {
  position: relative;
  display: flex;
  flex: 1;
  min-height: 0;
  min-width: 0;
}

.agent-conversation__scroller {
  flex: 1;
  min-width: 0;
  min-height: 0;
  overflow-y: auto;
  padding: 16px 16px 0;
  scrollbar-color: transparent transparent;
  scrollbar-width: thin;
  transition: scrollbar-color 180ms ease;
}

.agent-conversation__scroller:hover,
.agent-conversation__scroller:focus-within {
  scrollbar-color: var(--agent-scrollbar-thumb, rgba(100, 116, 139, 0.35)) transparent;
}

.agent-conversation__scroller::-webkit-scrollbar {
  width: 5px;
}

.agent-conversation__scroller::-webkit-scrollbar-track {
  background: transparent;
}

.agent-conversation__scroller::-webkit-scrollbar-thumb {
  border-radius: 999px;
  background: transparent;
  transition: background 180ms ease;
}

.agent-conversation__scroller:hover::-webkit-scrollbar-thumb,
.agent-conversation__scroller:focus-within::-webkit-scrollbar-thumb {
  background: var(--agent-scrollbar-thumb, rgba(100, 116, 139, 0.35));
}

.agent-conversation__column {
  position: relative;
  display: flex;
  flex-direction: column;
  width: 100%;
  max-width: 748px;
  min-width: 0;
  min-height: 100%;
  margin: 0 auto;
}

.agent-conversation__column-resizer {
  position: absolute;
  top: 0;
  right: 0;
  bottom: 0;
  z-index: 5;
  width: 8px;
  cursor: col-resize;
  touch-action: none;
  background: transparent;
}

.agent-conversation__column-resizer::after {
  position: absolute;
  top: 50%;
  left: 50%;
  width: 2px;
  height: 44px;
  border-radius: 999px;
  background: var(--agent-muted, #657083);
  content: "";
  opacity: 0.28;
  transform: translate(-50%, -50%);
  transition: height 140ms ease, opacity 140ms ease, background-color 140ms ease;
}

.agent-conversation__column-resizer:hover::after,
.agent-conversation__column-resizer:focus-visible::after {
  height: 64px;
  background: var(--agent-accent, #2563eb);
  opacity: 0.9;
}

.agent-conversation__column-resizer:focus-visible {
  border-radius: 6px;
  outline: 2px solid color-mix(in srgb, var(--agent-accent, #2563eb) 55%, transparent);
  outline-offset: -2px;
}

:global(html.agent-column-resizing),
:global(html.agent-column-resizing *) {
  cursor: col-resize !important;
  user-select: none !important;
}

.agent-conversation__column.is-empty {
  justify-content: center;
  padding-bottom: 32px;
}

.agent-conversation__messages {
  display: flex;
  flex-direction: column;
  gap: 16px;
  min-width: 0;
}

.agent-conversation__empty {
  position: relative;
  display: flex;
  flex-direction: column;
  align-items: center;
  padding: 8px 16px 24px;
  text-align: center;
}

.agent-conversation__empty-icon {
  position: relative;
  z-index: 1;
  display: grid;
  place-items: center;
  width: 40px;
  height: 40px;
  margin-bottom: 12px;
  border-radius: 13px;
  background: var(--agent-accent-soft, rgba(37, 99, 235, 0.1));
  color: var(--agent-accent, #2563eb);
  animation: agent-empty-float 4.8s ease-in-out infinite;
}

.agent-conversation__empty-icon svg {
  width: 20px;
  height: 20px;
}

.agent-conversation__empty-title {
  position: relative;
  z-index: 1;
  margin: 0 0 6px;
  font-size: 16px;
  font-weight: 600;
  letter-spacing: -0.01em;
  animation: agent-empty-copy-in 360ms cubic-bezier(0.22, 1, 0.36, 1) 80ms both;
}

.agent-conversation__empty-description {
  position: relative;
  z-index: 1;
  max-width: 320px;
  margin: 0;
  color: var(--agent-muted, #657083);
  font-size: 13px;
  line-height: 20px;
  animation: agent-empty-copy-in 360ms cubic-bezier(0.22, 1, 0.36, 1) 140ms both;
}

.agent-conversation__busy {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 8px 0 4px;
  color: var(--agent-muted, #657083);
  font-size: 12px;
  animation: agent-busy-in 220ms ease both;
}

.agent-conversation__busy-text {
  background: linear-gradient(
    90deg,
    var(--agent-muted, #657083),
    color-mix(in srgb, var(--agent-accent, #2563eb) 72%, var(--agent-muted, #657083)),
    var(--agent-muted, #657083)
  );
  background-size: 200% 100%;
  color: transparent;
  -webkit-background-clip: text;
  background-clip: text;
  animation: agent-busy-shimmer 1.8s linear infinite;
}

.agent-conversation__dots {
  display: inline-flex;
  gap: 3px;
}

.agent-conversation__dots i {
  width: 4px;
  height: 4px;
  border-radius: 50%;
  background: currentColor;
  animation: agent-conversation-pulse 1.15s ease-in-out infinite;
}

.agent-conversation__dots i:nth-child(2) {
  animation-delay: 0.15s;
}

.agent-conversation__dots i:nth-child(3) {
  animation-delay: 0.3s;
}

.agent-conversation__composer {
  flex: none;
  position: sticky;
  bottom: 0;
  z-index: 3;
  margin-top: auto;
  padding: 16px 0 12px;
  background: linear-gradient(
    180deg,
    color-mix(in srgb, var(--agent-bg, #ffffff) 0%, transparent) 0,
    var(--agent-bg, #ffffff) 16px
  );
}

.agent-conversation__composer.is-hero {
  position: static;
  margin-top: 0;
  padding: 0;
  background: transparent;
}

.agent-conversation__scroll-bottom {
  position: absolute;
  bottom: calc(var(--agent-composer-height, 0px) + 12px);
  left: 50%;
  z-index: 4;
  display: grid;
  place-items: center;
  width: 30px;
  height: 30px;
  padding: 0;
  border: 1px solid var(--agent-border, #dfe3ea);
  border-radius: 50%;
  background: color-mix(in srgb, var(--agent-bg, #ffffff) 88%, transparent);
  color: var(--agent-text, #1c2430);
  box-shadow: 0 8px 22px -12px rgba(15, 23, 42, 0.45);
  backdrop-filter: blur(8px);
  cursor: pointer;
  transform: translateX(-50%);
  transition: transform 160ms cubic-bezier(0.22, 1, 0.36, 1), box-shadow 180ms ease, border-color 160ms ease, background 160ms ease;
}

.agent-conversation__scroll-bottom svg {
  width: 14px;
  height: 14px;
}

.agent-conversation__scroll-bottom:hover {
  border-color: color-mix(in srgb, var(--agent-accent, #2563eb) 38%, var(--agent-border, #dfe3ea));
  background: var(--agent-bg, #ffffff);
  box-shadow: 0 10px 24px -12px rgba(15, 23, 42, 0.55);
  transform: translateX(-50%) translateY(-2px) scale(1.04);
}

.agent-conversation__scroll-bottom:active {
  transform: translateX(-50%) scale(0.94);
}

.agent-conversation__scroll-bottom:focus-visible {
  outline: 2px solid var(--agent-accent, #2563eb);
  outline-offset: 2px;
}

.agent-scroll-button-enter-active,
.agent-scroll-button-leave-active {
  transition: opacity 180ms ease, transform 200ms cubic-bezier(0.22, 1, 0.36, 1);
}

.agent-scroll-button-enter-from,
.agent-scroll-button-leave-to {
  opacity: 0;
  transform: translateX(-50%) translateY(8px) scale(0.86);
}

@keyframes agent-conversation-pulse {
  0%, 80%, 100% {
    opacity: 0.35;
    transform: translateY(0);
  }
  40% {
    opacity: 1;
    transform: translateY(-2px);
  }
}

@keyframes agent-empty-float {
  0%, 100% {
    transform: translateY(0) rotate(0deg);
  }
  50% {
    transform: translateY(-5px) rotate(2deg);
  }
}

@keyframes agent-empty-copy-in {
  from {
    opacity: 0;
    transform: translateY(8px);
  }
  to {
    opacity: 1;
    transform: translateY(0);
  }
}

@keyframes agent-busy-in {
  from {
    opacity: 0;
    transform: translateY(-3px);
  }
  to {
    opacity: 1;
    transform: translateY(0);
  }
}

@keyframes agent-busy-shimmer {
  from {
    background-position: 200% 0;
  }
  to {
    background-position: -200% 0;
  }
}

@media (prefers-reduced-motion: reduce) {
  .agent-conversation__dots i,
  .agent-conversation__empty-icon,
  .agent-conversation__empty-title,
  .agent-conversation__empty-description,
  .agent-conversation__busy,
  .agent-conversation__busy-text {
    animation: none;
  }

  .agent-conversation__scroll-bottom,
  .agent-scroll-button-enter-active,
  .agent-scroll-button-leave-active,
  .agent-conversation__column-resizer::after {
    transition: none;
  }
}
</style>
