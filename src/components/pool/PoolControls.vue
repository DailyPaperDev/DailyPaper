<script setup lang="ts">
import AppSelect from "../ui/AppSelect.vue";
import { usePoolStore } from "../../stores/pool";
import type { PoolSort } from "../../types/api";
import { computed } from "vue";
import { useI18n } from "vue-i18n";

const { t } = useI18n();
const pool = usePoolStore();

const sortOptions = computed(() => [
  { value: "published", label: t("pool.sortPublishedDesc") },
  { value: "published_asc", label: t("pool.sortPublishedAsc") },
  { value: "collected", label: t("pool.sortCollected") },
  { value: "interest", label: t("pool.sortInterest") },
  { value: "curated", label: t("pool.sortCurated") },
  { value: "journal", label: t("pool.sortJournal") },
]);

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
  <section class="controls" :aria-label="t('pool.aria')">
    <div class="control-row">
      <div class="search-wrap">
        <label class="sr-only" for="search-input">{{ t("pool.searchLabel") }}</label>
        <input
          id="search-input"
          type="search"
          autocomplete="off"
          spellcheck="false"
          :placeholder="t('pool.searchPlaceholder')"
          aria-controls="paper-list"
          :value="pool.query"
          @input="onQueryInput"
        >
      </div>
      <label class="sr-only" for="run-select">{{ t("pool.filterDateLabel") }}</label>
      <AppSelect
        id="run-select"
        class="is-run"
        :model-value="pool.date || ''"
        :options="pool.localizedDateOptions"
        :aria-label="t('pool.filterDateAria')"
        @update:model-value="onRunChange"
      />
      <label class="sr-only" for="journal-select">{{ t("pool.filterJournalLabel") }}</label>
      <AppSelect
        id="journal-select"
        class="is-journal"
        :model-value="pool.journal"
        :options="pool.localizedJournalOptions"
        :aria-label="t('pool.filterJournalAria')"
        @update:model-value="onJournalChange"
      />
      <label class="sr-only" for="sort-select">{{ t("pool.sortLabel") }}</label>
      <AppSelect
        id="sort-select"
        class="is-sort"
        :model-value="pool.sort"
        :options="sortOptions"
        :aria-label="t('pool.sortAria')"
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
          :aria-label="t('pool.clearKeywordAria', { keyword: pool.keyword })"
          @click="onClearKeyword"
        >{{ t("pool.clear") }}</button>
      </span>
      <span v-if="pool.journal !== 'all'" class="filter-chip-group is-journal">
        <strong class="keyword-filter-chip">{{ pool.journal }}</strong>
        <button
          type="button"
          class="text-btn keyword-filter-clear"
          data-action="clear-journal"
          :aria-label="t('pool.clearJournalAria', { journal: pool.journal })"
          @click="onClearJournal"
        >{{ t("pool.clear") }}</button>
      </span>
      <span v-if="pool.published" class="filter-chip-group is-date">
        <strong class="keyword-filter-chip">{{ pool.published }}</strong>
        <button
          type="button"
          class="text-btn keyword-filter-clear"
          data-action="clear-published"
          :aria-label="t('pool.clearDateAria', { date: pool.published })"
          @click="onClearPublished"
        >{{ t("pool.clear") }}</button>
      </span>
      <span class="keyword-filter-count">{{ t("pool.total", { count: pool.total }) }}</span>
    </div>
  </section>
</template>
