<script setup lang="ts">
import { onMounted, watch } from "vue";
import { useRoute } from "vue-router";
import PaperCard from "../components/paper/PaperCard.vue";
import { applyQueryPatch, currentRouteTarget, useRouteWriter } from "../composables/useUrlQuery";
import { parseListRouteState } from "../domain/urlState";
import { useFavoritesStore } from "../stores/favorites";
import { usePreferencesStore } from "../stores/preferences";
import { DEFAULT_PAGE_SIZE, PAGE_SIZE_OPTIONS, useUiStore } from "../stores/ui";

const route = useRoute();
const writer = useRouteWriter();
const ui = useUiStore();
const favorites = useFavoritesStore();
const preferences = usePreferencesStore();
let hydrated = false;

function writeRoute(): void {
  if (!hydrated) return;
  void writer.write((current) => {
    if (current.name !== "favorites") return null;
    const query = applyQueryPatch(current.query, {
      page: favorites.page > 1 ? favorites.page : null,
      pageSize: ui.pageSize !== DEFAULT_PAGE_SIZE ? ui.pageSize : null,
    });
    return currentRouteTarget(current, query);
  });
}

function syncFromRoute(force = false): void {
  if (route.name !== "favorites") return;
  const state = parseListRouteState(route.query, PAGE_SIZE_OPTIONS);
  const pageSizeChanged = state.pageSize !== null && state.pageSize !== ui.pageSize;
  if (pageSizeChanged) ui.setPageSize(state.pageSize!);
  const same = favorites.loaded && favorites.page === state.page;
  if (force || !same || pageSizeChanged) {
    void favorites.applyRouteState(state.page).finally(() => {
      hydrated = true;
      writeRoute();
    });
  } else {
    hydrated = true;
    writeRoute();
  }
}

watch(() => route.fullPath, () => {
  if (route.name !== "favorites" || writer.isWriting()) return;
  syncFromRoute();
});
watch(() => [favorites.page, ui.pageSize], () => {
  writeRoute();
});

onMounted(() => {
  syncFromRoute(true);
});

function onPageSizeChange(event: Event): void {
  favorites.setPageSize(Number((event.target as HTMLSelectElement).value));
}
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
        :hidden="favorites.totalFavorites === 0"
        @click="favorites.exportFavoritesMarkdown"
      >导出 Markdown</button>
    </div>

    <div v-if="favorites.total > 0" class="pagination-bar" id="favorites-pagination" aria-label="收藏夹分页">
      <label class="pagination-size" for="favorites-page-size">每页</label>
      <select
        id="favorites-page-size"
        class="control-select"
        aria-label="每页显示篇数"
        :value="ui.pageSize"
        @change="onPageSizeChange"
      >
        <option v-for="size in PAGE_SIZE_OPTIONS" :key="size" :value="size">{{ size }} 篇</option>
      </select>
      <span class="pagination-info">第 {{ favorites.page }} / {{ favorites.totalPages }} 页 · 共 {{ favorites.total }} 篇</span>
      <button
        type="button"
        class="text-btn"
        data-action="prev-page"
        :disabled="!favorites.hasPrev"
        @click="favorites.setPage(favorites.page - 1)"
      >上一页</button>
      <button
        type="button"
        class="text-btn"
        data-action="next-page"
        :disabled="!favorites.hasNext"
        @click="favorites.setPage(favorites.page + 1)"
      >下一页</button>
    </div>

    <p v-if="favorites.error" class="settings-status settings-error" role="alert">{{ favorites.error }}</p>

    <section v-if="favorites.visiblePapers.length" class="paper-list" id="favorites-list" aria-live="polite">
      <PaperCard
        v-for="paper in favorites.visiblePapers"
        :key="paper.id"
        :paper="paper"
        :favorite-tools="true"
      />
    </section>
    <div v-else id="favorites-empty" aria-live="polite">
      <div v-if="favorites.totalFavorites === 0 && !favorites.loading" class="empty-state">
        <p class="empty-title">收藏夹还是空的。</p>
        <p>点“☆ 收藏”加入。</p>
      </div>
      <div v-else-if="!favorites.loading" class="empty-state">
        <p class="empty-title">收藏的论文当前都被隐藏。</p>
        <button
          type="button"
          class="text-btn"
          data-action="show-hidden"
          @click="preferences.toggleHidden"
        >显示已隐藏的 {{ favorites.hiddenCount }} 篇</button>
      </div>
    </div>
  </section>
</template>
