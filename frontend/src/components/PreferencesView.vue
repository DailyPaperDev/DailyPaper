<script setup>
import { computed } from "vue";
import { clearAllRatings, hiddenCountIn, state, toggleHidden } from "../store";

const rec = computed(() => state.data.recommendation);
const stats = computed(() => rec.value.stats);
const hiddenCount = computed(() => hiddenCountIn(state.data.papers));
</script>

<template>
  <section class="tab-view" id="preferences-view" aria-label="偏好">
    <div class="preferences-panel" id="preferences-panel">
      <h2 class="section-title">偏好</h2>
      <template v-if="!stats.rated">
        <p class="pref-line">尚未评分</p>
      </template>
      <template v-else>
        <p class="pref-line">已评 {{ stats.rated }} 篇</p>
        <p class="pref-line">
          正向 {{ stats.positive }} · 负向 {{ stats.negative }}<template v-if="stats.neutral"> · 中性 {{ stats.neutral }}</template>
        </p>
        <p v-if="rec.positiveTags.length" class="pref-line">
          偏好：<span class="pos-text">{{ rec.positiveTags.slice(0, 4).join("、") }}</span>
        </p>
        <p v-if="rec.negativeTags.length" class="pref-line">
          减少：<span class="neg-text">{{ rec.negativeTags.slice(0, 3).join("、") }}</span>
        </p>
        <p v-if="hiddenCount" class="pref-line">
          已隐藏 {{ hiddenCount }} 篇
          <button type="button" id="toggle-hidden" @click="toggleHidden">{{ state.showHidden ? "收起" : "显示" }}</button>
        </p>
        <p class="pref-actions">
          <button
            type="button"
            id="clear-ratings"
            :class="{ 'is-armed': state.clearArmed }"
            @click="clearAllRatings"
          >{{ state.clearArmed ? "再次点击确认清空" : "清空评分" }}</button>
        </p>
      </template>
    </div>
  </section>
</template>
