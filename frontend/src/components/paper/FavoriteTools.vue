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
const showLookup = computed(() => (
  !loadingPdf.value
  && !downloadingPdf.value
  && !localPdf.value
  && !props.paper.pdfUrl
  && !props.paper.oaUrl
));
const lookupTitle = computed(() => (
  props.paper.pdfCheckedAt ? "未找到开放获取 PDF，点击重新查找" : "查找开放获取 PDF"
));

watch(() => props.favorite.note, (note) => {
  if ((note || "") !== noteDraft.value) noteDraft.value = note || "";
});
</script>

<template>
  <div class="favorite-tools">
    <div v-if="loadingPdf || downloadingPdf || (!localPdf && paper.pdfUrl) || showLookup || content.aiFeatures.insights" class="favorite-tool-row">
      <button
        v-if="loadingPdf || downloadingPdf"
        type="button"
        class="icon-btn icon-color-pdf"
        :data-action="downloadingPdf ? 'download-local-pdf' : 'lookup-pdf'"
        :data-paper-id="paper.id"
        disabled
        :data-tooltip="downloadingPdf ? '正在下载 PDF…' : '正在查找 PDF…'"
        :aria-label="downloadingPdf ? '正在下载 PDF…' : '正在查找 PDF…'"
      >
        <span class="icon-svg is-spinning" aria-hidden="true" v-html="iconSvg('loader-circle')"></span>
      </button>
      <button
        v-else-if="!localPdf && paper.pdfUrl"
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
