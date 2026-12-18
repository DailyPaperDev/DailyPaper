<script setup lang="ts">
import { computed } from "vue";
import PaperCard from "../components/paper/PaperCard.vue";
import { hiddenCountIn } from "../domain";
import { useContentStore } from "../stores/content";
import { useFavoritesStore } from "../stores/favorites";
import { usePreferencesStore } from "../stores/preferences";

const content = useContentStore();
const favorites = useFavoritesStore();
const preferences = usePreferencesStore();
const hiddenCount = computed(() => hiddenCountIn(favorites.all, content.feedback?.ratings || {}));
</script>

<template>
  <section class="tab-view" id="favorites-view" aria-label="收藏夹">
    <div class="view-head">
      <div>
        <h2 class="section-title">收藏夹</h2>
        <p class="recommend-meta" id="favorites-meta">{{ favorites.meta }}</p>
      </div>
      <button
        type="button"
        class="text-btn"
        id="export-favorites-button"
        :hidden="favorites.favorites.length === 0"
        @click="favorites.exportFavoritesMarkdown"
      >导出 Markdown</button>
    </div>

    <section v-if="favorites.eligible.length" class="paper-list" id="favorites-list" aria-live="polite">
      <PaperCard
        v-for="paper in favorites.eligible"
        :key="paper.id"
        :paper="paper"
        :favorite-tools="true"
      />
    </section>
    <div v-else id="favorites-empty" aria-live="polite">
      <div v-if="!favorites.all.length" class="empty-state">
        <p class="empty-title">收藏夹还是空的。</p>
        <p>点“☆ 收藏”加入。</p>
      </div>
      <div v-else class="empty-state">
        <p class="empty-title">收藏的论文当前都被隐藏。</p>
        <button
          type="button"
          class="text-btn"
          data-action="show-hidden"
          @click="preferences.toggleHidden"
        >显示已隐藏的 {{ hiddenCount }} 篇</button>
      </div>
    </div>
  </section>
</template>
