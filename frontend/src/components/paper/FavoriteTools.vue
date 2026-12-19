<script setup lang="ts">
import { computed, ref, watch } from "vue";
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

watch(() => props.favorite.note, (note) => {
  if ((note || "") !== noteDraft.value) noteDraft.value = note || "";
});
</script>

<template>
  <div class="favorite-tools">
    <div class="favorite-tool-row">
      <button
        v-if="loadingPdf || downloadingPdf"
        type="button"
        class="text-btn"
        data-action="lookup-pdf"
        :data-paper-id="paper.id"
        disabled
      >{{ downloadingPdf ? "下载中…" : "查找中…" }}</button>
      <button
        v-else-if="localPdf"
        type="button"
        class="text-btn"
        data-action="open-local-pdf"
        :data-paper-id="paper.id"
        @click="pdf.open(paper.id)"
      >打开本地 PDF</button>
      <template v-else-if="paper.pdfUrl">
        <a class="pdf-link" :href="paper.pdfUrl" target="_blank" rel="noopener noreferrer">开放获取 PDF ↗</a>
        <button
          type="button"
          class="text-btn"
          data-action="download-local-pdf"
          :data-paper-id="paper.id"
          @click="pdf.download(paper.id)"
        >下载到本地</button>
      </template>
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
      <button
        v-if="content.aiFeatures.insights"
        type="button"
        class="text-btn"
        data-action="copy-ai-prompt"
        :data-paper-id="paper.id"
        @click="favorites.copyAiPrompt(paper.id)"
      >复制解读提示词</button>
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
        class="text-btn"
        data-action="save-note"
        :data-paper-id="paper.id"
        @click="favorites.saveFavoriteNote(paper.id, noteDraft)"
      >保存笔记</button>
    </div>
  </div>
</template>
