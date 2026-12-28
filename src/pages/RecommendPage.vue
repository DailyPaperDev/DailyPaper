<script setup lang="ts">
import { computed, onMounted, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import PaperCard from "../components/paper/PaperCard.vue";
import PoolView from "../components/pool/PoolView.vue";
import AppSelect from "../components/ui/AppSelect.vue";
import CollectionProgress from "../components/ui/CollectionProgress.vue";
import PagerBar from "../components/ui/PagerBar.vue";
import { usePageSizeOptions } from "../components/ui/pager";
import { applyQueryPatch, currentRouteTarget, useRouteWriter } from "../composables/useUrlQuery";
import { parseRecommendRouteState, parseRecommendView, type RecommendView } from "../domain/urlState";
import { useCollectorStore } from "../stores/collector";
import { usePreferencesStore } from "../stores/preferences";
import { useRecommendationStore } from "../stores/recommendation";
import { DEFAULT_PAGE_SIZE, PAGE_SIZE_OPTIONS, useUiStore } from "../stores/ui";
import { useI18n } from "vue-i18n";

const { t } = useI18n();
const route = useRoute();
const router = useRouter();
const writer = useRouteWriter();
const ui = useUiStore();
const collector = useCollectorStore();
const recommendation = useRecommendationStore();
const preferences = usePreferencesStore();
let hydrated = false;

const view = computed<RecommendView>(() => (
  route.name === "recommend" ? parseRecommendView(route.query) : "recommend"
));

function writeRoute(): void {
  if (!hydrated || view.value !== "recommend") return;
  void writer.write((current) => {
    if (current.name !== "recommend" || current.query.view === "pool") return null;
    const query = applyQueryPatch(current.query, {
      view: null,
      date: recommendation.dailyDate || recommendation.record?.date || null,
      page: recommendation.page > 1 ? recommendation.page : null,
      pageSize: ui.pageSize !== DEFAULT_PAGE_SIZE ? ui.pageSize : null,
    });
    return currentRouteTarget(current, query);
  });
}

function syncFromRoute(force = false): void {
  if (route.name !== "recommend" || view.value !== "recommend") return;
  const state = parseRecommendRouteState(route.query, PAGE_SIZE_OPTIONS);
  const pageSizeChanged = state.pageSize !== null && state.pageSize !== ui.pageSize;
  if (pageSizeChanged) ui.setPageSize(state.pageSize!);
  const same = recommendation.loaded
    && recommendation.dailyDate === state.date
    && recommendation.page === state.page;
  if (force || !same || pageSizeChanged) {
    void recommendation.applyRouteState(state.date, state.page).finally(() => {
      hydrated = true;
      writeRoute();
    });
  } else {
    hydrated = true;
    writeRoute();
  }
}

async function switchView(next: RecommendView): Promise<void> {
  if (view.value === next) return;
  await writer.write((current) => {
    if (current.name !== "recommend" || current.query.view === (next === "pool" ? "pool" : undefined)) {
      return null;
    }
    const query = applyQueryPatch(current.query, {
      view: next === "pool" ? "pool" : null,
      page: null,
    });
    return currentRouteTarget(current, query);
  });
  if (view.value === "recommend") syncFromRoute(true);
}

watch(() => route.fullPath, () => {
  if (route.name !== "recommend" || view.value !== "recommend" || writer.isWriting()) return;
  syncFromRoute();
});
watch(() => [recommendation.dailyDate, recommendation.page, ui.pageSize], () => {
  writeRoute();
});

onMounted(() => {
  void collector.refresh(true);
  syncFromRoute(true);
});

const dateOptions = computed(() => recommendation.records.map((item) => ({
  value: item.date,
  label: t("recommend.dateOption", { date: item.date, count: item.visibleCount ?? item.poolCount }),
})));
const pageSizeOptions = usePageSizeOptions("long");

function sectionTitle(section: { key: string }): string {
  return section.key === "others" ? t("recommend.groupOthers") : t("recommend.groupToday");
}

async function onDateChange(value: string): Promise<void> {
  await recommendation.setDailyDate(value);
}
</script>

<template>
  <section class="tab-view" id="recommend-view" :aria-label="t('recommend.aria')">
    <div class="view-head recommend-head">
      <div>
        <h2 class="section-title" id="recommend-title">{{ view === "pool" ? t("pool.title") : recommendation.title }}</h2>
        <p v-if="view === 'pool'" class="recommend-subtitle">{{ t("recommend.poolSubtitle") }}</p>
      </div>
      <div class="recommend-view-switch" role="tablist" :aria-label="t('recommend.viewSwitchAria')">
        <button
          type="button"
          role="tab"
          class="recommend-view-btn"
          :class="{ 'is-active': view === 'recommend' }"
          :aria-selected="view === 'recommend'"
          data-view="recommend"
          @click="switchView('recommend')"
        >{{ t("recommend.viewRecommend") }}</button>
        <button
          type="button"
          role="tab"
          class="recommend-view-btn"
          :class="{ 'is-active': view === 'pool' }"
          :aria-selected="view === 'pool'"
          data-view="pool"
          @click="switchView('pool')"
        >{{ t("recommend.viewPool") }}</button>
      </div>
    </div>

    <template v-if="view === 'recommend'">
      <div class="view-tools recommend-tools">
        <label class="sr-only" for="daily-date-select">{{ t("recommend.selectDateLabel") }}</label>
        <AppSelect
          id="daily-date-select"
          class="is-date-select"
          :model-value="recommendation.record?.date || ''"
          :options="dateOptions"
          :aria-label="t('recommend.selectDateAria')"
          :disabled="recommendation.records.length <= 1"
          @update:model-value="onDateChange"
        />
        <label class="sr-only" for="recommend-page-size">{{ t("pager.perPageAria") }}</label>
        <AppSelect
          id="recommend-page-size"
          class="is-page-size"
          :model-value="ui.pageSize"
          :options="pageSizeOptions"
          :aria-label="t('pager.perPageAria')"
          @update:model-value="recommendation.setPageSize(Number($event))"
        />
      </div>

      <PagerBar
        v-if="recommendation.total > 0"
        id="recommend-pagination"
        :aria-label="t('recommend.paginationAria')"
        :page="recommendation.page"
        :total-pages="recommendation.totalPages"
        :total="recommendation.total"
        :has-prev="recommendation.hasPrev"
        :has-next="recommendation.hasNext"
        @prev="recommendation.setPage(recommendation.page - 1)"
        @next="recommendation.setPage(recommendation.page + 1)"
      />

      <div class="recommend-groups" id="recommend-list" aria-live="polite" :hidden="!recommendation.hasGroups">
        <template v-for="section in recommendation.sections" :key="section.key">
          <section v-if="section.items.length && section.key === 'incomplete'" class="paper-list">
            <PaperCard v-for="paper in section.items" :key="paper.id" :paper="paper" />
          </section>
          <section v-else-if="section.items.length" class="recommend-group">
            <h3 class="rec-group-title">{{ sectionTitle(section) }}</h3>
            <section class="paper-list">
              <PaperCard v-for="paper in section.items" :key="paper.id" :paper="paper" />
            </section>
          </section>
        </template>
      </div>

      <div class="empty-state" id="recommend-empty" :hidden="!recommendation.showEmpty || (!recommendation.loaded && !recommendation.recommendMessage)">
        <template v-if="recommendation.emptyKind === 'no-papers'">
          <p class="empty-title">{{ t("recommend.noPapers") }}</p>
          <div class="settings-actions">
            <button
              type="button"
              class="primary-btn"
              id="first-run-collect-button"
              :disabled="collector.running"
              @click="collector.trigger(true)"
            >{{ collector.running ? t("recommend.collecting") : t("recommend.startCollect") }}</button>
            <button type="button" class="text-btn" @click="router.push({ name: 'settings' })">{{ t("recommend.collectSettings") }}</button>
          </div>
          <CollectionProgress
            v-if="collector.running"
            :percent="collector.percent"
            :message="collector.progressMessage || t('recommend.collectingFallback')"
            :aria-label="t('recommend.collectProgress')"
            :sources="collector.progress?.sources"
          />
          <p v-if="collector.status?.lastError" class="settings-status settings-error" role="alert">
            {{ collector.status.lastError }}
          </p>
          <p
            v-for="source in collector.failedSources"
            :key="source.source"
            class="settings-status settings-error"
            role="status"
          >{{ t("recommend.collectFailed", { source: source.source, error: source.error || t("common.unknownError") }) }}</p>
        </template>
        <template v-else-if="recommendation.emptyKind === 'no-record' || !recommendation.record">
          <p class="empty-title">{{ recommendation.recommendMessage || t("recommend.emptyNoRecord") }}</p>
        </template>
        <template v-else-if="recommendation.emptyKind === 'pending' || !recommendation.hasRecommended">
          <p class="empty-title">{{ recommendation.recommendMessage || t("recommend.emptyPending") }}</p>
        </template>
        <template v-else-if="recommendation.emptyKind === 'incomplete-hidden'">
          <p class="empty-title">{{ t("recommend.incompleteHidden") }}</p>
          <button
            v-if="recommendation.hiddenRecommended"
            type="button"
            class="text-btn"
            data-action="show-hidden"
            @click="preferences.toggleHidden"
          >{{ t("recommend.showHidden", { count: recommendation.hiddenRecommended }) }}</button>
        </template>
        <template v-else>
          <p class="empty-title">{{ t("recommend.poolHidden") }}</p>
          <button
            v-if="recommendation.hiddenAll"
            type="button"
            class="text-btn"
            data-action="show-hidden"
            @click="preferences.toggleHidden"
          >{{ t("recommend.showHidden", { count: recommendation.hiddenAll }) }}</button>
        </template>
      </div>
    </template>

    <PoolView v-else />
  </section>
</template>
