<script setup lang="ts">
import type { CollectorProgressSource } from "../../types/api";

withDefaults(defineProps<{
  percent: number;
  message: string;
  ariaLabel?: string;
  sources?: readonly CollectorProgressSource[];
  variant?: "inline" | "banner";
}>(), {
  ariaLabel: undefined,
  sources: undefined,
  variant: "inline",
});
</script>

<template>
  <div
    :class="variant === 'banner' ? 'page-width collection-banner' : 'collection-progress'"
    role="status"
    aria-live="polite"
  >
    <div class="progress-meta">
      <span>{{ message }}</span>
      <strong>{{ percent }}%</strong>
    </div>
    <div
      class="progress-track"
      role="progressbar"
      :aria-label="ariaLabel"
      aria-valuemin="0"
      aria-valuemax="100"
      :aria-valuenow="percent"
    >
      <div class="progress-fill" :style="{ width: `${percent}%` }"></div>
    </div>
    <ul v-if="sources?.length" class="progress-sources">
      <li v-for="source in sources" :key="source.source" :class="`is-${source.status}`">
        <span>{{ source.source }}</span>
        <span>{{ source.message }}</span>
      </li>
    </ul>
  </div>
</template>
