<script setup lang="ts">
import { onMounted, watch } from "vue";
import { useRoute } from "vue-router";
import ArchiveControls from "../components/archive/ArchiveControls.vue";
import PaperCard from "../components/paper/PaperCard.vue";
import { useArchiveStore } from "../stores/archive";
import { usePreferencesStore } from "../stores/preferences";
import { PAGE_SIZE_OPTIONS, useUiStore } from "../stores/ui";

const route = useRoute();
const ui = useUiStore();
const archive = useArchiveStore();
const preferences = usePreferencesStore();

function syncFromRoute(): void {
  const value = typeof route.params.date === "string" ? route.params.date : null;
  if (value) {
    if (value !== archive.date || !archive.loaded) archive.setDate(value);
  } else {
    archive.ensureDefaults();
  }
}

function onPageSizeChange(event: Event): void {
  archive.setPageSize(Number((event.target as HTMLSelectElement).value));
}

onMounted(syncFromRoute);
watch(() => route.params.date, syncFromRoute);
</script>

<template>
  <section class="tab-view" id="daily-view" aria-label="日报归档">
    <ArchiveControls />

    <div v-if="archive.total > 0" class="pagination-bar" id="archive-pagination" aria-label="日报归档分页">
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
        显示 <strong>{{ archive.total }}</strong> / {{ archive.eligibleTotal }} 篇
        <template v-if="archive.tokens.length">
          · 关键词：<template v-for="(token, index) in archive.tokens" :key="index"><template v-if="index"> + </template>“{{ token }}”</template>
        </template>
        <template v-if="archive.sort === 'interest'"> · 按兴趣程度排序</template>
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
      <div v-if="archive.baseTotal === 0 && !archive.loading" class="empty-state">
        <p class="empty-title">本期没有新增论文。</p>
        <button type="button" class="text-btn" data-action="all-history" @click="archive.showAllHistory">查看全部历史</button>
      </div>
      <div v-else-if="archive.eligibleTotal === 0 && archive.hiddenScope && !archive.loading" class="empty-state">
        <p class="empty-title">{{ archive.scope === "all" ? "当前历史范围内的论文都已隐藏。" : "本期的论文都已隐藏。" }}</p>
        <button type="button" class="text-btn" data-action="show-hidden" @click="preferences.toggleHidden">显示已隐藏的 {{ archive.hiddenScope }} 篇</button>
      </div>
      <div v-else-if="!archive.loading" class="empty-state">
        <p class="empty-title">没有匹配的论文。</p>
        <button type="button" class="text-btn" data-action="reset-filters" @click="archive.resetFilters">重置搜索与筛选</button>
      </div>
    </section>
  </section>
</template>
