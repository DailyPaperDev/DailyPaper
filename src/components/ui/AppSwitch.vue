<script setup lang="ts">
import { computed } from "vue";

const props = withDefaults(defineProps<{
  modelValue?: boolean;
  checked?: boolean;
  disabled?: boolean;
  ariaLabel?: string;
  id?: string;
}>(), {
  modelValue: undefined,
  checked: undefined,
  disabled: false,
  ariaLabel: undefined,
  id: undefined,
});

const emit = defineEmits<{
  (event: "update:modelValue", value: boolean): void;
  (event: "update:checked", value: boolean): void;
  (event: "change", value: boolean): void;
}>();

const isChecked = computed(() => props.modelValue ?? props.checked ?? false);

function onChange(event: Event): void {
  const value = (event.target as HTMLInputElement).checked;
  emit("update:modelValue", value);
  emit("update:checked", value);
  emit("change", value);
}
</script>

<template>
  <span class="app-switch" :class="{ 'is-disabled': disabled }">
    <input
      :id="id"
      type="checkbox"
      role="switch"
      :checked="isChecked"
      :disabled="disabled"
      :aria-label="ariaLabel"
      :aria-checked="isChecked ? 'true' : 'false'"
      @change="onChange"
    >
    <span class="app-switch-track" aria-hidden="true"></span>
    <span v-if="$slots.default" class="app-switch-label"><slot /></span>
  </span>
</template>
