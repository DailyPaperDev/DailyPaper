<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { iconSvg } from "../../domain";
import { useContentStore } from "../../stores/content";
import { useFavoritesStore } from "../../stores/favorites";
import { usePdfStore } from "../../stores/pdf";
import type { Favorite, Paper } from "../../types/api";

const props = defineProps<{ paper: Paper; favorite: Favorite }>();
const content = useContentStore();
const favorites = useFavoritesStore();
const pdf = usePdfStore();
const noteDraft = ref(props.favorite.note || "");
const noteId = computed(() => `favorite-note-${props.paper.id.replace(/[^a-zA-Z0-9_-]/g, "")}`);
const loadingPdf = computed(() => favorites.pdfLoadingIds.has(props.paper.id));
const downloadingPdf = computed(() => pdf.downloadingIds.has(props.paper.id));
const localPdf = computed(() => pdf.localPdf(props.paper.id));
const pdfState = computed(() => favorites.pdfStateOf(props.paper.id));
const pdfProgress = computed(() => favorites.pdfProgressById[props.paper.id] || "");
const busyPdf = computed(() => loadingPdf.value || downloadingPdf.value || Boolean(localPdf.value));
const showRetry = computed(() => (
  !busyPdf.value && pdfState.value.autoExhausted
));
const showDownload = computed(() => (
  !busyPdf.value
  && !showRetry.value
  && Boolean(props.paper.pdfUrl)
));
const showLookup = computed(() => (
  !busyPdf.value
  && !showRetry.value
  && !props.paper.pdfUrl
  && !props.paper.oaUrl
));
const lookupTitle = computed(() => {
  const reason = pdfState.value.lastError?.trim();
  if (reason) return `上次获取失败：${reason}；点击重试`;
  return props.paper.pdfCheckedAt ? "未找到开放获取 PDF，点击重新查找" : "查找开放获取 PDF";
});
const retryTitle = computed(() => {
  const reason = pdfState.value.lastError?.trim();
  const attempts = pdfState.value.attempts || pdfState.value.maxAttempts;
  return reason
    ? `自动获取失败（已尝试 ${attempts} 次）：${reason}；点击重试`
    : "自动获取失败，点击重试";
});
const spinnerTitle = computed(() => {
  if (downloadingPdf.value) return "正在下载 PDF…";
  return pdfProgress.value || "正在获取 PDF…";
});

watch(() => props.favorite.note, (note) => {
  if ((note || "") !== noteDraft.value) noteDraft.value = note || "";
});
</script>

<template>
  <div class="favorite-tools">
    <div v-if="loadingPdf || downloadingPdf || showRetry || showDownload || showLookup || content.aiFeatures.insights" class="favorite-tool-row">
      <button
        v-if="loadingPdf || downloadingPdf"
        type="button"
        class="icon-btn icon-color-pdf"
        :data-action="downloadingPdf ? 'download-local-pdf' : 'lookup-pdf'"
        :data-paper-id="paper.id"
        disabled
        :data-tooltip="spinnerTitle"
        :aria-label="spinnerTitle"
      >
        <span class="icon-svg is-spinning" aria-hidden="true" v-html="iconSvg('loader-circle')"></span>
      </button>
      <button
        v-else-if="showRetry"
        type="button"
        class="icon-btn icon-color-pdf"
        data-action="lookup-pdf"
        :data-paper-id="paper.id"
        :data-tooltip="retryTitle"
        :aria-label="retryTitle"
        @click="favorites.lookupFavoritePdf(paper.id)"
      >
        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('refresh-cw')"></span>
      </button>
      <button
        v-else-if="showDownload"
        type="button"
        class="icon-btn icon-color-pdf"
        data-action="download-local-pdf"
        :data-paper-id="paper.id"
        data-tooltip="下载 PDF 到本地"
        aria-label="下载 PDF 到本地"
        @click="pdf.download(paper.id)"
      >
        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('download')"></span>
      </button>
      <button
        v-else-if="showLookup"
        type="button"
        class="icon-btn icon-color-search"
        data-action="lookup-pdf"
        :data-paper-id="paper.id"
        :data-tooltip="lookupTitle"
        :aria-label="lookupTitle"
        @click="favorites.lookupFavoritePdf(paper.id)"
      >
        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('search')"></span>
      </button>
      <button
        v-if="content.aiFeatures.insights"
        type="button"
        class="icon-btn icon-color-copy"
        data-action="copy-ai-prompt"
        :data-paper-id="paper.id"
        data-tooltip="复制解读提示词"
        aria-label="复制解读提示词"
        @click="favorites.copyAiPrompt(paper.id)"
      >
        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('copy')"></span>
      </button>
    </div>
    <label class="fav-note-label" :for="noteId">笔记</label>
    <textarea
      :id="noteId"
      v-model="noteDraft"
      class="favorite-note"
      :data-note-for="paper.id"
      rows="3"
      placeholder="记下要精读的问题，或把 PDF 交给 AI 后得到的解读粘贴在这里…"
    ></textarea>
    <div class="favorite-note-actions">
      <button
        type="button"
        class="icon-btn icon-color-save"
        data-action="save-note"
        :data-paper-id="paper.id"
        data-tooltip="保存笔记"
        aria-label="保存笔记"
        @click="favorites.saveFavoriteNote(paper.id, noteDraft)"
      >
        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('check')"></span>
      </button>
    </div>
  </div>
</template>
