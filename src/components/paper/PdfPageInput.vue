<script setup lang="ts">
import { nextTick, ref, watch } from "vue";

const props = defineProps<{
  page: number;
  pageCount: number;
  ready: boolean;
}>();

const emit = defineEmits<{
  (event: "go", page: number): void;
}>();

const inputRef = ref<HTMLInputElement | null>(null);
const draft = ref("");

function currentText(): string {
  return props.ready ? String(props.page) : "";
}

watch(
  () => [props.page, props.ready] as const,
  () => {
    if (document.activeElement !== inputRef.value) draft.value = currentText();
  },
  { immediate: true },
);

function onFocus(): void {
  draft.value = currentText();
  void nextTick(() => inputRef.value?.select());
}

function commit(): void {
  if (!props.ready || !props.pageCount) {
    draft.value = "";
    return;
  }
  const raw = draft.value.trim();
  if (!/^\d+$/.test(raw)) {
    draft.value = currentText();
    return;
  }
  const parsed = Number.parseInt(raw, 10);
  if (!Number.isFinite(parsed) || parsed < 1) {
    draft.value = currentText();
    return;
  }
  const target = Math.min(props.pageCount, Math.max(1, parsed));
  draft.value = String(target);
  if (target !== props.page) emit("go", target);
}

function onEnter(): void {
  commit();
  inputRef.value?.blur();
}

function onEscape(): void {
  draft.value = currentText();
  inputRef.value?.blur();
}
</script>

<template>
  <span class="pdf-page-status" id="pdf-page-status" role="group" aria-label="PDF 页码">
    <input
      ref="inputRef"
      class="pdf-page-input"
      :value="draft"
      type="text"
      inputmode="numeric"
      pattern="[0-9]*"
      maxlength="7"
      spellcheck="false"
      autocomplete="off"
      :disabled="!ready || !pageCount"
      :aria-label="ready ? `当前第 ${page} 页，共 ${pageCount} 页；输入页码后按回车跳转` : 'PDF 页码'"
      @focus="onFocus"
      @input="draft = ($event.target as HTMLInputElement).value"
      @keydown.enter.prevent="onEnter"
      @keydown.esc.stop.prevent="onEscape"
      @blur="commit"
    >
    <span class="pdf-page-total" aria-hidden="true">/ {{ ready ? pageCount : "…" }}</span>
  </span>
</template>
