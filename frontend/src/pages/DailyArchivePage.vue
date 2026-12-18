<script setup lang="ts">
import { onMounted, watch } from "vue";
import { useRoute } from "vue-router";
import ArchiveControls from "../components/archive/ArchiveControls.vue";
import ArchiveEmptyState from "../components/archive/ArchiveEmptyState.vue";
import ArchiveSummary from "../components/archive/ArchiveSummary.vue";
import PaperList from "../components/common/PaperList.vue";
import { useArchiveStore } from "../stores/archive";

const route = useRoute();
const archive = useArchiveStore();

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
    <ArchiveSummary />
    <PaperList
      v-if="archive.visiblePapers.length"
      id="paper-list"
      :papers="archive.visiblePapers"
      :tokens="archive.tokens"
    />
    <section v-else class="paper-list" id="paper-list" aria-live="polite">
      <ArchiveEmptyState />
    </section>
  </section>
</template>
