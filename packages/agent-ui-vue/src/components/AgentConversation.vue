<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import type { AgentUIMessage } from "@dailypaper/agent-ui-core";
import {
  formatAgentElapsedDuration,
  formatAgentUiLabel,
  resolveAgentUiLabels,
  type AgentUiLabels,
} from "../labels";
import type {
  AgentArtifactSaveHandler,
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
  hasMore?: boolean;
  loadingOlder?: boolean;
  followUpQuestions?: string[];
  followUpLoading?: boolean;
  saveArtifact?: AgentArtifactSaveHandler;
}>(), {
  busy: false,
  autoScroll: true,
  columnWidth: null,
  resizable: false,
  hasMore: false,
  loadingOlder: false,
  followUpQuestions: () => [],
  followUpLoading: false,
});

const emit = defineEmits<{
  (event: "approve", payload: AgentToolActionPayload): void;
  (event: "reject", payload: AgentToolActionPayload): void;
  (event: "keep", payload: AgentHighlightActionPayload): void;
  (event: "discard", payload: AgentHighlightActionPayload): void;
  (event: "focus-source", payload: AgentSourceFocusPayload): void;
  (event: "column-width-change", width: number): void;
  (event: "column-width-reset"): void;
  (event: "load-older"): void;
  (event: "select-follow-up", question: string): void;
}>();

const resolvedLabels = computed(() => resolveAgentUiLabels(props.labels));
const scroller = ref<HTMLElement | null>(null);
const viewportRef = ref<HTMLElement | null>(null);
const columnRef = ref<HTMLElement | null>(null);
const composerRef = ref<HTMLElement | null>(null);
const composerHeight = ref(0);
const scrollerWidth = ref(0);
const atBottom = ref(true);
const runningStartTime = ref<number | null>(null);
const runningNow = ref(Date.now());
let pinnedToBottom = true;
let composerObserver: ResizeObserver | null = null;
let scrollerObserver: ResizeObserver | null = null;
let columnResize: ColumnResizeState | null = null;
let columnResizeFrame: number | null = null;
let scrollFrame: number | null = null;
let runningClockTimer: ReturnType<typeof setInterval> | null = null;
let autoLoadOlderAllowed = false;
let olderRequestInFlight = false;

type ColumnResizeSide = "left" | "right";

interface ColumnResizeState {
  side: ColumnResizeSide;
  pointerId: number | undefined;
  lastX: number;
  width: number;
  moved: boolean;
  handle: HTMLElement | null;
  handles: HTMLElement[];
  capacity: number;
  handleTop: number;
  pointerY: number;
}

const MIN_COLUMN_WIDTH = 320;
const MAX_COLUMN_WIDTH = 1200;
const DEFAULT_COLUMN_WIDTH = 748;
const COLUMN_VIEWPORT_GUTTER = 176;
const COLUMN_RESIZE_SCALE = 2;
const COLUMN_RESIZE_KEYBOARD_STEP = 40;
const COLUMN_RESIZE_SIDES: ColumnResizeSide[] = ["left", "right"];
const OLDER_LOAD_THRESHOLD_PX = 64;

function measureScrollerWidth(): void {
  const width = scroller.value?.clientWidth ?? 0;
  const measured = Number.isFinite(width) && width > 0 ? Math.round(width) : 0;
  if (measured !== scrollerWidth.value) scrollerWidth.value = measured;
}

function capacityForWidth(width: number): number {
  if (!Number.isFinite(width) || width <= 0) return MAX_COLUMN_WIDTH;
  const available = width - COLUMN_VIEWPORT_GUTTER;
  return Math.max(1, Math.min(MAX_COLUMN_WIDTH, Math.floor(available)));
}

function columnWidthCapacity(): number {
  return capacityForWidth(scrollerWidth.value);
}

function clampColumnWidth(value: number): number {
  const max = columnWidthCapacity();
  return clampWidthToCapacity(value, max);
}

function clampWidthToCapacity(value: number, capacity: number): number {
  const max = Math.max(1, Math.min(MAX_COLUMN_WIDTH, capacity));
  const min = Math.min(MIN_COLUMN_WIDTH, max);
  if (!Number.isFinite(value)) return Math.min(max, Math.max(min, DEFAULT_COLUMN_WIDTH));
  return Math.round(Math.min(max, Math.max(min, value)));
}

const resizableColumnWidth = computed<number | null>(() => {
  if (!props.resizable) return null;
  const width = props.columnWidth;
  if (width === null || !Number.isFinite(width)) return null;
  return clampColumnWidth(width);
});

const columnStyle = computed(() => {
  const width = resizableColumnWidth.value;
  if (width === null) return {};
  return {
    width: `${width}px`,
    maxWidth: "100%",
  };
});

const viewportStyle = computed<Record<string, string>>(() => {
  const style: Record<string, string> = {
    "--agent-composer-height": `${composerHeight.value}px`,
  };
  const width = resizableColumnWidth.value;
  if (width !== null) {
    style["--agent-column-width"] = `${width}px`;
    style["--agent-column-half-width"] = `${width / 2}px`;
  }
  return style;
});

const runningLabel = computed(() => {
  const labels = resolvedLabels.value;
  const startedAt = runningStartTime.value;
  if (startedAt === null) return labels.running;
  const duration = formatAgentElapsedDuration(
    Math.max(1_000, runningNow.value - startedAt),
    labels,
  );
  return duration
    ? formatAgentUiLabel(labels.runningWithDuration, { duration })
    : labels.running;
});

const visibleFollowUpQuestions = computed(() => {
  const seen = new Set<string>();
  const questions: string[] = [];
  for (const raw of props.followUpQuestions) {
    const question = typeof raw === "string" ? raw.trim() : "";
    if (!question) continue;
    const normalized = question.toLowerCase();
    if (seen.has(normalized)) continue;
    seen.add(normalized);
    questions.push(question);
    if (questions.length >= 3) break;
  }
  return questions;
});

const followUpsVisible = computed(() => (
  visibleFollowUpQuestions.value.length > 0 || props.followUpLoading
));

const showRunningDivider = computed(() => (
  props.messages[props.messages.length - 1]?.role === "assistant"
));

function clearRunningClockTimer(): void {
  if (runningClockTimer === null) return;
  clearInterval(runningClockTimer);
  runningClockTimer = null;
}

function syncRunningClock(running: boolean): void {
  clearRunningClockTimer();
  if (!running) {
    runningStartTime.value = null;
    return;
  }
  const startedAt = Date.now();
  runningStartTime.value = startedAt;
  runningNow.value = startedAt;
  runningClockTimer = setInterval(() => {
    runningNow.value = Date.now();
  }, 1_000);
}

function applyColumnWidthStyles(width: number | null): void {
  const viewport = viewportRef.value;
  if (viewport) {
    if (width === null) {
      viewport.style.removeProperty("--agent-column-width");
      viewport.style.removeProperty("--agent-column-half-width");
    } else {
      viewport.style.setProperty("--agent-column-width", `${width}px`);
      viewport.style.setProperty("--agent-column-half-width", `${width / 2}px`);
    }
  }
  const column = columnRef.value;
  if (column) {
    if (width === null) {
      column.style.removeProperty("width");
      column.style.removeProperty("max-width");
    } else {
      column.style.width = `${width}px`;
      column.style.maxWidth = "100%";
    }
  }
}

function updateResizerAria(resize: ColumnResizeState, width: number | null): void {
  if (width === null) return;
  for (const handle of resize.handles) handle.setAttribute("aria-valuenow", String(width));
}

function pointerMatches(resize: ColumnResizeState, event: PointerEvent): boolean {
  return resize.pointerId === undefined
    || typeof event.pointerId !== "number"
    || event.pointerId === resize.pointerId;
}

function startColumnResize(event: PointerEvent, side: ColumnResizeSide): void {
  if (!props.resizable || event.button > 0) return;
  const initialWidth = resizableColumnWidth.value;
  if (initialWidth === null) return;
  event.preventDefault();
  const handle = event.currentTarget instanceof HTMLElement ? event.currentTarget : null;
  const pointerId = typeof event.pointerId === "number" ? event.pointerId : undefined;
  if (pointerId !== undefined) handle?.setPointerCapture?.(pointerId);
  const handles = Array.from(
    viewportRef.value?.querySelectorAll<HTMLElement>(".agent-conversation__column-resizer") ?? [],
  );
  const liveWidth = scroller.value?.clientWidth ?? 0;
  columnResize = {
    side,
    pointerId,
    lastX: event.clientX,
    width: initialWidth,
    moved: false,
    handle,
    handles,
    capacity: liveWidth > 0 ? capacityForWidth(liveWidth) : columnWidthCapacity(),
    handleTop: handle ? handle.getBoundingClientRect().top : 0,
    pointerY: event.clientY,
  };
  handle?.setAttribute("data-dragging", "");
  document.documentElement.classList.add("agent-column-resizing");
  window.addEventListener("pointermove", onColumnResizeMove);
  window.addEventListener("pointerup", finishColumnResize);
  window.addEventListener("pointercancel", cancelColumnResize);
  window.addEventListener("blur", cancelColumnResize);
}

function onColumnResizeMove(event: PointerEvent): void {
  const resize = columnResize;
  if (!resize || !pointerMatches(resize, event)) return;
  const delta = event.clientX - resize.lastX;
  if (delta === 0) return;
  resize.lastX = event.clientX;
  const outward = resize.side === "right" ? delta : -delta;
  resize.width = Math.max(0, resize.width + outward * COLUMN_RESIZE_SCALE);
  resize.moved = true;
  resize.pointerY = event.clientY;
  scheduleColumnResizePreview(resize);
}

function applyColumnResizePreview(resize: ColumnResizeState): void {
  const preview = clampWidthToCapacity(resize.width, resize.capacity);
  applyColumnWidthStyles(preview);
  updateResizerAria(resize, preview);
  if (resize.handle) {
    resize.handle.style.setProperty(
      "--agent-width-handle-pointer-y",
      `${Math.round(resize.pointerY - resize.handleTop)}px`,
    );
  }
}

function scheduleColumnResizePreview(resize: ColumnResizeState): void {
  if (typeof window.requestAnimationFrame !== "function") {
    applyColumnResizePreview(resize);
    return;
  }
  if (columnResizeFrame !== null) return;
  columnResizeFrame = window.requestAnimationFrame(() => {
    columnResizeFrame = null;
    if (columnResize === resize) applyColumnResizePreview(resize);
  });
}

function cancelColumnResizeFrame(): void {
  if (columnResizeFrame === null) return;
  if (typeof window.cancelAnimationFrame === "function") {
    window.cancelAnimationFrame(columnResizeFrame);
  }
  columnResizeFrame = null;
}

function clearColumnResize(resize: ColumnResizeState): void {
  cancelColumnResizeFrame();
  resize.handle?.removeAttribute("data-dragging");
  resize.handle?.style.removeProperty("--agent-width-handle-pointer-y");
  if (resize.pointerId !== undefined) {
    try {
      resize.handle?.releasePointerCapture?.(resize.pointerId);
    } catch {}
  }
  columnResize = null;
  document.documentElement.classList.remove("agent-column-resizing");
  window.removeEventListener("pointermove", onColumnResizeMove);
  window.removeEventListener("pointerup", finishColumnResize);
  window.removeEventListener("pointercancel", cancelColumnResize);
  window.removeEventListener("blur", cancelColumnResize);
}

function finishColumnResize(event: PointerEvent): void {
  const resize = columnResize;
  if (!resize || !pointerMatches(resize, event)) return;
  const finalWidth = clampWidthToCapacity(resize.width, resize.capacity);
  clearColumnResize(resize);
  applyColumnWidthStyles(resizableColumnWidth.value);
  updateResizerAria(resize, resizableColumnWidth.value);
  if (resize.moved) emit("column-width-change", finalWidth);
}

function cancelColumnResize(): void {
  const resize = columnResize;
  if (!resize) return;
  clearColumnResize(resize);
  applyColumnWidthStyles(resizableColumnWidth.value);
  updateResizerAria(resize, resizableColumnWidth.value);
}

function nudgeColumnWidth(side: ColumnResizeSide, direction: 1 | -1): void {
  if (!props.resizable) return;
  const current = resizableColumnWidth.value;
  if (current === null) return;
  const next = clampColumnWidth(current + direction * COLUMN_RESIZE_KEYBOARD_STEP);
  if (next !== current) emit("column-width-change", next);
}

function resetColumnWidth(): void {
  if (!props.resizable) return;
  cancelColumnResize();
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
  if (atBottom.value !== pinnedToBottom) atBottom.value = pinnedToBottom;
  if (
    props.hasMore
    && autoLoadOlderAllowed
    && !pinnedToBottom
    && element.scrollTop <= OLDER_LOAD_THRESHOLD_PX
  ) {
    autoLoadOlderAllowed = false;
    requestOlder();
  }
}

function enableAutoLoadOlder(): void {
  if (props.hasMore && !props.loadingOlder) autoLoadOlderAllowed = true;
}

function requestOlder(): void {
  if (!props.hasMore || props.loadingOlder || olderRequestInFlight) return;
  autoLoadOlderAllowed = false;
  olderRequestInFlight = true;
  emit("load-older");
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

function scheduleScrollToBottom(): void {
  if (typeof window.requestAnimationFrame !== "function") {
    scrollToBottom();
    return;
  }
  if (scrollFrame !== null) return;
  scrollFrame = window.requestAnimationFrame(() => {
    scrollFrame = null;
    scrollToBottom();
  });
}

function cancelScheduledScroll(): void {
  if (scrollFrame === null) return;
  if (typeof window.cancelAnimationFrame === "function") {
    window.cancelAnimationFrame(scrollFrame);
  }
  scrollFrame = null;
}

watch(() => props.messages, (nextMessages, previousMessages) => {
  const previousCount = previousMessages?.length ?? 0;
  const previousFirstId = previousMessages?.[0]?.id;
  const previousLastId = previousMessages?.[previousMessages.length - 1]?.id;
  const nextFirstId = nextMessages[0]?.id;
  const nextLastId = nextMessages[nextMessages.length - 1]?.id;
  const prependedOlder = previousCount > 0
    && nextMessages.length > previousCount
    && previousFirstId !== undefined
    && nextFirstId !== previousFirstId
    && previousLastId !== undefined
    && nextLastId === previousLastId;

  if (prependedOlder) {
    const element = scroller.value;
    const previousHeight = element?.scrollHeight ?? 0;
    const previousTop = element?.scrollTop ?? 0;
    pinnedToBottom = false;
    atBottom.value = false;
    void nextTick(() => {
      const current = scroller.value;
      if (!current) return;
      const heightDelta = current.scrollHeight - previousHeight;
      if (heightDelta > 0) current.scrollTop = previousTop + heightDelta;
      updatePinnedState();
    });
    return;
  }

  if (nextMessages.length > (previousMessages?.length ?? 0)) {
    pinnedToBottom = true;
    atBottom.value = true;
    scrollToBottom(true);
    measureComposer();
    return;
  }
  scheduleScrollToBottom();
}, { flush: "pre" });

watch(
  () => [props.followUpQuestions, props.followUpLoading] as const,
  () => {
    void nextTick(() => {
      measureComposer();
      scheduleScrollToBottom();
    });
  },
);

watch(() => props.busy, (busy) => {
  syncRunningClock(busy);
  if (busy) void nextTick(() => scrollToBottom());
}, { immediate: true });

watch(() => props.loadingOlder, (loading) => {
  if (loading) autoLoadOlderAllowed = false;
  else olderRequestInFlight = false;
});

watch(() => props.hasMore, (hasMore) => {
  if (!hasMore) {
    autoLoadOlderAllowed = false;
    olderRequestInFlight = false;
  }
});

onMounted(() => {
  void nextTick(() => {
    scrollToBottom(true);
    measureComposer();
    measureScrollerWidth();
  });
  if (typeof ResizeObserver !== "undefined") {
    composerObserver = new ResizeObserver(() => measureComposer());
    if (composerRef.value) composerObserver.observe(composerRef.value);
    if (props.resizable && scroller.value) {
      scrollerObserver = new ResizeObserver(() => measureScrollerWidth());
      scrollerObserver.observe(scroller.value);
    }
  }
});

onBeforeUnmount(() => {
  cancelScheduledScroll();
  clearRunningClockTimer();
  composerObserver?.disconnect();
  composerObserver = null;
  scrollerObserver?.disconnect();
  scrollerObserver = null;
  cancelColumnResizeFrame();
  cancelColumnResize();
});

watch(() => [props.resizable, props.columnWidth] as const, ([resizable, width]) => {
  if (!resizable || width === null) cancelColumnResize();
});

watch(() => props.resizable, (resizable) => {
  if (typeof ResizeObserver === "undefined") return;
  if (resizable) {
    measureScrollerWidth();
    if (scroller.value && !scrollerObserver) {
      scrollerObserver = new ResizeObserver(() => measureScrollerWidth());
      scrollerObserver.observe(scroller.value);
    }
    return;
  }
  scrollerObserver?.disconnect();
  scrollerObserver = null;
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
      ref="viewportRef"
      class="agent-conversation__viewport"
      :style="viewportStyle"
    >
      <div
        ref="scroller"
        class="agent-conversation__scroller"
        @scroll.passive="updatePinnedState"
        @wheel.passive="enableAutoLoadOlder"
        @touchmove.passive="enableAutoLoadOlder"
        @pointerdown="enableAutoLoadOlder"
        @keydown="enableAutoLoadOlder"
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
            v-if="messages.length > 0 && (hasMore || loadingOlder)"
            class="agent-conversation__history"
          >
            <button
              type="button"
              class="agent-conversation__load-older"
              :disabled="loadingOlder"
              :aria-busy="loadingOlder ? 'true' : undefined"
              @click="requestOlder"
            >{{ loadingOlder ? resolvedLabels.loadingOlder : resolvedLabels.loadOlder }}</button>
          </div>

          <div
            v-if="$slots['before-messages']"
            class="agent-conversation__before-messages"
          >
            <slot name="before-messages" />
          </div>

          <div
            v-if="messages.length > 0"
            class="agent-conversation__messages"
            role="log"
            aria-live="polite"
            :aria-busy="busy ? 'true' : 'false'"
            :aria-label="resolvedLabels.conversationLabel"
          >
            <template v-for="message in messages" :key="message.id">
              <AgentMessage
                v-if="!$slots.tool"
                v-memo="[message, resolvedLabels, toolRenderers, toolTitles, saveArtifact]"
                :message="message"
                :labels="resolvedLabels"
                :tool-renderers="toolRenderers"
                :tool-titles="toolTitles"
                :save-artifact="saveArtifact"
                @approve="forwardApprove"
                @reject="forwardReject"
                @keep="forwardKeep"
                @discard="forwardDiscard"
                @focus-source="forwardFocusSource"
              />
              <AgentMessage
                v-else
                v-memo="[message, resolvedLabels, toolRenderers, toolTitles, saveArtifact, $slots.tool]"
                :message="message"
                :labels="resolvedLabels"
                :tool-renderers="toolRenderers"
                :tool-titles="toolTitles"
                :save-artifact="saveArtifact"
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

          <div v-if="busy" class="agent-conversation__running">
            <span
              class="agent-conversation__visually-hidden"
              role="status"
              aria-live="polite"
              aria-atomic="true"
            >{{ resolvedLabels.running }}</span>
            <span
              v-if="showRunningDivider"
              class="agent-conversation__running-divider"
              aria-hidden="true"
            />
            <span class="agent-conversation__running-content" aria-hidden="true">
              <span class="agent-conversation__running-icon">
                <svg viewBox="0 0 16 16" fill="none" aria-hidden="true">
                  <path
                    class="agent-conversation__running-page-back"
                    d="M5.1 2.2h5.7l2.3 2.3v7.2H5.1z"
                    stroke="currentColor"
                    stroke-width="1.1"
                    stroke-linejoin="round"
                  />
                  <path
                    class="agent-conversation__running-page-front"
                    d="M2.9 4.5h5.7l2.3 2.3v6.8H2.9z"
                    fill="var(--agent-bg, #ffffff)"
                    stroke="currentColor"
                    stroke-width="1.1"
                    stroke-linejoin="round"
                  />
                  <path
                    class="agent-conversation__running-page-lines"
                    d="M4.8 8.1h4.1M4.8 10.2h3.1"
                    stroke="currentColor"
                    stroke-width="1.1"
                    stroke-linecap="round"
                  />
                </svg>
              </span>
              <span class="agent-conversation__running-text">
                <span class="agent-conversation__running-text-content">{{ runningLabel }}</span>
                <span class="agent-conversation__running-text-decoration">
                  <span class="agent-conversation__running-text-sweep">
                    <span class="agent-conversation__running-text-content agent-conversation__running-text-highlight">{{ runningLabel }}</span>
                  </span>
                </span>
              </span>
            </span>
          </div>

          <section
            v-if="followUpsVisible"
            class="agent-conversation__follow-ups"
            :aria-label="resolvedLabels.followUpTitle"
            :aria-busy="followUpLoading ? 'true' : 'false'"
            aria-live="polite"
          >
            <div class="agent-conversation__follow-ups-head">
              <span class="agent-conversation__follow-ups-title">
                <svg viewBox="0 0 16 16" fill="none" aria-hidden="true">
                  <path d="M8 1.8 9.5 6l4.2 1.5-4.2 1.5L8 13.2 6.5 9 2.3 7.5 6.5 6 8 1.8Z" fill="currentColor" />
                </svg>
                {{ resolvedLabels.followUpTitle }}
              </span>
              <span
                v-if="followUpLoading"
                class="agent-conversation__follow-ups-status"
                role="status"
              >{{ resolvedLabels.followUpLoading }}</span>
              <span v-else class="agent-conversation__follow-ups-hint">
                {{ resolvedLabels.followUpHint }}
              </span>
            </div>
            <div
              v-if="visibleFollowUpQuestions.length > 0"
              class="agent-conversation__follow-up-list"
            >
              <button
                v-for="(question, index) in visibleFollowUpQuestions"
                :key="question"
                type="button"
                class="agent-conversation__follow-up"
                @click="emit('select-follow-up', question)"
              >
                <span class="agent-conversation__follow-up-index" aria-hidden="true">
                  {{ index + 1 }}
                </span>
                <span class="agent-conversation__follow-up-text">{{ question }}</span>
                <svg
                  class="agent-conversation__follow-up-arrow"
                  viewBox="0 0 16 16"
                  fill="none"
                  aria-hidden="true"
                >
                  <path d="M3.5 8h9m-3.5-3.5L12.5 8 9 11.5" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
              </button>
            </div>
            <div
              v-else-if="followUpLoading"
              class="agent-conversation__follow-up-loading"
              aria-hidden="true"
            >
              <span
                v-for="index in 3"
                :key="index"
                class="agent-conversation__follow-up-skeleton"
                :style="{ '--agent-follow-up-index': String(index) }"
              />
            </div>
          </section>

          <footer
            v-if="$slots.composer"
            ref="composerRef"
            class="agent-conversation__composer"
            :class="{ 'is-hero': messages.length === 0 }"
          >
            <slot name="composer" :hero="messages.length === 0" />
          </footer>

        </div>
      </div>

      <template v-if="resizable && resizableColumnWidth !== null">
        <div
          v-for="side in COLUMN_RESIZE_SIDES"
          :key="side"
          class="agent-conversation__column-resizer"
          :data-side="side"
          role="separator"
          aria-orientation="vertical"
          tabindex="0"
          :aria-label="resolvedLabels.conversationResize"
          :aria-valuemin="MIN_COLUMN_WIDTH"
          :aria-valuemax="MAX_COLUMN_WIDTH"
          :aria-valuenow="resizableColumnWidth"
          :title="resolvedLabels.conversationResize"
          @pointerdown="startColumnResize($event, side)"
          @keydown.left.prevent="nudgeColumnWidth(side, side === 'left' ? 1 : -1)"
          @keydown.right.prevent="nudgeColumnWidth(side, side === 'right' ? 1 : -1)"
          @dblclick="resetColumnWidth"
        ></div>
      </template>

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
  padding: 0 16px;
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
  max-width: none;
  min-width: 0;
  min-height: 100%;
  margin: 0 auto;
}

.agent-conversation__column-resizer {
  position: absolute;
  top: 0;
  bottom: 0;
  z-index: 2;
  width: min(10px, max(0px, calc(50% - var(--agent-column-half-width, 374px) - 48px)));
  cursor: col-resize;
  touch-action: none;
  background: transparent;
}

.agent-conversation__column-resizer[data-side="left"] {
  right: calc(50% + var(--agent-column-half-width, 374px) + 24px);
}

.agent-conversation__column-resizer[data-side="right"] {
  left: calc(50% + var(--agent-column-half-width, 374px) + 24px);
}

.agent-conversation__column-resizer::after {
  position: absolute;
  top: 0;
  bottom: 0;
  left: 50%;
  width: 2px;
  border-radius: 999px;
  background: linear-gradient(
    to bottom,
    transparent calc(var(--agent-width-handle-pointer-y, 50%) - 36px),
    var(--agent-scrollbar-thumb, rgba(100, 116, 139, 0.35)) calc(var(--agent-width-handle-pointer-y, 50%) - 8px),
    var(--agent-scrollbar-thumb, rgba(100, 116, 139, 0.35)) calc(var(--agent-width-handle-pointer-y, 50%) + 8px),
    transparent calc(var(--agent-width-handle-pointer-y, 50%) + 36px)
  );
  content: "";
  opacity: 0;
  pointer-events: none;
  transform: translateX(-50%);
  transition: opacity 140ms ease;
}

.agent-conversation__column-resizer[data-dragging]::after,
.agent-conversation__column-resizer:focus-visible::after {
  opacity: 1;
}

@media (hover: hover) {
  .agent-conversation__column-resizer:hover::after {
    opacity: 0.85;
  }
}

.agent-conversation__column-resizer:focus-visible {
  outline: none;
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
  padding-top: 16px;
}

.agent-conversation__history {
  display: flex;
  justify-content: center;
  padding-top: 12px;
}

.agent-conversation__before-messages {
  display: flex;
  flex-direction: column;
  gap: 8px;
  min-width: 0;
  padding-top: 12px;
}

.agent-conversation__before-messages:empty {
  display: none;
}

.agent-conversation__load-older {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 28px;
  padding: 4px 12px;
  border: 1px solid var(--agent-border, #dfe3ea);
  border-radius: 999px;
  background: transparent;
  color: var(--agent-muted, #657083);
  font: inherit;
  font-size: 12px;
  line-height: 18px;
  cursor: pointer;
  transition: border-color 160ms ease, background 160ms ease, color 160ms ease;
}

.agent-conversation__load-older:hover:not(:disabled),
.agent-conversation__load-older:focus-visible {
  border-color: color-mix(in srgb, var(--agent-accent, #2563eb) 36%, var(--agent-border, #dfe3ea));
  background: color-mix(in srgb, var(--agent-surface, #f7f8fa) 82%, transparent);
  color: var(--agent-text, #1c2430);
}

.agent-conversation__load-older:focus-visible {
  outline: 2px solid var(--agent-accent, #2563eb);
  outline-offset: 2px;
}

.agent-conversation__load-older:disabled {
  cursor: default;
  opacity: 0.72;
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

.agent-conversation__visually-hidden {
  position: absolute;
  width: 1px;
  height: 1px;
  margin: -1px;
  padding: 0;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
  border: 0;
}

.agent-conversation__running {
  position: relative;
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  padding: 4px 0;
  color: color-mix(in srgb, var(--agent-accent, #2563eb) 58%, var(--agent-muted, #657083));
  font-size: 13px;
  line-height: 22px;
  user-select: none;
  animation: agent-busy-in 220ms ease both;
}

.agent-conversation__running-divider {
  position: absolute;
  top: -4px;
  right: 0;
  left: 0;
  height: 1px;
  background: color-mix(in srgb, var(--agent-border, #dfe3ea) 78%, transparent);
  pointer-events: none;
}

.agent-conversation__running-content {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  height: 28px;
  margin-top: 4px;
}

.agent-conversation__running-icon {
  display: inline-flex;
  flex: none;
  width: 14px;
  height: 14px;
  overflow: hidden;
  contain: strict;
}

.agent-conversation__running-icon svg {
  width: 14px;
  height: 14px;
  overflow: visible;
}

.agent-conversation__running-page-back,
.agent-conversation__running-page-front {
  transform-box: fill-box;
  transform-origin: center;
}

.agent-conversation__running-page-back {
  animation: agent-running-page-back 1.6s ease-in-out infinite;
}

.agent-conversation__running-page-front {
  animation: agent-running-page-front 1.6s ease-in-out infinite;
}

.agent-conversation__running-page-lines {
  animation: agent-running-page-lines 1.6s ease-in-out infinite;
}

.agent-conversation__running-text {
  position: relative;
  display: inline-grid;
  width: max-content;
  max-width: 100%;
  min-width: 0;
  vertical-align: top;
}

.agent-conversation__running-text-content {
  grid-area: 1 / 1;
  min-width: 0;
  overflow: hidden;
  color: inherit;
  font-variant-numeric: tabular-nums;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent-conversation__running-text-decoration {
  position: relative;
  grid-area: 1 / 1;
  overflow: clip;
  pointer-events: none;
  user-select: none;
}

.agent-conversation__running-text-sweep {
  position: absolute;
  inset: 0;
  overflow: hidden;
  color: var(--agent-accent, #2563eb);
  -webkit-mask-image: linear-gradient(105deg, transparent 0%, black 40% 60%, transparent 100%);
  mask-image: linear-gradient(105deg, transparent 0%, black 40% 60%, transparent 100%);
  transform: translateX(-100%);
  animation: agent-running-shimmer-sweep 1.5s steps(48, end) 0.3s infinite;
}

.agent-conversation__running-text-highlight {
  display: block;
  width: 100%;
  height: 100%;
  transform: translateX(100%);
  animation: agent-running-shimmer-highlight 1.5s steps(48, end) 0.3s infinite;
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

.agent-conversation__follow-ups {
  margin: 18px 0 6px;
  padding: 14px;
  border: 1px solid color-mix(in srgb, var(--agent-accent, #2563eb) 18%, var(--agent-border, #dfe3ea));
  border-radius: var(--agent-radius, 12px);
  background: color-mix(in srgb, var(--agent-surface, #f7f8fa) 72%, var(--agent-bg, #ffffff));
  animation: agent-follow-ups-in 220ms cubic-bezier(0.22, 1, 0.36, 1) both;
}

.agent-conversation__follow-ups-head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 10px;
}

.agent-conversation__follow-ups-title {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  color: color-mix(in srgb, var(--agent-accent, #2563eb) 76%, var(--agent-text, #1c2430));
  font-size: 12.5px;
  font-weight: 650;
  line-height: 18px;
}

.agent-conversation__follow-ups-title svg {
  flex: none;
  width: 13px;
  height: 13px;
}

.agent-conversation__follow-ups-status,
.agent-conversation__follow-ups-hint {
  flex: none;
  color: var(--agent-muted, #657083);
  font-size: 11.5px;
  line-height: 18px;
}

.agent-conversation__follow-ups-status {
  color: color-mix(in srgb, var(--agent-accent, #2563eb) 58%, var(--agent-muted, #657083));
}

.agent-conversation__follow-up-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.agent-conversation__follow-up {
  display: flex;
  align-items: flex-start;
  gap: 9px;
  width: 100%;
  padding: 9px 10px;
  border: 1px solid color-mix(in srgb, var(--agent-border, #dfe3ea) 88%, transparent);
  border-radius: var(--agent-radius-sm, 8px);
  background: var(--agent-bg, #ffffff);
  color: var(--agent-text, #1c2430);
  font: inherit;
  font-size: 13px;
  line-height: 1.55;
  text-align: left;
  cursor: pointer;
  transition: border-color 150ms ease, background 150ms ease, transform 150ms ease, box-shadow 150ms ease;
}

.agent-conversation__follow-up:hover {
  border-color: color-mix(in srgb, var(--agent-accent, #2563eb) 36%, var(--agent-border, #dfe3ea));
  background: color-mix(in srgb, var(--agent-accent-soft, rgba(37, 99, 235, 0.1)) 34%, var(--agent-bg, #ffffff));
  box-shadow: 0 6px 16px -12px color-mix(in srgb, var(--agent-accent, #2563eb) 55%, transparent);
  transform: translateY(-1px);
}

.agent-conversation__follow-up:active {
  transform: translateY(0);
}

.agent-conversation__follow-up:focus-visible {
  outline: 2px solid var(--agent-accent, #2563eb);
  outline-offset: 2px;
}

.agent-conversation__follow-up-index {
  display: grid;
  flex: none;
  place-items: center;
  width: 18px;
  height: 18px;
  margin-top: 1px;
  border-radius: 50%;
  background: var(--agent-accent-soft, rgba(37, 99, 235, 0.1));
  color: var(--agent-accent, #2563eb);
  font-size: 11px;
  font-weight: 650;
  font-variant-numeric: tabular-nums;
  line-height: 18px;
}

.agent-conversation__follow-up-text {
  flex: 1;
  min-width: 0;
  overflow-wrap: anywhere;
}

.agent-conversation__follow-up-arrow {
  flex: none;
  width: 14px;
  height: 14px;
  margin-top: 3px;
  color: var(--agent-muted, #657083);
  opacity: 0.72;
  transition: color 150ms ease, transform 150ms ease, opacity 150ms ease;
}

.agent-conversation__follow-up:hover .agent-conversation__follow-up-arrow {
  color: var(--agent-accent, #2563eb);
  opacity: 1;
  transform: translateX(2px);
}

.agent-conversation__follow-up-loading {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.agent-conversation__follow-up-skeleton {
  display: block;
  height: 36px;
  border-radius: var(--agent-radius-sm, 8px);
  background: linear-gradient(
    100deg,
    color-mix(in srgb, var(--agent-surface, #f7f8fa) 82%, var(--agent-border, #dfe3ea)) 20%,
    color-mix(in srgb, var(--agent-bg, #ffffff) 92%, var(--agent-surface, #f7f8fa)) 40%,
    color-mix(in srgb, var(--agent-surface, #f7f8fa) 82%, var(--agent-border, #dfe3ea)) 60%
  );
  background-size: 220% 100%;
  opacity: calc(1 - (var(--agent-follow-up-index, 1) * 0.15));
  animation: agent-follow-up-shimmer 1.4s ease-in-out infinite;
}

@keyframes agent-follow-ups-in {
  from {
    opacity: 0;
    transform: translateY(6px);
  }
  to {
    opacity: 1;
    transform: translateY(0);
  }
}

@keyframes agent-follow-up-shimmer {
  0% {
    background-position: 120% 0;
  }
  100% {
    background-position: -120% 0;
  }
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

@keyframes agent-running-page-back {
  0%, 100% {
    opacity: 0.58;
    transform: translateY(0.7px);
  }
  50% {
    opacity: 1;
    transform: translateY(-0.6px);
  }
}

@keyframes agent-running-page-front {
  0%, 100% {
    transform: translateY(0);
  }
  50% {
    transform: translateY(-1.5px);
  }
}

@keyframes agent-running-page-lines {
  0%, 100% {
    opacity: 0.45;
  }
  50% {
    opacity: 1;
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

@keyframes agent-running-shimmer-sweep {
  0% {
    transform: translateX(-100%);
  }
  66.6667%, 100% {
    transform: translateX(100%);
  }
}

@keyframes agent-running-shimmer-highlight {
  0% {
    transform: translateX(100%);
  }
  66.6667%, 100% {
    transform: translateX(-100%);
  }
}

@media (prefers-reduced-motion: reduce) {
  .agent-conversation__empty-icon,
  .agent-conversation__empty-title,
  .agent-conversation__empty-description,
  .agent-conversation__follow-ups,
  .agent-conversation__follow-up-skeleton,
  .agent-conversation__running,
  .agent-conversation__running-page-back,
  .agent-conversation__running-page-front,
  .agent-conversation__running-page-lines,
  .agent-conversation__running-text-sweep,
  .agent-conversation__running-text-highlight {
    animation: none;
  }

  .agent-conversation__running-text-decoration {
    display: none;
  }

  .agent-conversation__scroll-bottom,
  .agent-conversation__follow-up,
  .agent-conversation__follow-up-arrow,
  .agent-scroll-button-enter-active,
  .agent-scroll-button-leave-active,
  .agent-conversation__column-resizer::after {
    transition: none;
  }
}
</style>
