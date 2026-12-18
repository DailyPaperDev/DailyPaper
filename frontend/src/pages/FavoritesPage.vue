<script setup lang="ts">
import PaperList from "../components/common/PaperList.vue";
import FavoritesEmptyState from "../components/favorites/FavoritesEmptyState.vue";
import ViewHeader from "../components/layout/ViewHeader.vue";
import { useFavoritesStore } from "../stores/favorites";

const favorites = useFavoritesStore();
</script>

<template>
  <section class="tab-view" id="favorites-view" aria-label="收藏夹">
    <ViewHeader title="收藏夹" :meta="favorites.meta" meta-id="favorites-meta">
      <template #actions>
        <button
          type="button"
          class="text-btn"
          id="export-favorites-button"
          :hidden="favorites.favorites.length === 0"
          @click="favorites.exportFavoritesMarkdown"
        >导出 Markdown</button>
      </template>
    </ViewHeader>
    <PaperList
      v-if="favorites.eligible.length"
      id="favorites-list"
      :papers="favorites.eligible"
      :favorite-tools="true"
    />
    <div v-else id="favorites-empty" aria-live="polite">
      <FavoritesEmptyState />
    </div>
  </section>
</template>
