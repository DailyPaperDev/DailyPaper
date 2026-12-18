<script setup lang="ts">
import { usePreferencesStore } from "../../stores/preferences";
import { useRecommendationStore } from "../../stores/recommendation";

const recommendation = useRecommendationStore();
const preferences = usePreferencesStore();
</script>

<template>
  <div class="empty-state" id="recommend-empty" :hidden="!recommendation.showEmpty">
    <template v-if="!recommendation.record">
      <p class="empty-title">{{ recommendation.recommendMessage || "暂时没有可推荐的论文。" }}</p>
    </template>
    <template v-else-if="!Array.isArray(recommendation.record.recommendedIds)">
      <p class="empty-title">{{ recommendation.recommendMessage || "正在准备这一天的每日推荐…" }}</p>
    </template>
    <template v-else-if="!recommendation.complete">
      <p class="empty-title">今日推荐的论文当前都已隐藏。</p>
      <button
        v-if="recommendation.hiddenRecommended"
        type="button"
        class="text-btn"
        data-action="show-hidden"
        @click="preferences.toggleHidden"
      >显示已隐藏的 {{ recommendation.hiddenRecommended }} 篇</button>
    </template>
    <template v-else>
      <p class="empty-title">论文池中的论文当前都已隐藏。</p>
      <button
        v-if="recommendation.hiddenAll"
        type="button"
        class="text-btn"
        data-action="show-hidden"
        @click="preferences.toggleHidden"
      >显示已隐藏的 {{ recommendation.hiddenAll }} 篇</button>
    </template>
  </div>
</template>
