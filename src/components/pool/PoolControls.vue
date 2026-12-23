<script setup lang="ts">
import AppSelect from "../ui/AppSelect.vue";
import { usePoolStore } from "../../stores/pool";
import type { PoolSort } from "../../types/api";

const pool = usePoolStore();

const sortOptions = [
  { value: "published", label: "发表时间（新→旧）" },
  { value: "published_asc", label: "发表时间（旧→新）" },
  { value: "collected", label: "采集时间（新→旧）" },
  { value: "interest", label: "兴趣程度（高→低）" },
  { value: "curated", label: "收录顺序" },
  { value: "journal", label: "期刊名称（A→Z）" },
];

function onRunChange(value: string): void {
  pool.setDate(value || null);
}

function onQueryInput(event: Event): void {
  pool.setQuery((event.target as HTMLInputElement).value);
}

function onJournalChange(value: string): void {
  pool.setJournal(value);
}

function onSortChange(value: string): void {
  pool.setSort(value as PoolSort);
}

function onClearKeyword(): void {
  pool.setKeyword("");
}

function onClearJournal(): void {
  pool.setJournal("all");
}

function onClearPublished(): void {
  pool.setPublished("");
}
</script>

<template>
  <section class="controls" aria-label="论文池检索与筛选">
    <div class="control-row">
      <div class="search-wrap">
        <label class="sr-only" for="search-input">搜索论文</label>
        <input
          id="search-input"
          type="search"
          autocomplete="off"
          spellcheck="false"
          placeholder="搜索论文"
          aria-controls="paper-list"
          :value="pool.query"
          @input="onQueryInput"
        >
      </div>
      <label class="sr-only" for="run-select">按采集日期筛选</label>
      <AppSelect
        id="run-select"
        class="is-run"
        :model-value="pool.date || ''"
        :options="pool.dateOptions"
        aria-label="按采集日期筛选"
        @update:model-value="onRunChange"
      />
      <label class="sr-only" for="journal-select">按期刊筛选</label>
      <AppSelect
        id="journal-select"
        class="is-journal"
        :model-value="pool.journal"
        :options="pool.journalOptions"
        aria-label="按期刊筛选"
        @update:model-value="onJournalChange"
      />
      <label class="sr-only" for="sort-select">排序</label>
      <AppSelect
        id="sort-select"
        class="is-sort"
        :model-value="pool.sort"
        :options="sortOptions"
        aria-label="排序"
        @update:model-value="onSortChange"
      />
    </div>
    <div
      v-if="pool.keyword || pool.journal !== 'all' || pool.published"
      class="keyword-filter"
      id="keyword-filter"
      role="status"
      aria-live="polite"
    >
      <span v-if="pool.keyword" class="filter-chip-group is-keyword">
        <strong class="keyword-filter-chip">#{{ pool.keyword }}</strong>
        <button
          type="button"
          class="text-btn keyword-filter-clear"
          data-action="clear-keyword"
          :aria-label="`清除关键词聚合：${pool.keyword}`"
          @click="onClearKeyword"
        >清除</button>
      </span>
      <span v-if="pool.journal !== 'all'" class="filter-chip-group is-journal">
        <strong class="keyword-filter-chip">{{ pool.journal }}</strong>
        <button
          type="button"
          class="text-btn keyword-filter-clear"
          data-action="clear-journal"
          :aria-label="`清除期刊筛选：${pool.journal}`"
          @click="onClearJournal"
        >清除</button>
      </span>
      <span v-if="pool.published" class="filter-chip-group is-date">
        <strong class="keyword-filter-chip">{{ pool.published }}</strong>
        <button
          type="button"
          class="text-btn keyword-filter-clear"
          data-action="clear-published"
          :aria-label="`清除日期筛选：${pool.published}`"
          @click="onClearPublished"
        >清除</button>
      </span>
      <span class="keyword-filter-count">共 {{ pool.total }} 篇</span>
    </div>
  </section>
</template>
