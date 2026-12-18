<script setup lang="ts">
import { computed } from "vue";
import { hiddenCountIn } from "../domain";
import { useContentStore } from "../stores/content";
import { usePreferencesStore } from "../stores/preferences";
import { useUiStore } from "../stores/ui";

const content = useContentStore();
const preferences = usePreferencesStore();
const ui = useUiStore();
const stats = computed(() => content.recommendation?.stats || { rated: 0, positive: 0, negative: 0, neutral: 0 });
const positiveTags = computed(() => content.recommendation?.positiveTags || []);
const negativeTags = computed(() => content.recommendation?.negativeTags || []);
const hiddenCount = computed(() => hiddenCountIn(content.papers, content.feedback?.ratings || {}));
</script>

<template>
  <section class="tab-view" id="preferences-view" aria-label="偏好">
    <div class="preferences-panel" id="preferences-panel">
      <h2 class="section-title">偏好</h2>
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
        <p v-if="hiddenCount" class="pref-line">
          已隐藏 {{ hiddenCount }} 篇
          <button type="button" id="toggle-hidden" @click="preferences.toggleHidden">{{ ui.showHidden ? "收起" : "显示" }}</button>
        </p>
        <p class="pref-actions">
          <button
            type="button"
            id="clear-ratings"
            :class="{ 'is-armed': preferences.clearArmed }"
            @click="preferences.clearAllRatings"
          >{{ preferences.clearArmed ? "再次点击确认清空" : "清空评分" }}</button>
        </p>
      </template>
    </div>
  </section>
</template>
