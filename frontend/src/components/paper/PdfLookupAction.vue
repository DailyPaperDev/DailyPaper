<script setup lang="ts">
import { computed } from "vue";
import { useFavoritesStore } from "../../stores/favorites";
import type { Paper } from "../../types/api";

const props = defineProps<{ paper: Paper }>();
const favorites = useFavoritesStore();
const loadingPdf = computed(() => favorites.pdfLoadingIds.has(props.paper.id));
</script>

<template>
  <button
    v-if="loadingPdf"
    type="button"
    class="text-btn"
    data-action="lookup-pdf"
    :data-paper-id="paper.id"
    disabled
  >查找中…</button>
  <a v-else-if="paper.pdfUrl" class="pdf-link" :href="paper.pdfUrl" target="_blank" rel="noopener noreferrer">打开 PDF ↗</a>
  <a v-else-if="paper.oaUrl" class="pdf-link" :href="paper.oaUrl" target="_blank" rel="noopener noreferrer">开放获取全文 ↗</a>
  <span v-else-if="paper.pdfCheckedAt" class="pdf-missing">未找到开放获取 PDF</span>
  <button
    v-else
    type="button"
    class="text-btn"
    data-action="lookup-pdf"
    :data-paper-id="paper.id"
    @click="favorites.lookupFavoritePdf(paper.id)"
  >查找开放获取 PDF</button>
</template>
