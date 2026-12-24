<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import AppModal from "./AppModal.vue";
import { useConfirmStore } from "../../stores/confirm";

const { t } = useI18n();
const confirm = useConfirmStore();
const cancelButtonRef = ref<HTMLButtonElement | null>(null);

const open = computed(() => Boolean(confirm.current));
const title = computed(() => confirm.current?.title || t("common.confirmTitle"));
const message = computed(() => confirm.current?.message || "");
const confirmLabel = computed(() => confirm.current?.confirmLabel || t("common.confirm"));
const cancelLabel = computed(() => confirm.current?.cancelLabel || t("common.cancel"));
const danger = computed(() => Boolean(confirm.current?.danger));

watch(() => confirm.current, (pending) => {
  if (!pending) return;
  void nextTick(() => cancelButtonRef.value?.focus());
});

onBeforeUnmount(() => {
  if (confirm.current) confirm.cancel();
});
</script>

<template>
  <AppModal
    :open="open"
    :title="title"
    role="alertdialog"
    overlay-class="confirm-overlay"
    dialog-class="confirm-dialog"
    close-class="confirm-dialog-close"
    footer-class="confirm-dialog-actions"
    title-id="confirm-dialog-title"
    described-by="confirm-dialog-message"
    @close="confirm.cancel()"
  >
    <p id="confirm-dialog-message" class="confirm-dialog-message">{{ message }}</p>
    <template #footer>
      <button
        ref="cancelButtonRef"
        type="button"
        class="confirm-dialog-btn confirm-dialog-cancel"
        data-autofocus
        @click="confirm.cancel()"
      >{{ cancelLabel }}</button>
      <button
        type="button"
        class="confirm-dialog-btn confirm-dialog-accept"
        :class="{ 'is-danger': danger }"
        @click="confirm.accept()"
      >{{ confirmLabel }}</button>
    </template>
  </AppModal>
</template>
