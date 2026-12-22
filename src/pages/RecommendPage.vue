<script setup lang="ts">
import { onMounted, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import PaperCard from "../components/paper/PaperCard.vue";
import { applyQueryPatch, currentRouteTarget, useRouteWriter } from "../composables/useUrlQuery";
import { parseRecommendRouteState } from "../domain/urlState";
import { useCollectorStore } from "../stores/collector";
import { usePreferencesStore } from "../stores/preferences";
import { useRecommendationStore } from "../stores/recommendation";
import { DEFAULT_PAGE_SIZE, PAGE_SIZE_OPTIONS, useUiStore } from "../stores/ui";

const route = useRoute();
const router = useRouter();
const writer = useRouteWriter();
const ui = useUiStore();
const collector = useCollectorStore();
const recommendation = useRecommendationStore();
const preferences = usePreferencesStore();
let hydrated = false;

function writeRoute(): void {
  if (!hydrated) return;
  void writer.write((current) => {
    if (current.name !== "recommend") return null;
    const query = applyQueryPatch(current.query, {
      date: recommendation.dailyDate || recommendation.record?.date || null,
      page: recommendation.page > 1 ? recommendation.page : null,
      pageSize: ui.pageSize !== DEFAULT_PAGE_SIZE ? ui.pageSize : null,
    });
    return currentRouteTarget(current, query);
  });
}

function syncFromRoute(force = false): void {
  if (route.name !== "recommend") return;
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

watch(() => route.fullPath, () => {
  if (route.name !== "recommend" || writer.isWriting()) return;
  syncFromRoute();
});
watch(() => [recommendation.dailyDate, recommendation.page, ui.pageSize], () => {
  writeRoute();
});

onMounted(async () => {
  await collector.refresh(true);
  syncFromRoute(true);
});

async function onDateChange(event: Event): Promise<void> {
  await recommendation.setDailyDate((event.target as HTMLSelectElement).value);
}

function onPageSizeChange(event: Event): void {
  recommendation.setPageSize(Number((event.target as HTMLSelectElement).value));
}
</script>

<template>
  <section class="tab-view" id="recommend-view" aria-label="每日推荐">
    <div class="view-head">
      <div>
        <h2 class="section-title" id="recommend-title">{{ recommendation.title }}</h2>
        <p class="recommend-meta" id="recommend-meta">{{ recommendation.meta }}</p>
        <div class="view-tools">
          <label class="sr-only" for="daily-date-select">选择推荐日期</label>
          <select
            id="daily-date-select"
            class="control-select"
            aria-label="选择推荐日期"
            :value="recommendation.record?.date || ''"
            :disabled="recommendation.records.length <= 1"
            @change="onDateChange"
          >
            <option v-for="item in recommendation.records" :key="item.date" :value="item.date">
              {{ item.date }} · {{ item.poolCount }} 篇
            </option>
          </select>
          <label class="sr-only" for="recommend-page-size">每页显示篇数</label>
          <select
            id="recommend-page-size"
            class="control-select"
            aria-label="每页显示篇数"
            :value="ui.pageSize"
            @change="onPageSizeChange"
          >
            <option v-for="size in PAGE_SIZE_OPTIONS" :key="size" :value="size">每页 {{ size }} 篇</option>
          </select>
        </div>
      </div>
    </div>

    <div v-if="recommendation.total > 0" class="pagination-bar" id="recommend-pagination" aria-label="每日推荐分页">
      <span class="pagination-info">第 {{ recommendation.page }} / {{ recommendation.totalPages }} 页 · 共 {{ recommendation.total }} 篇</span>
      <button
        type="button"
        class="text-btn"
        data-action="prev-page"
        :disabled="!recommendation.hasPrev"
        @click="recommendation.setPage(recommendation.page - 1)"
      >上一页</button>
      <button
        type="button"
        class="text-btn"
        data-action="next-page"
        :disabled="!recommendation.hasNext"
        @click="recommendation.setPage(recommendation.page + 1)"
      >下一页</button>
    </div>

    <div class="recommend-groups" id="recommend-list" aria-live="polite" :hidden="!recommendation.hasGroups">
      <template v-for="section in recommendation.sections" :key="section.key">
        <section v-if="section.items.length && section.key === 'incomplete'" class="paper-list">
          <PaperCard v-for="paper in section.items" :key="paper.id" :paper="paper" />
        </section>
        <section v-else-if="section.items.length" class="recommend-group">
          <h3 class="rec-group-title">{{ section.title }}</h3>
          <section class="paper-list">
            <PaperCard v-for="paper in section.items" :key="paper.id" :paper="paper" />
          </section>
        </section>
      </template>
    </div>

    <div class="empty-state" id="recommend-empty" :hidden="!recommendation.showEmpty">
      <template v-if="recommendation.emptyKind === 'no-papers'">
        <p class="empty-title">还没有论文</p>
        <p>从 Europe PMC 与 PubMed 采集首批公开论文，无需配置 AI。</p>
        <div class="settings-actions">
          <button
            type="button"
            class="primary-btn"
            id="first-run-collect-button"
            :disabled="collector.running"
            @click="collector.trigger(true)"
          >{{ collector.running ? "正在采集…" : "开始采集论文" }}</button>
          <button type="button" class="text-btn" @click="router.push({ name: 'settings' })">采集设置</button>
        </div>
        <div v-if="collector.running" class="collection-progress" role="status" aria-live="polite">
          <div class="progress-meta">
            <span>{{ collector.progressMessage || "正在采集…" }}</span>
            <strong>{{ collector.percent }}%</strong>
          </div>
          <div
            class="progress-track"
            role="progressbar"
            aria-label="采集进度"
            aria-valuemin="0"
            aria-valuemax="100"
            :aria-valuenow="collector.percent"
          >
            <div class="progress-fill" :style="{ width: `${collector.percent}%` }"></div>
          </div>
          <ul v-if="collector.progress?.sources?.length" class="progress-sources">
            <li v-for="source in collector.progress.sources" :key="source.source" :class="`is-${source.status}`">
              <span>{{ source.source }}</span>
              <span>{{ source.message }}</span>
            </li>
          </ul>
        </div>
        <p v-if="collector.status?.lastError" class="settings-status settings-error" role="alert">
          {{ collector.status.lastError }}
        </p>
        <p
          v-for="source in collector.failedSources"
          :key="source.source"
          class="settings-status settings-error"
          role="status"
        >{{ source.source }} 采集失败：{{ source.error || "未知错误" }}</p>
        <p v-if="collector.status?.lastReport && !collector.status.lastReport.applied" class="settings-status">
          最近一次采集没有新增论文，可调整期刊后重试。
        </p>
      </template>
      <template v-else-if="recommendation.emptyKind === 'no-record' || !recommendation.record">
        <p class="empty-title">{{ recommendation.recommendMessage || "暂时没有可推荐的论文。" }}</p>
      </template>
      <template v-else-if="recommendation.emptyKind === 'pending' || !recommendation.hasRecommended">
        <p class="empty-title">{{ recommendation.recommendMessage || "正在准备这一天的每日推荐…" }}</p>
      </template>
      <template v-else-if="recommendation.emptyKind === 'incomplete-hidden'">
        <p class="empty-title">今日推荐的论文当前都已隐藏。</p>
        <button
          v-if="recommendation.hiddenRecommended"
          type="button"
          class="text-btn"
          data-action="show-hidden"
          @click="preferences.toggleHidden"
        >显示已隐藏的 {{ recommendation.hiddenRecommended }} 篇</button>
      </template>
      <template v-else>
        <p class="empty-title">论文池中的论文当前都已隐藏。</p>
        <button
          v-if="recommendation.hiddenAll"
          type="button"
          class="text-btn"
          data-action="show-hidden"
          @click="preferences.toggleHidden"
        >显示已隐藏的 {{ recommendation.hiddenAll }} 篇</button>
      </template>
    </div>
  </section>
</template>
