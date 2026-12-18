<script setup lang="ts">
import type { FitInfo } from "../../types/api";

defineProps<{ fit: FitInfo | null }>();
</script>

<template>
  <p v-if="fit" class="entry-fit" :class="`is-${fit.tone}`">
    <span class="fit-score">偏好匹配 {{ fit.match }}%</span>
    <span class="fit-reason">{{ fit.reason }}</span>
  </p>
</template>
