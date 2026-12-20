<script setup lang="ts">
import { onMounted, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import PoolControls from "../components/pool/PoolControls.vue";
import PaperCard from "../components/paper/PaperCard.vue";
import { usePoolStore } from "../stores/pool";
import { PAGE_SIZE_OPTIONS, useUiStore } from "../stores/ui";

const route = useRoute();
const router = useRouter();
const ui = useUiStore();
const pool = usePoolStore();

function routeKeyword(): string {
  const raw = route.query.keyword;
  if (typeof raw === "string") return raw.trim();
  if (Array.isArray(raw)) return String(raw[0] || "").trim();
  return "";
}

function syncFromRoute(): void {
  const value = typeof route.params.date === "string" && route.params.date ? route.params.date : null;
  const keyword = routeKeyword();
  if (!pool.loaded || pool.date !== value || pool.keyword !== keyword) {
    pool.setRouteFilters(value, keyword);
  }
}

function showAllDates(): void {
  const query = pool.keyword ? { keyword: pool.keyword } : {};
  pool.setDate(null);
  void router.replace({ name: "daily", query });
}

function resetFilters(): void {
  pool.resetFilters();
  if (route.query.keyword !== undefined) {
    const params = pool.date ? { date: pool.date } : {};
    void router.replace({ name: "daily", params, query: {} });
  }
}

function onPageSizeChange(event: Event): void {
  pool.setPageSize(Number((event.target as HTMLSelectElement).value));
}

onMounted(syncFromRoute);
watch(() => route.fullPath, syncFromRoute);
</script>

<template>
  <section class="tab-view" id="daily-view" aria-label="论文池">
    <div class="view-head">
      <div>
        <h2 class="section-title" id="pool-title">论文池</h2>
      </div>
    </div>

    <PoolControls />

    <div v-if="pool.total > 0" class="pagination-bar" id="archive-pagination" aria-label="论文池分页">
      <label class="pagination-size" for="archive-page-size">每页</label>
      <select
        id="archive-page-size"
        class="control-select"
        aria-label="每页显示篇数"
        :value="ui.pageSize"
        @change="onPageSizeChange"
      >
        <option v-for="size in PAGE_SIZE_OPTIONS" :key="size" :value="size">{{ size }} 篇</option>
      </select>
      <span class="pagination-info">第 {{ pool.page }} / {{ pool.totalPages }} 页 · 共 {{ pool.total }} 篇</span>
      <button
        type="button"
        class="text-btn"
        data-action="prev-page"
        :disabled="!pool.hasPrev"
        @click="pool.setPage(pool.page - 1)"
      >上一页</button>
      <button
        type="button"
        class="text-btn"
        data-action="next-page"
        :disabled="!pool.hasNext"
        @click="pool.setPage(pool.page + 1)"
      >下一页</button>
    </div>

    <div class="summary-row">
      <p id="result-line" aria-live="polite">
        显示 <strong>{{ pool.total }}</strong> / {{ pool.baseTotal }} 篇
        <template v-if="pool.keyword"> · 关键词聚合：<strong>#{{ pool.keyword }}</strong></template>
        <template v-if="pool.tokens.length">
          · 搜索：<template v-for="(token, index) in pool.tokens" :key="index"><template v-if="index"> + </template>“{{ token }}”</template>
        </template>
        <template v-if="pool.sort === 'published'"> · 按发表时间排序</template>
        <template v-else-if="pool.sort === 'published_asc'"> · 按发表时间升序</template>
        <template v-else-if="pool.sort === 'interest'"> · 按兴趣程度排序</template>
      </p>
      <p id="run-line">{{ pool.runLine }}</p>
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
      <div v-if="pool.baseTotal === 0 && pool.date && !pool.loading" class="empty-state">
        <p class="empty-title">该日期没有论文。</p>
        <button type="button" class="text-btn" data-action="all-dates" @click="showAllDates">查看全部日期</button>
      </div>
      <div v-else-if="pool.baseTotal === 0 && !pool.loading" class="empty-state">
        <p class="empty-title">论文池还没有论文。</p>
      </div>
      <div v-else-if="!pool.loading" class="empty-state">
        <p class="empty-title">没有匹配的论文。</p>
        <button type="button" class="text-btn" data-action="reset-filters" @click="resetFilters">重置搜索与筛选</button>
      </div>
    </section>
  </section>
</template>
