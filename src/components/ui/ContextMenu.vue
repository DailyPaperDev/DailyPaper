<script setup lang="ts">
import { nextTick, onBeforeUnmount, ref, watch } from "vue";

const props = withDefaults(defineProps<{
  open: boolean;
  x: number;
  y: number;
  width?: number;
  maxHeight?: number;
  ariaLabel?: string;
}>(), {
  width: undefined,
  maxHeight: undefined,
  ariaLabel: undefined,
});

const emit = defineEmits<{
  (event: "close"): void;
}>();

const menuRef = ref<HTMLElement | null>(null);
const menuStyle = ref<Record<string, string>>({});
let resizeObserver: ResizeObserver | undefined;

function updatePosition(): void {
  const menu = menuRef.value;
  if (!menu || !props.open) return;
  const rect = menu.getBoundingClientRect();
  const margin = 8;
  const left = Math.max(margin, Math.min(props.x, window.innerWidth - rect.width - margin));
  const top = Math.max(margin, Math.min(props.y, window.innerHeight - rect.height - margin));
  menuStyle.value = {
    ...menuStyle.value,
    left: `${Math.round(left)}px`,
    top: `${Math.round(top)}px`,
  };
}

function onPointerDown(event: PointerEvent): void {
  const target = event.target as Node | null;
  if (menuRef.value?.contains(target)) return;
  emit("close");
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key !== "Escape") return;
  emit("close");
}

function detachListeners(): void {
  document.removeEventListener("pointerdown", onPointerDown, true);
  document.removeEventListener("keydown", onKeydown);
  window.removeEventListener("scroll", onClose, true);
  window.removeEventListener("resize", onClose);
  resizeObserver?.disconnect();
  resizeObserver = undefined;
}

function onClose(): void {
  emit("close");
}

function attachListeners(): void {
  document.addEventListener("pointerdown", onPointerDown, true);
  document.addEventListener("keydown", onKeydown);
  window.addEventListener("scroll", onClose, true);
  window.addEventListener("resize", onClose);
  if (typeof ResizeObserver !== "undefined" && menuRef.value) {
    resizeObserver = new ResizeObserver(() => updatePosition());
    resizeObserver.observe(menuRef.value);
  }
}

watch(
  () => [props.open, props.x, props.y] as const,
  async ([open]) => {
    detachListeners();
    if (!open) {
      menuStyle.value = {};
      return;
    }
    menuStyle.value = {
      left: `${Math.max(0, props.x)}px`,
      top: `${Math.max(0, props.y)}px`,
      ...(props.width ? { width: `${props.width}px` } : {}),
      ...(props.maxHeight ? { maxHeight: `${props.maxHeight}px` } : {}),
    };
    await nextTick();
    updatePosition();
    attachListeners();
  },
  { immediate: true },
);

onBeforeUnmount(detachListeners);
</script>

<template>
  <Teleport to="body">
    <div
      v-if="open"
      ref="menuRef"
      class="context-menu"
      :style="menuStyle"
      role="menu"
      :aria-label="ariaLabel"
      @contextmenu.prevent
    >
      <slot />
    </div>
  </Teleport>
</template>
