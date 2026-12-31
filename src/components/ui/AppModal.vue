<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import IconButton from "./IconButton.vue";

const props = withDefaults(defineProps<{
  open: boolean;
  title?: string;
  width?: string | number;
  dialogClass?: string;
  overlayClass?: string;
  closeClass?: string;
  footerClass?: string;
  titleId?: string;
  describedBy?: string;
  role?: "dialog" | "alertdialog";
  busy?: boolean;
  closable?: boolean;
}>(), {
  title: undefined,
  width: undefined,
  dialogClass: undefined,
  overlayClass: undefined,
  closeClass: undefined,
  footerClass: undefined,
  titleId: undefined,
  describedBy: undefined,
  role: "dialog",
  busy: false,
  closable: true,
});

const emit = defineEmits<{
  (event: "close"): void;
}>();

const { t } = useI18n();
const generatedId = `app-modal-title-${Math.random().toString(36).slice(2, 9)}`;
const dialogRef = ref<HTMLElement | null>(null);
let previouslyFocused: HTMLElement | null = null;
const headingId = computed(() => props.titleId || generatedId);
const dialogStyle = computed(() => {
  if (props.width === undefined) return undefined;
  return { width: typeof props.width === "number" ? `${props.width}px` : props.width };
});

const FOCUSABLE = "button:not(:disabled), [href], input:not(:disabled), select:not(:disabled), textarea:not(:disabled), [tabindex]:not([tabindex='-1'])";

function focusables(): HTMLElement[] {
  return [...(dialogRef.value?.querySelectorAll<HTMLElement>(FOCUSABLE) ?? [])];
}

function requestClose(): void {
  if (props.busy) return;
  emit("close");
}

function onOverlayPointerDown(): void {
  requestClose();
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key === "Escape") {
    event.preventDefault();
    event.stopPropagation();
    requestClose();
    return;
  }
  if (event.key !== "Tab") return;
  const items = focusables();
  if (!items.length) {
    event.preventDefault();
    dialogRef.value?.focus();
    return;
  }
  const currentIndex = items.indexOf(document.activeElement as HTMLElement);
  const nextIndex = event.shiftKey
    ? (currentIndex <= 0 ? items.length - 1 : currentIndex - 1)
    : (currentIndex < 0 || currentIndex >= items.length - 1 ? 0 : currentIndex + 1);
  event.preventDefault();
  items[nextIndex]?.focus();
}

function focusInitial(): void {
  const dialog = dialogRef.value;
  if (!dialog) return;
  const target = dialog.querySelector<HTMLElement>("[data-autofocus]") ?? focusables()[0] ?? dialog;
  target.focus();
}

function restorePreviousFocus(): void {
  const target = previouslyFocused;
  previouslyFocused = null;
  if (target?.isConnected) target.focus();
}

watch(() => props.open, (open) => {
  if (!open) {
    restorePreviousFocus();
    return;
  }
  const active = document.activeElement;
  previouslyFocused = active instanceof HTMLElement && active !== document.body
    ? active
    : null;
  void nextTick(focusInitial);
}, { immediate: true });
</script>

<template>
  <Teleport to="body">
    <div
      v-if="open"
      class="app-modal-overlay"
      :class="overlayClass"
      role="presentation"
      @pointerdown.self="onOverlayPointerDown"
    >
      <div
        ref="dialogRef"
        class="app-modal-dialog"
        :class="dialogClass"
        :style="dialogStyle"
        :role="role"
        aria-modal="true"
        :aria-busy="busy ? 'true' : undefined"
        :aria-labelledby="title || $slots.title ? headingId : undefined"
        :aria-describedby="describedBy"
        tabindex="-1"
        @keydown="onKeydown"
      >
        <header v-if="title || $slots.title || closable" class="app-modal-head">
          <slot name="title">
            <h2 v-if="title" :id="headingId">{{ title }}</h2>
          </slot>
          <slot name="header-actions" />
          <IconButton
            v-if="closable"
            icon="x"
            class="app-modal-close"
            :class="closeClass"
            :label="t('common.close')"
            :disabled="busy"
            @click="requestClose"
          />
        </header>
        <slot />
        <footer v-if="$slots.footer" class="app-modal-actions" :class="footerClass">
          <slot name="footer" />
        </footer>
      </div>
    </div>
  </Teleport>
</template>
