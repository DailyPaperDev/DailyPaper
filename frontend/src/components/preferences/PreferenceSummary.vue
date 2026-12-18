<script setup lang="ts">
import { computed } from "vue";
import { useContentStore } from "../../stores/content";

const content = useContentStore();
const stats = computed(() => content.recommendation?.stats || { rated: 0, positive: 0, negative: 0, neutral: 0 });
const positiveTags = computed(() => content.recommendation?.positiveTags || []);
const negativeTags = computed(() => content.recommendation?.negativeTags || []);
</script>

<template>
  <p v-if="!stats.rated" class="pref-line">尚未评分</p>
  <template v-else>
    <p class="pref-line">已评 {{ stats.rated }} 篇</p>
    <p class="pref-line">
      正向 {{ stats.positive }} · 负向 {{ stats.negative }}<template v-if="stats.neutral"> · 中性 {{ stats.neutral }}</template>
    </p>
    <p v-if="positiveTags.length" class="pref-line">
      偏好：<span class="pos-text">{{ positiveTags.slice(0, 4).join("、") }}</span>
    </p>
    <p v-if="negativeTags.length" class="pref-line">
      减少：<span class="neg-text">{{ negativeTags.slice(0, 3).join("、") }}</span>
    </p>
  </template>
</template>
