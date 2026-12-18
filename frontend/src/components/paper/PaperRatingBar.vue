<script setup lang="ts">
import { computed } from "vue";
import { RATE_BUTTON_LABELS, shortTitleOf } from "../../domain";
import { useContentStore } from "../../stores/content";
import { useFavoritesStore } from "../../stores/favorites";
import { usePreferencesStore } from "../../stores/preferences";
import type { Paper } from "../../types/api";

const props = defineProps<{ paper: Paper }>();
const content = useContentStore();
const favorites = useFavoritesStore();
const preferences = usePreferencesStore();

const currentRating = computed<number | null>(() => content.feedback?.ratings[props.paper.id] || null);
const favorite = computed(() => content.favoriteRecord(props.paper.id));
const labels = computed(() => content.feedback?.ratingsLabels || {});
const ratingAriaLabel = (level: number): string => (
  `将《${shortTitleOf(props.paper)}》的兴趣评为 ${level} 档：${labels.value[String(level)] || ""}`
);
const ratingTitle = (level: number): string => (
  `${level} 档 · ${labels.value[String(level)] || ""}${currentRating.value === level ? "（再次点击取消）" : ""}`
);
</script>

<template>
  <div class="entry-rate" role="group" :aria-label="`对《${shortTitleOf(paper)}》的兴趣程度`">
    <button
      v-for="level in [1, 2, 3, 4, 5]"
      :key="level"
      type="button"
      class="rate-btn"
      :class="`rate-${level}`"
      :data-paper-id="paper.id"
      :data-rating="level"
      :aria-pressed="currentRating === level ? 'true' : 'false'"
      :aria-label="ratingAriaLabel(level)"
      :title="ratingTitle(level)"
      @click="preferences.submitRating(paper.id, level)"
    >{{ RATE_BUTTON_LABELS[level] }}</button>
    <button
      type="button"
      class="fav-btn"
      :class="{ 'is-favorite': favorite }"
      :data-favorite-id="paper.id"
      :aria-pressed="favorite ? 'true' : 'false'"
      :title="favorite ? '移出收藏夹' : '收藏'"
      @click="favorites.toggleFavorite(paper.id, !favorite)"
    >{{ favorite ? "★ 已收藏" : "☆ 收藏" }}</button>
  </div>
</template>
