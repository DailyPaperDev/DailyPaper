<script setup>
import { computed } from "vue";
import PaperCard from "./PaperCard.vue";
import {
  currentBasePapers,
  eligibleScopePapers,
  hiddenCountIn,
  paperById,
  resetFilters,
  setArchiveDate,
  setArchiveJournal,
  setArchiveQuery,
  setArchiveScope,
  setArchiveSort,
  showAllHistory,
  state,
  toggleHidden,
} from "../store";
import {
  allJournals,
  parseQuery,
  runForDate,
  runRecordCount,
} from "../utils";

const base = computed(() => currentBasePapers());
const eligible = computed(() => eligibleScopePapers(base.value));
const tokens = computed(() => parseQuery(state.query));
const visible = computed(() => state.dailyOrderIds
  .map((paperId) => paperById(paperId))
  .filter(Boolean)
  .filter((paper) => state.showHidden || state.data.feedback.ratings[paper.id] !== 1));
const journalCounts = computed(() => {
  const counts = new Map();
  for (const paper of eligible.value) counts.set(paper.journal, (counts.get(paper.journal) || 0) + 1);
  return counts;
});
const journalOptions = computed(() => {
  const known = allJournals(state.data);
  const ordered = known.filter((name) => journalCounts.value.has(name))
    .concat([...journalCounts.value.keys()].filter((name) => !known.includes(name)).sort());
  return [
    { value: "all", label: `全部期刊（${eligible.value.length}）` },
    ...ordered.map((name) => ({ value: name, label: `${name}（${journalCounts.value.get(name)}）` })),
  ];
});
const runLine = computed(() => {
  if (state.scope === "all") {
    return `全部历史 · ${state.data.runs.length} 期 · ${state.data.papers.length} 篇`;
  }
  const run = runForDate(state.data, state.date);
  return `${state.date} ${run?.label || ""} · 核查 ${run?.checkedJournals?.length || 0} 本期刊 / ${runRecordCount(run)} 条记录`;
});
const hiddenScope = computed(() => hiddenCountIn(base.value));

function onRunChange(event) {
  setArchiveDate(event.target.value);
}

function onScopeChange(event) {
  setArchiveScope(event.target.value);
}

function onQueryInput(event) {
  setArchiveQuery(event.target.value);
}

function onJournalChange(event) {
  setArchiveJournal(event.target.value);
}

function onSortChange(event) {
  setArchiveSort(event.target.value);
}
</script>

<template>
  <section class="tab-view" id="daily-view" aria-label="日报归档">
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
            :value="state.query"
            @input="onQueryInput"
          >
        </div>
        <label class="sr-only" for="run-select">选择日报日期</label>
        <select
          id="run-select"
          class="control-select"
          aria-label="选择日报日期"
          :value="state.date"
          :disabled="state.scope === 'all'"
          @change="onRunChange"
        >
          <option v-for="run in state.data.runs" :key="run.date" :value="run.date">{{ run.date }} · {{ run.label }}</option>
        </select>
        <label class="sr-only" for="scope-select">显示范围</label>
        <select id="scope-select" class="control-select" aria-label="显示范围" :value="state.scope" @change="onScopeChange">
          <option value="day">本期日报</option>
          <option value="all">全部历史</option>
        </select>
        <label class="sr-only" for="journal-select">筛选期刊</label>
        <select id="journal-select" class="control-select" aria-label="筛选期刊" :value="state.journal" @change="onJournalChange">
          <option v-for="option in journalOptions" :key="option.value" :value="option.value">{{ option.label }}</option>
        </select>
        <label class="sr-only" for="sort-select">排序</label>
        <select id="sort-select" class="control-select" aria-label="排序" :value="state.sort" @change="onSortChange">
          <option value="interest">兴趣程度（高→低）</option>
          <option value="curated">收录顺序</option>
          <option value="published">在线日期（新→旧）</option>
          <option value="journal">期刊名称（A→Z）</option>
        </select>
      </div>
    </section>

    <div class="summary-row">
      <p id="result-line" aria-live="polite">
        显示 <strong>{{ visible.length }}</strong> / {{ eligible.length }} 篇
        <template v-if="tokens.length">
          · 关键词：<template v-for="(token, index) in tokens" :key="index"><template v-if="index"> + </template>“{{ token }}”</template>
        </template>
        <template v-if="state.sort === 'interest'"> · 按兴趣程度排序</template>
      </p>
      <p id="run-line">{{ runLine }}</p>
    </div>

    <section class="paper-list" id="paper-list" aria-live="polite">
      <template v-if="visible.length">
        <PaperCard v-for="paper in visible" :key="paper.id" :paper="paper" :tokens="tokens" />
      </template>
      <div v-else class="empty-state">
        <template v-if="!base.length">
          <p class="empty-title">本期没有新增论文。</p>
          <button type="button" class="text-btn" data-action="all-history" @click="showAllHistory">查看全部历史</button>
        </template>
        <template v-else-if="!eligible.length && hiddenScope">
          <p class="empty-title">{{ state.scope === "all" ? "当前历史范围内的论文都已隐藏。" : "本期的论文都已隐藏。" }}</p>
          <button type="button" class="text-btn" data-action="show-hidden" @click="toggleHidden">
            显示已隐藏的 {{ hiddenScope }} 篇
          </button>
        </template>
        <template v-else>
          <p class="empty-title">没有匹配的论文。</p>
          <button type="button" class="text-btn" data-action="reset-filters" @click="resetFilters">重置搜索与筛选</button>
        </template>
      </div>
    </section>
  </section>
</template>
