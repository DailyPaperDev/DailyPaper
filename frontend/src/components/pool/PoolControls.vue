<script setup lang="ts">
import { useRouter } from "vue-router";
import { usePoolStore } from "../../stores/pool";
import type { PoolSort } from "../../types/api";

const pool = usePoolStore();
const router = useRouter();

function onRunChange(event: Event): void {
  const value = (event.target as HTMLSelectElement).value;
  const query = pool.keyword ? { keyword: pool.keyword } : {};
  pool.setDate(value || null);
  void router.replace({ name: "daily", params: value ? { date: value } : {}, query });
}

function onQueryInput(event: Event): void {
  pool.setQuery((event.target as HTMLInputElement).value);
}

function onJournalChange(event: Event): void {
  pool.setJournal((event.target as HTMLSelectElement).value);
}

function onSortChange(event: Event): void {
  pool.setSort((event.target as HTMLSelectElement).value as PoolSort);
}

function onClearKeyword(): void {
  const params = pool.date ? { date: pool.date } : {};
  pool.setKeyword("");
  void router.replace({ name: "daily", params, query: {} });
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
          placeholder="搜索标题、期刊、方法、贡献、标签或 DOI"
          aria-controls="paper-list"
          :value="pool.query"
          @input="onQueryInput"
        >
      </div>
      <label class="sr-only" for="run-select">按采集日期筛选</label>
      <select
        id="run-select"
        class="control-select"
        aria-label="按采集日期筛选"
        :value="pool.date || ''"
        @change="onRunChange"
      >
        <option v-for="option in pool.dateOptions" :key="option.value" :value="option.value">{{ option.label }}</option>
      </select>
      <label class="sr-only" for="journal-select">按期刊筛选</label>
      <select id="journal-select" class="control-select" aria-label="按期刊筛选" :value="pool.journal" @change="onJournalChange">
        <option v-for="option in pool.journalOptions" :key="option.value" :value="option.value">{{ option.label }}</option>
      </select>
      <label class="sr-only" for="sort-select">排序</label>
      <select id="sort-select" class="control-select" aria-label="排序" :value="pool.sort" @change="onSortChange">
        <option value="published">发表时间（新→旧）</option>
        <option value="published_asc">发表时间（旧→新）</option>
        <option value="collected">采集时间（新→旧）</option>
        <option value="interest">兴趣程度（高→低）</option>
        <option value="curated">收录顺序</option>
        <option value="journal">期刊名称（A→Z）</option>
      </select>
    </div>
    <div v-if="pool.keyword" class="keyword-filter" id="keyword-filter" role="status" aria-live="polite">
      <span class="keyword-filter-label">关键词聚合</span>
      <strong class="keyword-filter-chip">#{{ pool.keyword }}</strong>
      <span class="keyword-filter-count">共 {{ pool.total }} 篇</span>
      <button
        type="button"
        class="text-btn keyword-filter-clear"
        data-action="clear-keyword"
        :aria-label="`清除关键词聚合：${pool.keyword}`"
        @click="onClearKeyword"
      >清除</button>
    </div>
  </section>
</template>
