<script setup lang="ts">
import AppSwitch from "./AppSwitch.vue";

withDefaults(defineProps<{
  label: string;
  checked: boolean;
  id?: string;
  disabled?: boolean;
  ariaLabel?: string;
}>(), {
  id: undefined,
  disabled: false,
  ariaLabel: undefined,
});

const emit = defineEmits<{
  (event: "change", value: boolean): void;
}>();
</script>

<template>
  <label class="settings-row-toggle" :for="id">
    <strong>{{ label }}</strong>
    <AppSwitch
      :id="id"
      :checked="checked"
      :disabled="disabled"
      :aria-label="ariaLabel"
      @change="emit('change', $event)"
    />
  </label>
</template>
