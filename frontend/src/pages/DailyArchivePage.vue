<script setup lang="ts">
import { onMounted, watch } from "vue";
import { useRoute } from "vue-router";
import ArchiveControls from "../components/archive/ArchiveControls.vue";
import PaperCard from "../components/paper/PaperCard.vue";
import { useArchiveStore } from "../stores/archive";
import { usePreferencesStore } from "../stores/preferences";

const route = useRoute();
const archive = useArchiveStore();
const preferences = usePreferencesStore();

function syncFromRoute(): void {
  const value = typeof route.params.date === "string" ? route.params.date : null;
  if (value) {
    if (value !== archive.date) archive.setDate(value);
  } else {
    archive.ensureDefaults();
  }
}

onMounted(syncFromRoute);
watch(() => route.params.date, syncFromRoute);
</script>

<template>
  <section class="tab-view" id="daily-view" aria-label="日报归档">
    <ArchiveControls />
    <div class="summary-row">
      <p id="result-line" aria-live="polite">
        显示 <strong>{{ archive.visiblePapers.length }}</strong> / {{ archive.eligiblePapers.length }} 篇
        <template v-if="archive.tokens.length">
          · 关键词：<template v-for="(token, index) in archive.tokens" :key="index"><template v-if="index"> + </template>“{{ token }}”</template>
        </template>
        <template v-if="archive.sort === 'interest'"> · 按兴趣程度排序</template>
      </p>
      <p id="run-line">{{ archive.runLine }}</p>
    </div>

    <section v-if="archive.visiblePapers.length" class="paper-list" id="paper-list" aria-live="polite">
      <PaperCard
        v-for="paper in archive.visiblePapers"
        :key="paper.id"
        :paper="paper"
        :tokens="archive.tokens"
      />
    </section>
    <section v-else class="paper-list" id="paper-list" aria-live="polite">
      <div v-if="!archive.basePapers.length" class="empty-state">
        <p class="empty-title">本期没有新增论文。</p>
        <button type="button" class="text-btn" data-action="all-history" @click="archive.showAllHistory">查看全部历史</button>
      </div>
      <div v-else-if="!archive.eligiblePapers.length && archive.hiddenScope" class="empty-state">
        <p class="empty-title">{{ archive.scope === "all" ? "当前历史范围内的论文都已隐藏。" : "本期的论文都已隐藏。" }}</p>
        <button type="button" class="text-btn" data-action="show-hidden" @click="preferences.toggleHidden">显示已隐藏的 {{ archive.hiddenScope }} 篇</button>
      </div>
      <div v-else class="empty-state">
        <p class="empty-title">没有匹配的论文。</p>
        <button type="button" class="text-btn" data-action="reset-filters" @click="archive.resetFilters">重置搜索与筛选</button>
      </div>
    </section>
  </section>
</template>
