<script setup lang="ts">
import { onMounted, watch } from "vue";
import { useRoute } from "vue-router";
import PaperCard from "../components/paper/PaperCard.vue";
import PagerBar from "../components/ui/PagerBar.vue";
import { applyQueryPatch, currentRouteTarget, useRouteWriter } from "../composables/useUrlQuery";
import { parseListRouteState } from "../domain/urlState";
import { useFavoritesStore } from "../stores/favorites";
import { usePreferencesStore } from "../stores/preferences";
import { DEFAULT_PAGE_SIZE, PAGE_SIZE_OPTIONS, useUiStore } from "../stores/ui";
import { useI18n } from "vue-i18n";

const { t } = useI18n();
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
</script>

<template>
  <section class="tab-view" id="favorites-view" :aria-label="t('favorites.aria')">
    <div class="view-head">
      <div>
        <h2 class="section-title">{{ t("favorites.title") }}</h2>
      </div>
      <button
        type="button"
        class="text-btn"
        id="export-favorites-button"
        :hidden="favorites.totalFavorites === 0"
        @click="favorites.exportFavoritesMarkdown"
      >{{ t("favorites.exportMarkdown") }}</button>
    </div>

    <PagerBar
      v-if="favorites.total > 0"
      id="favorites-pagination"
      :aria-label="t('favorites.paginationAria')"
      :page="favorites.page"
      :total-pages="favorites.totalPages"
      :total="favorites.total"
      :has-prev="favorites.hasPrev"
      :has-next="favorites.hasNext"
      show-page-size
      page-size-id="favorites-page-size"
      @prev="favorites.setPage(favorites.page - 1)"
      @next="favorites.setPage(favorites.page + 1)"
      @update:page-size="favorites.setPageSize"
    />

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
      <div v-if="favorites.loaded && favorites.totalFavorites === 0 && !favorites.loading" class="empty-state">
        <p class="empty-title">{{ t("favorites.empty") }}</p>
      </div>
      <div v-else-if="favorites.loaded && !favorites.loading" class="empty-state">
        <p class="empty-title">{{ t("favorites.hiddenAll") }}</p>
        <button
          type="button"
          class="text-btn"
          data-action="show-hidden"
          @click="preferences.toggleHidden"
        >{{ t("favorites.showHidden", { count: favorites.hiddenCount }) }}</button>
      </div>
    </div>
  </section>
</template>
