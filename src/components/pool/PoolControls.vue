<script setup lang="ts">
import AppIcon from "../ui/AppIcon.vue";
import AppSelect from "../ui/AppSelect.vue";
import { usePoolStore } from "../../stores/pool";
import type { PoolSort } from "../../types/api";
import { computed, nextTick, ref } from "vue";
import { useI18n } from "vue-i18n";
import { MAX_POOL_KEYWORDS } from "../../domain/urlState";

const { t } = useI18n();
const pool = usePoolStore();
const keywordDraft = ref("");
const keywordComposerOpen = ref(false);
const keywordInputRef = ref<HTMLInputElement | null>(null);
const keywordAddButtonRef = ref<HTMLButtonElement | null>(null);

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

function openKeywordComposer(): void {
  if (pool.keywords.length >= MAX_POOL_KEYWORDS) return;
  keywordDraft.value = "";
  keywordComposerOpen.value = true;
  void nextTick(() => keywordInputRef.value?.focus());
}

function closeKeywordComposer(restoreFocus = false): void {
  keywordComposerOpen.value = false;
  keywordDraft.value = "";
  if (restoreFocus) void nextTick(() => keywordAddButtonRef.value?.focus());
}

function addKeyword(): void {
  if (!pool.addKeyword(keywordDraft.value)) return;
  closeKeywordComposer(true);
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
    <div class="keyword-filter" id="keyword-filter">
      <span v-for="item in pool.keywords" :key="item" class="filter-chip-group is-keyword">
        <strong class="keyword-filter-chip">#{{ item }}</strong>
        <button
          type="button"
          class="text-btn keyword-filter-clear"
          data-action="clear-keyword"
          :data-keyword="item"
          :aria-label="t('pool.clearKeywordAria', { keyword: item })"
          @click="pool.removeKeyword(item)"
        >{{ t("pool.clear") }}</button>
      </span>
      <span v-if="pool.journal !== 'all'" class="filter-chip-group is-journal">
        <strong class="keyword-filter-chip">{{ pool.journal }}</strong>
        <button
          type="button"
          class="text-btn keyword-filter-clear"
          data-action="clear-journal"
          :aria-label="t('pool.clearJournalAria', { journal: pool.journal })"
          @click="pool.setJournal('all')"
        >{{ t("pool.clear") }}</button>
      </span>
      <span v-if="pool.published" class="filter-chip-group is-date">
        <strong class="keyword-filter-chip">{{ pool.published }}</strong>
        <button
          type="button"
          class="text-btn keyword-filter-clear"
          data-action="clear-published"
          :aria-label="t('pool.clearDateAria', { date: pool.published })"
          @click="pool.setPublished('')"
        >{{ t("pool.clear") }}</button>
      </span>
      <form
        class="pool-keyword-add"
        :class="{ 'is-open': keywordComposerOpen }"
        :data-tooltip="t('pool.multipleKeywordsHint')"
        @submit.prevent="addKeyword"
      >
        <button
          v-if="!keywordComposerOpen"
          ref="keywordAddButtonRef"
          type="button"
          class="pool-keyword-add-btn"
          data-action="add-keyword"
          :aria-label="t('pool.keywordInputLabel')"
          :disabled="pool.keywords.length >= MAX_POOL_KEYWORDS"
          @click="openKeywordComposer"
        >
          <AppIcon name="plus" />
        </button>
        <template v-else>
          <label class="sr-only" for="pool-keyword-add-input">{{ t("pool.keywordInputLabel") }}</label>
          <input
            id="pool-keyword-add-input"
            ref="keywordInputRef"
            v-model="keywordDraft"
            type="text"
            autocomplete="off"
            maxlength="200"
            :placeholder="t('pool.keywordPlaceholder')"
            :aria-label="t('pool.keywordInputLabel')"
            :disabled="pool.keywords.length >= MAX_POOL_KEYWORDS"
            @keydown.escape.stop.prevent="closeKeywordComposer(true)"
          >
        </template>
      </form>
      <span class="keyword-filter-count" role="status" aria-live="polite">{{ t("pool.total", { count: pool.total }) }}</span>
    </div>
  </section>
</template>
