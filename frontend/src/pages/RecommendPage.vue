<script setup lang="ts">
import { onMounted } from "vue";
import PaperList from "../components/common/PaperList.vue";
import RecommendEmptyState from "../components/recommend/RecommendEmptyState.vue";
import RecommendGroup from "../components/recommend/RecommendGroup.vue";
import RecommendHeader from "../components/recommend/RecommendHeader.vue";
import { useRecommendationStore } from "../stores/recommendation";

const recommendation = useRecommendationStore();

onMounted(async () => {
  await recommendation.ensureDailyRecommendation();
  recommendation.rebuildOrder();
});
</script>

<template>
  <section class="tab-view" id="recommend-view" aria-label="每日推荐">
    <RecommendHeader />
    <div class="recommend-groups" id="recommend-list" aria-live="polite" :hidden="!recommendation.hasGroups">
      <template v-if="recommendation.record && Array.isArray(recommendation.record.recommendedIds) && !recommendation.complete">
        <PaperList v-if="recommendation.incompleteShown.length" :papers="recommendation.incompleteShown" />
      </template>
      <template v-else-if="recommendation.record && Array.isArray(recommendation.record.recommendedIds) && recommendation.complete">
        <RecommendGroup
          v-if="recommendation.recommendedShown.length"
          title="今日推荐"
          :papers="recommendation.recommendedShown"
        />
        <RecommendGroup
          v-if="recommendation.others.length"
          title="其他论文 · 按感兴趣程度"
          :papers="recommendation.others"
        />
      </template>
    </div>
    <RecommendEmptyState />
  </section>
</template>
