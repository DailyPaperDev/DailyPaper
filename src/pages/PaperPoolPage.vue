<script setup lang="ts">
import { onMounted, watch } from "vue";
import { useRoute } from "vue-router";
import PoolControls from "../components/pool/PoolControls.vue";
import PaperCard from "../components/paper/PaperCard.vue";
import AppSelect from "../components/ui/AppSelect.vue";
import { applyQueryPatch, useRouteWriter } from "../composables/useUrlQuery";
import { parsePoolRouteState, type PoolRouteState } from "../domain/urlState";
import { usePoolStore } from "../stores/pool";
import { DEFAULT_PAGE_SIZE, PAGE_SIZE_OPTIONS, useUiStore } from "../stores/ui";
import { computed } from "vue";
import { useI18n } from "vue-i18n";

const { t } = useI18n();
const route = useRoute();
const writer = useRouteWriter();
const ui = useUiStore();
const pool = usePoolStore();
let hydrated = false;

function sameAsRoute(state: PoolRouteState): boolean {
  return pool.loaded
    && pool.date === state.date
    && pool.query === state.query
    && pool.keyword === state.keyword
    && pool.journal === state.journal
    && pool.published === state.published
    && pool.sort === state.sort
    && pool.page === state.page;
}

function writeRoute(): void {
  if (!hydrated) return;
  void writer.write((current) => {
    if (current.name !== "daily") return null;
    const query = applyQueryPatch(current.query, {
      q: pool.query || null,
      keyword: pool.keyword || null,
      journal: pool.journal !== "all" ? pool.journal : null,
      published: pool.published || null,
      sort: pool.sort !== "published" ? pool.sort : null,
      page: pool.page > 1 ? pool.page : null,
      pageSize: ui.pageSize !== DEFAULT_PAGE_SIZE ? ui.pageSize : null,
    });
    return { name: "daily", params: pool.date ? { date: pool.date } : {}, query, hash: current.hash };
  });
}

function syncFromRoute(): void {
  if (route.name !== "daily") return;
  const state = parsePoolRouteState(route.params.date, route.query, PAGE_SIZE_OPTIONS);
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

const pageSizeOptions = computed(() => PAGE_SIZE_OPTIONS.map((size) => ({
  value: size,
  label: t("pager.pageSizeOptionShort", { size }),
})));

function onPageSizeChange(value: string): void {
  pool.setPageSize(Number(value));
}

watch(() => route.fullPath, () => {
  if (route.name !== "daily" || writer.isWriting()) return;
  syncFromRoute();
});
watch(() => [pool.date, pool.query, pool.keyword, pool.journal, pool.published, pool.sort, pool.page, ui.pageSize], () => {
  writeRoute();
});
onMounted(syncFromRoute);
</script>

<template>
  <section class="tab-view" id="daily-view" :aria-label="t('pool.title')">
    <div class="view-head">
      <div>
        <h2 class="section-title" id="pool-title">{{ t("pool.title") }}</h2>
      </div>
    </div>

    <PoolControls />

    <div v-if="pool.total > 0" class="pagination-bar" id="archive-pagination" :aria-label="t('pool.paginationAria')">
      <label class="pagination-size" for="archive-page-size">{{ t("pager.perPage") }}</label>
      <AppSelect
        id="archive-page-size"
        class="is-page-size is-compact"
        :model-value="ui.pageSize"
        :options="pageSizeOptions"
        :aria-label="t('pager.perPageAria')"
        @update:model-value="onPageSizeChange"
      />
      <span class="pagination-info">{{ t("pager.info", { page: pool.page, totalPages: pool.totalPages, total: pool.total }) }}</span>
      <button
        type="button"
        class="text-btn"
        data-action="prev-page"
        :disabled="!pool.hasPrev"
        @click="pool.setPage(pool.page - 1)"
      >{{ t("pager.prev") }}</button>
      <button
        type="button"
        class="text-btn"
        data-action="next-page"
        :disabled="!pool.hasNext"
        @click="pool.setPage(pool.page + 1)"
      >{{ t("pager.next") }}</button>
    </div>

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
  </section>
</template>
