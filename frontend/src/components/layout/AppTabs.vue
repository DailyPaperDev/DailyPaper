<script setup lang="ts">
import { computed } from "vue";
import { useRoute, useRouter } from "vue-router";
import { useContentStore } from "../../stores/content";

const route = useRoute();
const router = useRouter();
const content = useContentStore();
const favoriteCount = computed(() => content.favorites.length);
const tabs = [
  { id: "recommend", label: "每日推荐" },
  { id: "favorites", label: "收藏夹" },
  { id: "daily", label: "日报归档" },
  { id: "preferences", label: "偏好" },
  { id: "settings", label: "设置" },
];

function go(name: string): void {
  if (route.name !== name) void router.push({ name });
}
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
          :class="{ 'is-active': route.name === tab.id }"
          :data-tab="tab.id"
          :aria-current="route.name === tab.id ? 'page' : 'false'"
          @click="go(tab.id)"
        >
          {{ tab.label }}<span v-if="tab.id === 'favorites'" class="tab-count" id="favorites-count">{{ favoriteCount ? ` ${favoriteCount}` : "" }}</span>
        </button>
      </nav>
    </div>
  </div>
</template>
