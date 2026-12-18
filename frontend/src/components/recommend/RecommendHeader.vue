<script setup lang="ts">
import { useRecommendationStore } from "../../stores/recommendation";

const recommendation = useRecommendationStore();

async function onDateChange(event: Event): Promise<void> {
  const target = event.target as HTMLSelectElement;
  await recommendation.setDailyDate(target.value);
}
</script>

<template>
  <div class="view-head">
    <div>
      <h2 class="section-title" id="recommend-title">{{ recommendation.title }}</h2>
      <p class="recommend-meta" id="recommend-meta">{{ recommendation.meta }}</p>
      <div class="view-tools">
        <label class="sr-only" for="daily-date-select">选择推荐日期</label>
        <select
          id="daily-date-select"
          class="control-select"
          aria-label="选择推荐日期"
          :value="recommendation.record?.date || ''"
          :disabled="recommendation.records.length <= 1"
          @change="onDateChange"
        >
          <option v-for="item in recommendation.records" :key="item.date" :value="item.date">
            {{ item.date }} · {{ item.poolCount }} 篇
          </option>
        </select>
      </div>
    </div>
  </div>
</template>
