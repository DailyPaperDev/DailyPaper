<script setup lang="ts">
import EmptyState from "../layout/EmptyState.vue";
import { useArchiveStore } from "../../stores/archive";
import { usePreferencesStore } from "../../stores/preferences";

const archive = useArchiveStore();
const preferences = usePreferencesStore();
</script>

<template>
  <EmptyState
    v-if="!archive.basePapers.length"
    title="本期没有新增论文。"
    action-label="查看全部历史"
    action="all-history"
    @action="archive.showAllHistory"
  />
  <EmptyState
    v-else-if="!archive.eligiblePapers.length && archive.hiddenScope"
    :title="archive.scope === 'all' ? '当前历史范围内的论文都已隐藏。' : '本期的论文都已隐藏。'"
    :action-label="`显示已隐藏的 ${archive.hiddenScope} 篇`"
    action="show-hidden"
    @action="preferences.toggleHidden"
  />
  <EmptyState
    v-else
    title="没有匹配的论文。"
    action-label="重置搜索与筛选"
    action="reset-filters"
    @action="archive.resetFilters"
  />
</template>
