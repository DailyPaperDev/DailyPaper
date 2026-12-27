<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { resolveAgentUiLabels, type AgentUiLabels } from "../labels";

const props = withDefaults(defineProps<{
  width?: number;
  minWidth?: number;
  maxWidth?: number;
  collapsed?: boolean;
  overlay?: boolean;
  resizable?: boolean;
  side?: "left" | "right";
  labels?: Partial<AgentUiLabels>;
  ariaLabel?: string;
  step?: number;
}>(), {
  width: 380,
  minWidth: 300,
  maxWidth: 640,
  collapsed: false,
  overlay: false,
  resizable: true,
  side: "right",
  step: 16,
});

const emit = defineEmits<{
  (event: "update:width", width: number): void;
  (event: "width-change", width: number): void;
  (event: "update:collapsed", collapsed: boolean): void;
  (event: "toggle-collapse", collapsed: boolean): void;
}>();

const resolvedLabels = computed(() => resolveAgentUiLabels(props.labels));
const minBound = computed(() => Math.min(props.minWidth, props.maxWidth));
const maxBound = computed(() => Math.max(props.minWidth, props.maxWidth));

function clampWidth(value: number): number {
  if (!Number.isFinite(value)) return minBound.value;
  return Math.round(Math.min(maxBound.value, Math.max(minBound.value, value)));
}

const liveWidth = ref(clampWidth(props.width));
const dragging = ref(false);
let startX = 0;
let startWidth = 0;

watch(
  () => [props.width, minBound.value, maxBound.value] as const,
  ([width]) => {
    liveWidth.value = dragging.value ? clampWidth(liveWidth.value) : clampWidth(width);
  },
);

const currentWidth = computed(() => clampWidth(liveWidth.value));
const rootStyle = computed(() => (props.collapsed ? {} : { width: `${currentWidth.value}px` }));
const ariaLabel = computed(() => props.ariaLabel ?? resolvedLabels.value.sidebarLabel);

function applyWidth(next: number): void {
  const clamped = clampWidth(next);
  liveWidth.value = clamped;
  emit("update:width", clamped);
  emit("width-change", clamped);
}

function handlePointerMove(event: PointerEvent): void {
  if (!dragging.value) return;
  const delta = props.side === "left"
    ? event.clientX - startX
    : startX - event.clientX;
  applyWidth(startWidth + delta);
}

function endResize(): void {
  if (!dragging.value) return;
  dragging.value = false;
  window.removeEventListener("pointermove", handlePointerMove);
  window.removeEventListener("pointerup", endResize);
  window.removeEventListener("pointercancel", endResize);
}

function beginResize(event: PointerEvent): void {
  if (!props.resizable || props.collapsed) return;
  if (event.button !== undefined && event.button !== 0) return;
  event.preventDefault();
  dragging.value = true;
  startX = event.clientX;
  startWidth = currentWidth.value;
  window.addEventListener("pointermove", handlePointerMove);
  window.addEventListener("pointerup", endResize);
  window.addEventListener("pointercancel", endResize);
}

function onResizerKeydown(event: KeyboardEvent): void {
  if (!props.resizable) return;
  let next = currentWidth.value;
  if (event.key === "Home") {
    next = minBound.value;
  } else if (event.key === "End") {
    next = maxBound.value;
  } else if (event.key === "ArrowLeft") {
    next += props.side === "right" ? props.step : -props.step;
  } else if (event.key === "ArrowRight") {
    next += props.side === "left" ? props.step : -props.step;
  } else {
    return;
  }
  event.preventDefault();
  applyWidth(next);
}

function setCollapsed(value: boolean): void {
  emit("update:collapsed", value);
  emit("toggle-collapse", value);
}

function toggleCollapse(): void {
  setCollapsed(!props.collapsed);
}

onBeforeUnmount(endResize);
</script>

<template>
  <aside
    class="agent-sidebar"
    :class="[
      `is-${side}`,
      {
        'is-collapsed': collapsed,
        'is-overlay': overlay,
        'is-resizing': dragging,
        'is-resizable': resizable,
      },
    ]"
    :style="rootStyle"
    :aria-label="ariaLabel"
    :data-collapsed="collapsed ? 'true' : 'false'"
  >
    <template v-if="collapsed">
      <button
        type="button"
        class="agent-sidebar__rail-button"
        :aria-label="resolvedLabels.sidebarExpand"
        :title="resolvedLabels.sidebarExpand"
        @click="toggleCollapse"
      >
        <svg
          class="agent-sidebar__chevron"
          :class="{ 'is-pointing-left': side === 'right' }"
          viewBox="0 0 16 16"
          aria-hidden="true"
        >
          <path d="M6 3.5 10.5 8 6 12.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
      </button>
    </template>

    <template v-else>
      <div
        v-if="resizable"
        class="agent-sidebar__resizer"
        :class="{ 'is-active': dragging }"
        role="separator"
        aria-orientation="vertical"
        :aria-label="resolvedLabels.sidebarResize"
        :aria-valuemin="minBound"
        :aria-valuemax="maxBound"
        :aria-valuenow="currentWidth"
        tabindex="0"
        @pointerdown="beginResize"
        @keydown="onResizerKeydown"
      />

      <header class="agent-sidebar__header">
        <div class="agent-sidebar__header-slot"><slot name="header" /></div>
        <button
          type="button"
          class="agent-sidebar__collapse"
          :aria-label="resolvedLabels.sidebarCollapse"
          :title="resolvedLabels.sidebarCollapse"
          @click="toggleCollapse"
        >
          <svg
            class="agent-sidebar__chevron"
            :class="{ 'is-pointing-left': side === 'left' }"
            viewBox="0 0 16 16"
            aria-hidden="true"
          >
            <path d="M6 3.5 10.5 8 6 12.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </button>
      </header>

      <div class="agent-sidebar__body">
        <slot />
      </div>

      <footer v-if="$slots.footer" class="agent-sidebar__footer">
        <slot name="footer" />
      </footer>
    </template>
  </aside>
</template>

<style scoped>
.agent-sidebar {
  position: relative;
  display: flex;
  flex-direction: column;
  flex: none;
  min-width: 0;
  min-height: 0;
  height: 100%;
  border-left: 1px solid var(--agent-border, #dfe3ea);
  background: var(--agent-bg, #ffffff);
  color: var(--agent-text, #1c2430);
  font-family: var(--agent-font, inherit);
  box-sizing: border-box;
}

.agent-sidebar *,
.agent-sidebar *::before,
.agent-sidebar *::after {
  box-sizing: border-box;
}

.agent-sidebar.is-left {
  border-left: 0;
  border-right: 1px solid var(--agent-border, #dfe3ea);
}

.agent-sidebar.is-overlay {
  position: absolute;
  top: 0;
  bottom: 0;
  z-index: 30;
  max-width: 100%;
  box-shadow: var(--agent-shadow, 0 8px 24px rgba(15, 23, 42, 0.14));
}

.agent-sidebar.is-right.is-overlay {
  right: 0;
}

.agent-sidebar.is-left.is-overlay {
  left: 0;
}

.agent-sidebar.is-collapsed {
  align-items: center;
  justify-content: center;
  width: 38px;
}

.agent-sidebar__resizer {
  position: absolute;
  top: 0;
  bottom: 0;
  z-index: 3;
  width: 8px;
  cursor: col-resize;
  touch-action: none;
}

.agent-sidebar.is-right .agent-sidebar__resizer {
  left: -4px;
}

.agent-sidebar.is-left .agent-sidebar__resizer {
  right: -4px;
}

.agent-sidebar__resizer::after {
  position: absolute;
  top: 0;
  bottom: 0;
  left: 3px;
  width: 2px;
  background: transparent;
  content: "";
  transition: background 120ms ease;
}

.agent-sidebar__resizer:hover::after,
.agent-sidebar__resizer.is-active::after,
.agent-sidebar__resizer:focus-visible::after {
  background: var(--agent-accent, #2563eb);
}

.agent-sidebar__resizer:focus-visible {
  outline: none;
}

.agent-sidebar__header {
  display: flex;
  align-items: center;
  gap: 8px;
  flex: none;
  min-height: 42px;
  padding: 6px 8px 6px 12px;
  border-bottom: 1px solid var(--agent-border, #dfe3ea);
}

.agent-sidebar__header-slot {
  flex: 1;
  min-width: 0;
}

.agent-sidebar__collapse,
.agent-sidebar__rail-button {
  display: grid;
  place-items: center;
  width: 28px;
  height: 28px;
  flex: none;
  padding: 0;
  border: 0;
  border-radius: var(--agent-radius-sm, 6px);
  background: transparent;
  color: var(--agent-muted, #657083);
  cursor: pointer;
  transition: background 150ms ease, color 150ms ease, transform 160ms cubic-bezier(0.34, 1.56, 0.64, 1);
}

.agent-sidebar__collapse:hover,
.agent-sidebar__rail-button:hover {
  background: var(--agent-surface-hover, #eef1f5);
  color: var(--agent-text, #1c2430);
  transform: scale(1.05);
}

.agent-sidebar__collapse:focus-visible,
.agent-sidebar__rail-button:focus-visible {
  outline: 2px solid var(--agent-accent, #2563eb);
  outline-offset: 1px;
}

.agent-sidebar__chevron {
  width: 16px;
  height: 16px;
  transition: transform 220ms cubic-bezier(0.22, 1, 0.36, 1);
}

.agent-sidebar__chevron.is-pointing-left {
  transform: rotate(180deg);
}

.agent-sidebar__body {
  flex: 1;
  min-width: 0;
  min-height: 0;
  overflow: auto;
  scrollbar-color: transparent transparent;
  scrollbar-width: thin;
  transition: scrollbar-color 160ms ease;
}

.agent-sidebar__body:hover,
.agent-sidebar__body:focus-within {
  scrollbar-color: var(--agent-scrollbar-thumb, rgba(100, 116, 139, 0.35)) transparent;
}

.agent-sidebar__body::-webkit-scrollbar {
  width: 5px;
}

.agent-sidebar__body::-webkit-scrollbar-thumb {
  border-radius: 999px;
  background: transparent;
}

.agent-sidebar__body:hover::-webkit-scrollbar-thumb,
.agent-sidebar__body:focus-within::-webkit-scrollbar-thumb {
  background: var(--agent-scrollbar-thumb, rgba(100, 116, 139, 0.35));
}

.agent-sidebar__footer {
  flex: none;
  padding: 8px 12px;
  border-top: 1px solid var(--agent-border, #dfe3ea);
}

.agent-sidebar.is-resizing,
.agent-sidebar.is-resizing * {
  user-select: none;
}

@media (prefers-reduced-motion: reduce) {
  .agent-sidebar__collapse,
  .agent-sidebar__rail-button,
  .agent-sidebar__chevron {
    transition: none;
  }
}
</style>
