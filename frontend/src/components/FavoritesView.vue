<script setup>
import { computed } from "vue";
import PaperCard from "./PaperCard.vue";
import {
  exportFavoritesMarkdown,
  favoritePapers,
  hiddenCountIn,
  state,
  toggleHidden,
} from "../store";

const favorites = computed(() => state.data.favorites || []);
const all = computed(() => favoritePapers());
const eligible = computed(() => {
  if (state.showHidden) return all.value;
  const ratings = state.data.feedback.ratings;
  return all.value.filter((paper) => ratings[paper.id] !== 1);
});
const meta = computed(() => favorites.value.length ? `已收藏 ${favorites.value.length} 篇` : "还没有收藏论文");
const hiddenCount = computed(() => hiddenCountIn(all.value));
</script>

<template>
  <section class="tab-view" id="favorites-view" aria-label="收藏夹">
    <div class="view-head">
      <div>
        <h2 class="section-title">收藏夹</h2>
        <p class="recommend-meta" id="favorites-meta">{{ meta }}</p>
      </div>
      <button
        type="button"
        class="text-btn"
        id="export-favorites-button"
        :hidden="favorites.length === 0"
        @click="exportFavoritesMarkdown"
      >导出 Markdown</button>
    </div>
    <section class="paper-list" id="favorites-list" aria-live="polite" :hidden="eligible.length === 0">
      <PaperCard v-for="paper in eligible" :key="paper.id" :paper="paper" :tokens="[]" :favorite-tools="true" />
    </section>
    <div class="empty-state" id="favorites-empty" :hidden="eligible.length !== 0">
      <template v-if="!all.length">
        <p class="empty-title">收藏夹还是空的。</p>
        <p>点“☆ 收藏”加入。</p>
      </template>
      <template v-else>
        <p class="empty-title">收藏的论文当前都被隐藏。</p>
        <button type="button" class="text-btn" data-action="show-hidden" @click="toggleHidden">
          显示已隐藏的 {{ hiddenCount }} 篇
        </button>
      </template>
    </div>
  </section>
</template>
