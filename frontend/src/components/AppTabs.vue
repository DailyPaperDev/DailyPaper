<script setup>
import { computed } from "vue";
import { state, switchTab } from "../store";

const favoriteCount = computed(() => state.data?.favorites?.length || 0);
const tabs = [
  { id: "recommend", label: "每日推荐" },
  { id: "favorites", label: "收藏夹" },
  { id: "daily", label: "日报归档" },
  { id: "preferences", label: "偏好" },
  { id: "settings", label: "设置" },
];
</script>

<template>
  <div class="sticky-bar" id="sticky-bar">
    <div class="page-width sticky-bar-inner">
      <nav class="view-tabs" aria-label="主要视图">
        <button
          v-for="tab in tabs"
          :key="tab.id"
          type="button"
          class="view-tab"
          :class="{ 'is-active': state.tab === tab.id }"
          :data-tab="tab.id"
          :aria-current="state.tab === tab.id ? 'page' : 'false'"
          @click="switchTab(tab.id)"
        >
          {{ tab.label }}<span v-if="tab.id === 'favorites'" class="tab-count" id="favorites-count">{{ favoriteCount ? ` ${favoriteCount}` : "" }}</span>
        </button>
      </nav>
    </div>
  </div>
</template>
