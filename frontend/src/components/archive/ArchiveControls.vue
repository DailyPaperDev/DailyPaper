<script setup lang="ts">
import { useRouter } from "vue-router";
import { useArchiveStore } from "../../stores/archive";
import type { ArchiveScope, ArchiveSort } from "../../types/api";

const archive = useArchiveStore();
const router = useRouter();

function onRunChange(event: Event): void {
  const value = (event.target as HTMLSelectElement).value;
  archive.setDate(value);
  void router.replace({ name: "daily", params: { date: value } });
}

function onScopeChange(event: Event): void {
  archive.setScope((event.target as HTMLSelectElement).value as ArchiveScope);
}

function onQueryInput(event: Event): void {
  archive.setQuery((event.target as HTMLInputElement).value);
}

function onJournalChange(event: Event): void {
  archive.setJournal((event.target as HTMLSelectElement).value);
}

function onSortChange(event: Event): void {
  archive.setSort((event.target as HTMLSelectElement).value as ArchiveSort);
}
</script>

<template>
  <section class="controls" aria-label="检索与筛选">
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
          :value="archive.query"
          @input="onQueryInput"
        >
      </div>
      <label class="sr-only" for="run-select">选择日报日期</label>
      <select
        id="run-select"
        class="control-select"
        aria-label="选择日报日期"
        :value="archive.date || ''"
        :disabled="archive.scope === 'all'"
        @change="onRunChange"
      >
        <option v-for="run in archive.runs" :key="run.date" :value="run.date">{{ run.date }} · {{ run.label }}</option>
      </select>
      <label class="sr-only" for="scope-select">显示范围</label>
      <select id="scope-select" class="control-select" aria-label="显示范围" :value="archive.scope" @change="onScopeChange">
        <option value="day">本期日报</option>
        <option value="all">全部历史</option>
      </select>
      <label class="sr-only" for="journal-select">筛选期刊</label>
      <select id="journal-select" class="control-select" aria-label="筛选期刊" :value="archive.journal" @change="onJournalChange">
        <option v-for="option in archive.journalOptions" :key="option.value" :value="option.value">{{ option.label }}</option>
      </select>
      <label class="sr-only" for="sort-select">排序</label>
      <select id="sort-select" class="control-select" aria-label="排序" :value="archive.sort" @change="onSortChange">
        <option value="interest">兴趣程度（高→低）</option>
        <option value="curated">收录顺序</option>
        <option value="published">在线日期（新→旧）</option>
        <option value="journal">期刊名称（A→Z）</option>
      </select>
    </div>
  </section>
</template>
