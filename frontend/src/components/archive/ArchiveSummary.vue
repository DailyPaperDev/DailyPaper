<script setup lang="ts">
import { useArchiveStore } from "../../stores/archive";

const archive = useArchiveStore();
</script>

<template>
  <div class="summary-row">
    <p id="result-line" aria-live="polite">
      显示 <strong>{{ archive.visiblePapers.length }}</strong> / {{ archive.eligiblePapers.length }} 篇
      <template v-if="archive.tokens.length">
        · 关键词：<template v-for="(token, index) in archive.tokens" :key="index"><template v-if="index"> + </template>“{{ token }}”</template>
      </template>
      <template v-if="archive.sort === 'interest'"> · 按兴趣程度排序</template>
    </p>
    <p id="run-line">{{ archive.runLine }}</p>
  </div>
</template>
