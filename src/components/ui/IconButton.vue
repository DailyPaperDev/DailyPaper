<script setup lang="ts">
import { computed, useAttrs } from "vue";
import AppIcon from "./AppIcon.vue";
import type { IconName } from "../../domain";

defineOptions({ inheritAttrs: false });

const props = withDefaults(defineProps<{
  icon?: IconName;
  label?: string;
  tooltip?: string;
  active?: boolean;
  disabled?: boolean;
}>(), {
  icon: undefined,
  label: undefined,
  tooltip: undefined,
  active: false,
  disabled: false,
});

const attrs = useAttrs();
const rootAttrs = computed(() => {
  const { class: _class, ...rest } = attrs;
  return rest;
});
</script>

<template>
  <button
    type="button"
    v-bind="rootAttrs"
    class="icon-btn"
    :class="[{ 'is-active': active }, attrs.class]"
    :disabled="disabled"
    :aria-label="label"
    :data-tooltip="tooltip"
  >
    <slot><AppIcon v-if="icon" :name="icon" /></slot>
  </button>
</template>
