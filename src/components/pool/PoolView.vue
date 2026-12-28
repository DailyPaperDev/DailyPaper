<script setup lang="ts">
import { onMounted, watch } from "vue";
import { useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import PoolControls from "./PoolControls.vue";
import PaperCard from "../paper/PaperCard.vue";
import PagerBar from "../ui/PagerBar.vue";
import { applyQueryPatch, currentRouteTarget, useRouteWriter } from "../../composables/useUrlQuery";
import { parsePoolRouteState, type PoolRouteState } from "../../domain/urlState";
import { usePoolStore } from "../../stores/pool";
import { DEFAULT_PAGE_SIZE, PAGE_SIZE_OPTIONS, useUiStore } from "../../stores/ui";

const { t } = useI18n();
const route = useRoute();
const writer = useRouteWriter();
const ui = useUiStore();
const pool = usePoolStore();
let hydrated = false;

function isPoolView(): boolean {
  return route.name === "recommend" && route.query.view === "pool";
}

function sameAsRoute(state: PoolRouteState): boolean {
  return pool.loaded
    && pool.date === state.date
    && pool.query === state.query
    && pool.keyword === state.keyword
    && pool.keywords.length === state.keywords.length
    && pool.keywords.every((item, index) => item === state.keywords[index])
    && pool.journal === state.journal
    && pool.published === state.published
    && pool.sort === state.sort
    && pool.page === state.page;
}

function writeRoute(): void {
  if (!hydrated || !isPoolView()) return;
  void writer.write((current) => {
    if (current.name !== "recommend" || current.query.view !== "pool") return null;
    const query = applyQueryPatch(current.query, {
      view: "pool",
      poolDate: pool.date || null,
      q: pool.query || null,
      keyword: pool.keywords.length === 1 ? pool.keywords[0] : null,
      journal: pool.journal !== "all" ? pool.journal : null,
      published: pool.published || null,
      sort: pool.sort !== "published" ? pool.sort : null,
      page: pool.page > 1 ? pool.page : null,
      pageSize: ui.pageSize !== DEFAULT_PAGE_SIZE ? ui.pageSize : null,
    });
    if (pool.keywords.length > 1) {
      query.keywords = [...pool.keywords];
    } else {
      delete query.keywords;
    }
    return currentRouteTarget(current, query);
  });
}

function syncFromRoute(): void {
  if (!isPoolView()) return;
  const state = parsePoolRouteState(route.query.poolDate, route.query, PAGE_SIZE_OPTIONS);
  const pageSizeChanged = state.pageSize !== null && state.pageSize !== ui.pageSize;
  if (pageSizeChanged) ui.setPageSize(state.pageSize!);
  if (pageSizeChanged || !sameAsRoute(state)) pool.applyRouteState(state);
  hydrated = true;
  writeRoute();
}

function showAllDates(): void {
  pool.setDate(null);
}

function resetFilters(): void {
  pool.resetFilters();
}

watch(() => route.fullPath, () => {
  if (!isPoolView() || writer.isWriting()) return;
  syncFromRoute();
});
watch(
  () => [pool.date, pool.query, pool.keywords, pool.journal, pool.published, pool.sort, pool.page, ui.pageSize],
  () => writeRoute(),
);
onMounted(syncFromRoute);
</script>

<template>
  <div class="recommend-view-body pool-view" id="pool-view" :aria-label="t('pool.title')">
    <PoolControls />

    <PagerBar
      v-if="pool.total > 0"
      id="archive-pagination"
      :aria-label="t('pool.paginationAria')"
      :page="pool.page"
      :total-pages="pool.totalPages"
      :total="pool.total"
      :has-prev="pool.hasPrev"
      :has-next="pool.hasNext"
      show-page-size
      page-size-id="archive-page-size"
      @prev="pool.setPage(pool.page - 1)"
      @next="pool.setPage(pool.page + 1)"
      @update:page-size="pool.setPageSize"
    />

    <p v-if="pool.error" class="settings-status settings-error" role="alert">{{ pool.error }}</p>

    <section v-if="pool.visiblePapers.length" class="paper-list" id="paper-list" aria-live="polite">
      <PaperCard
        v-for="paper in pool.visiblePapers"
        :key="paper.id"
        :paper="paper"
        :tokens="pool.tokens"
      />
    </section>
    <section v-else class="paper-list" id="paper-list" aria-live="polite">
      <div v-if="pool.loaded && pool.baseTotal === 0 && pool.date && !pool.loading" class="empty-state">
        <p class="empty-title">{{ t("pool.emptyDate") }}</p>
        <button type="button" class="text-btn" data-action="all-dates" @click="showAllDates">{{ t("pool.viewAllDates") }}</button>
      </div>
      <div v-else-if="pool.loaded && pool.baseTotal === 0 && !pool.loading" class="empty-state">
        <p class="empty-title">{{ t("pool.emptyPool") }}</p>
      </div>
      <div v-else-if="pool.loaded && !pool.loading" class="empty-state">
        <p class="empty-title">{{ t("pool.emptyFiltered") }}</p>
        <button type="button" class="text-btn" data-action="reset-filters" @click="resetFilters">{{ t("pool.resetFilters") }}</button>
      </div>
    </section>
  </div>
</template>
