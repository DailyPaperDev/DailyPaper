<script setup lang="ts">
import { computed } from "vue";
import { useRoute, useRouter } from "vue-router";
import { iconSvg } from "../../domain";
import { useContentStore } from "../../stores/content";
import { useThemeStore } from "../../stores/theme";

const route = useRoute();
const router = useRouter();
const content = useContentStore();
const theme = useThemeStore();
const favoriteCount = computed(() => content.favoriteCount);
const tabs = [
  { id: "recommend", label: "每日推荐" },
  { id: "favorites", label: "收藏夹" },
  { id: "daily", label: "论文池" },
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
      <div class="desktop-app-brand" aria-label="DailyPaper">DailyPaper</div>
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
      <button
        type="button"
        class="icon-btn theme-toggle"
        id="theme-toggle"
        :data-tooltip="theme.resolved === 'dark' ? '浅色模式' : '深色模式'"
        :aria-label="theme.resolved === 'dark' ? '切换为浅色模式' : '切换为深色模式'"
        @click="theme.toggle()"
      >
        <span class="icon-svg" aria-hidden="true" v-html="iconSvg(theme.resolved === 'dark' ? 'sun' : 'moon')"></span>
      </button>
    </div>
  </div>
</template>
