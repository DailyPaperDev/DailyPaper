<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { iconSvg } from "../../domain";
import { useConfirmStore } from "../../stores/confirm";

const { t } = useI18n();
const confirm = useConfirmStore();
const dialogRef = ref<HTMLElement | null>(null);
const cancelButtonRef = ref<HTMLButtonElement | null>(null);

const title = computed(() => confirm.current?.title || t("common.confirmTitle"));
const message = computed(() => confirm.current?.message || "");
const confirmLabel = computed(() => confirm.current?.confirmLabel || t("common.confirm"));
const cancelLabel = computed(() => confirm.current?.cancelLabel || t("common.cancel"));
const danger = computed(() => Boolean(confirm.current?.danger));

watch(() => confirm.current, (pending) => {
  if (!pending) return;
  void nextTick(() => cancelButtonRef.value?.focus());
});

function focusableButtons(): HTMLButtonElement[] {
  return [...(dialogRef.value?.querySelectorAll<HTMLButtonElement>("button:not(:disabled)") ?? [])];
}

function onKeydown(event: KeyboardEvent): void {
  if (!confirm.current) return;
  if (event.key === "Escape") {
    event.preventDefault();
    event.stopPropagation();
    confirm.cancel();
    return;
  }
  if (event.key !== "Tab") return;
  const buttons = focusableButtons();
  if (!buttons.length) return;
  const currentIndex = buttons.indexOf(document.activeElement as HTMLButtonElement);
  const nextIndex = event.shiftKey
    ? (currentIndex <= 0 ? buttons.length - 1 : currentIndex - 1)
    : (currentIndex >= buttons.length - 1 ? 0 : currentIndex + 1);
  event.preventDefault();
  buttons[nextIndex]?.focus();
}

onBeforeUnmount(() => {
  if (confirm.current) confirm.cancel();
});
</script>

<template>
  <Teleport to="body">
    <div
      v-if="confirm.current"
      class="confirm-overlay"
      role="presentation"
      @pointerdown.self="confirm.cancel()"
    >
      <div
        ref="dialogRef"
        class="confirm-dialog"
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="confirm-dialog-title"
        aria-describedby="confirm-dialog-message"
        @keydown="onKeydown"
      >
        <header class="confirm-dialog-head">
          <h2 id="confirm-dialog-title">{{ title }}</h2>
          <button
            type="button"
            class="icon-btn confirm-dialog-close"
            :aria-label="t('common.close')"
            @click="confirm.cancel()"
          >
            <span class="icon-svg" aria-hidden="true" v-html="iconSvg('x')"></span>
          </button>
        </header>
        <p id="confirm-dialog-message" class="confirm-dialog-message">{{ message }}</p>
        <footer class="confirm-dialog-actions">
          <button
            ref="cancelButtonRef"
            type="button"
            class="confirm-dialog-btn confirm-dialog-cancel"
            @click="confirm.cancel()"
          >{{ cancelLabel }}</button>
          <button
            type="button"
            class="confirm-dialog-btn confirm-dialog-accept"
            :class="{ 'is-danger': danger }"
            @click="confirm.accept()"
          >{{ confirmLabel }}</button>
        </footer>
      </div>
    </div>
  </Teleport>
</template>
