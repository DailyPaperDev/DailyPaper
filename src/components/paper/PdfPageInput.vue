<script setup lang="ts">
import { nextTick, ref, watch } from "vue";
import { useI18n } from "vue-i18n";

const { t } = useI18n();

const props = withDefaults(defineProps<{
  page: number;
  pageCount: number;
  ready: boolean;
  active?: boolean;
}>(), { active: true });

const emit = defineEmits<{
  (event: "go", page: number): void;
}>();

const inputRef = ref<HTMLInputElement | null>(null);
const draft = ref("");
let skipBlurCommit = false;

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
  skipBlurCommit = false;
  draft.value = currentText();
  void nextTick(() => inputRef.value?.select());
}

function commit(): void {
  if (!props.ready || !props.pageCount) {
    draft.value = "";
    return;
  }
  const raw = draft.value.trim();
  const parsed = /^\d+$/.test(raw) ? Number.parseInt(raw, 10) : NaN;
  if (!Number.isFinite(parsed) || parsed < 1) {
    draft.value = currentText();
    return;
  }
  const target = Math.min(props.pageCount, parsed);
  draft.value = String(target);
  if (target !== props.page) emit("go", target);
}

function onEnter(): void {
  commit();
  const input = inputRef.value;
  if (input && document.activeElement === input) {
    // Enter 已提交一次，随后触发的 blur 不应重复 emit
    skipBlurCommit = true;
    input.blur();
  }
}

function onEscape(): void {
  draft.value = currentText();
  inputRef.value?.blur();
}

function onBlur(): void {
  if (skipBlurCommit) {
    skipBlurCommit = false;
    return;
  }
  commit();
}
</script>

<template>
  <span class="pdf-page-status" :id="props.active ? 'pdf-page-status' : undefined" role="group" :aria-label="t('pdfPageInput.groupAria')">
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
      :aria-label="ready ? t('pdfPageInput.inputAriaReady', { page, pageCount }) : t('pdfPageInput.inputAriaFallback')"
      @focus="onFocus"
      @input="draft = ($event.target as HTMLInputElement).value"
      @keydown.enter.prevent="onEnter"
      @keydown.esc.stop.prevent="onEscape"
      @blur="onBlur"
    >
    <span class="pdf-page-total" aria-hidden="true">/ {{ ready ? pageCount : "…" }}</span>
  </span>
</template>
