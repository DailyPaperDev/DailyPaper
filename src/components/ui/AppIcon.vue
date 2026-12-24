<script setup lang="ts">
import { iconSvg, type IconName } from "../../domain";

withDefaults(defineProps<{
  name: IconName;
  decorative?: boolean;
  label?: string;
  spinning?: boolean;
  expanded?: boolean;
}>(), {
  decorative: true,
  label: undefined,
  spinning: false,
  expanded: false,
});
</script>

<template>
  <span
    class="icon-svg"
    :class="{ 'is-spinning': spinning, 'is-expanded': expanded }"
    :aria-hidden="decorative ? 'true' : undefined"
    :role="decorative ? undefined : 'img'"
    :aria-label="decorative ? undefined : label"
    v-html="iconSvg(name)"
  ></span>
</template>
