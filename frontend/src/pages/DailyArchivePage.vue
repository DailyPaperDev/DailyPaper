<script setup lang="ts">
import { onMounted, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import ArchiveControls from "../components/archive/ArchiveControls.vue";
import PaperCard from "../components/paper/PaperCard.vue";
import { useArchiveStore } from "../stores/archive";
import { PAGE_SIZE_OPTIONS, useUiStore } from "../stores/ui";

const route = useRoute();
const router = useRouter();
const ui = useUiStore();
const archive = useArchiveStore();

function syncFromRoute(): void {
  const value = typeof route.params.date === "string" && route.params.date ? route.params.date : null;
  if (!archive.loaded || archive.date !== value) archive.setDate(value);
}

function showAllDates(): void {
  archive.setDate(null);
  void router.replace({ name: "daily" });
}

function onPageSizeChange(event: Event): void {
  archive.setPageSize(Number((event.target as HTMLSelectElement).value));
}

onMounted(syncFromRoute);
watch(() => route.params.date, syncFromRoute);
</script>

<template>
  <section class="tab-view" id="daily-view" aria-label="论文池">
    <div class="view-head">
      <div>
        <h2 class="section-title" id="pool-title">论文池</h2>
      </div>
    </div>

    <ArchiveControls />

    <div v-if="archive.total > 0" class="pagination-bar" id="archive-pagination" aria-label="论文池分页">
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
      <span class="pagination-info">第 {{ archive.page }} / {{ archive.totalPages }} 页 · 共 {{ archive.total }} 篇</span>
      <button
        type="button"
        class="text-btn"
        data-action="prev-page"
        :disabled="!archive.hasPrev"
        @click="archive.setPage(archive.page - 1)"
      >上一页</button>
      <button
        type="button"
        class="text-btn"
        data-action="next-page"
        :disabled="!archive.hasNext"
        @click="archive.setPage(archive.page + 1)"
      >下一页</button>
    </div>

    <div class="summary-row">
      <p id="result-line" aria-live="polite">
        显示 <strong>{{ archive.total }}</strong> / {{ archive.baseTotal }} 篇
        <template v-if="archive.tokens.length">
          · 关键词：<template v-for="(token, index) in archive.tokens" :key="index"><template v-if="index"> + </template>“{{ token }}”</template>
        </template>
        <template v-if="archive.sort === 'published'"> · 按发表时间排序</template>
        <template v-else-if="archive.sort === 'published_asc'"> · 按发表时间升序</template>
        <template v-else-if="archive.sort === 'interest'"> · 按兴趣程度排序</template>
      </p>
      <p id="run-line">{{ archive.runLine }}</p>
    </div>
    <p v-if="archive.error" class="settings-status settings-error" role="alert">{{ archive.error }}</p>

    <section v-if="archive.visiblePapers.length" class="paper-list" id="paper-list" aria-live="polite">
      <PaperCard
        v-for="paper in archive.visiblePapers"
        :key="paper.id"
        :paper="paper"
        :tokens="archive.tokens"
      />
    </section>
    <section v-else class="paper-list" id="paper-list" aria-live="polite">
      <div v-if="archive.baseTotal === 0 && archive.date && !archive.loading" class="empty-state">
        <p class="empty-title">该日期没有论文。</p>
        <button type="button" class="text-btn" data-action="all-dates" @click="showAllDates">查看全部日期</button>
      </div>
      <div v-else-if="archive.baseTotal === 0 && !archive.loading" class="empty-state">
        <p class="empty-title">论文池还没有论文。</p>
      </div>
      <div v-else-if="!archive.loading" class="empty-state">
        <p class="empty-title">没有匹配的论文。</p>
        <button type="button" class="text-btn" data-action="reset-filters" @click="archive.resetFilters">重置搜索与筛选</button>
      </div>
    </section>
  </section>
</template>
