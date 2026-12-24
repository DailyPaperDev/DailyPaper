<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useContentStore } from "../../stores/content";
import { useFavoritesStore } from "../../stores/favorites";
import { usePdfStore } from "../../stores/pdf";
import type { Favorite, Paper } from "../../types/api";
import AppIcon from "../ui/AppIcon.vue";
import IconButton from "../ui/IconButton.vue";
import { useI18n } from "vue-i18n";

const { t } = useI18n();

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
const showRetry = computed(() => !busyPdf.value && pdfState.value.autoExhausted);
const showDownload = computed(() => !busyPdf.value && !showRetry.value && Boolean(props.paper.pdfUrl));
const showLookup = computed(() => (
  !busyPdf.value && !showRetry.value && !props.paper.pdfUrl && !props.paper.oaUrl
));
const lookupTitle = computed(() => {
  const reason = pdfState.value.lastError?.trim();
  if (reason) return t("favoriteTools.lookupPreviousFailed", { reason });
  return props.paper.pdfCheckedAt ? t("favoriteTools.lookupNotFoundChecked") : t("favoriteTools.lookupFind");
});
const retryTitle = computed(() => {
  const reason = pdfState.value.lastError?.trim();
  const attempts = pdfState.value.attempts || pdfState.value.maxAttempts;
  return reason
    ? t("favoriteTools.autoFailedReason", { attempts, reason })
    : t("favoriteTools.autoFailed");
});
const spinnerTitle = computed(() => {
  if (downloadingPdf.value) return t("favoriteTools.downloadingPdf");
  return pdfProgress.value || t("favoriteTools.fetchingPdf");
});

watch(() => props.favorite.note, (note) => {
  if ((note || "") !== noteDraft.value) noteDraft.value = note || "";
});
</script>

<template>
  <div class="favorite-tools">
    <div v-if="loadingPdf || downloadingPdf || showRetry || showDownload || showLookup || content.aiFeatures.insights" class="favorite-tool-row">
      <IconButton
        v-if="loadingPdf || downloadingPdf"
        class="icon-color-pdf"
        :data-action="downloadingPdf ? 'download-local-pdf' : 'lookup-pdf'"
        :data-paper-id="paper.id"
        disabled
        :tooltip="spinnerTitle"
        :label="spinnerTitle"
      >
        <AppIcon name="loader-circle" spinning />
      </IconButton>
      <IconButton
        v-else-if="showRetry"
        icon="refresh-cw"
        class="icon-color-pdf"
        data-action="lookup-pdf"
        :data-paper-id="paper.id"
        :tooltip="retryTitle"
        :label="retryTitle"
        @click="favorites.lookupFavoritePdf(paper.id)"
      />
      <IconButton
        v-else-if="showDownload"
        icon="download"
        class="icon-color-pdf"
        data-action="download-local-pdf"
        :data-paper-id="paper.id"
        :tooltip="t('favoriteTools.downloadPdf')"
        :label="t('favoriteTools.downloadPdf')"
        @click="pdf.download(paper.id)"
      />
      <IconButton
        v-else-if="showLookup"
        icon="search"
        class="icon-color-search"
        data-action="lookup-pdf"
        :data-paper-id="paper.id"
        :tooltip="lookupTitle"
        :label="lookupTitle"
        @click="favorites.lookupFavoritePdf(paper.id)"
      />
      <IconButton
        v-if="content.aiFeatures.insights"
        icon="copy"
        class="icon-color-copy"
        data-action="copy-ai-prompt"
        :data-paper-id="paper.id"
        :tooltip="t('favoriteTools.copyPrompt')"
        :label="t('favoriteTools.copyPrompt')"
        @click="favorites.copyAiPrompt(paper.id)"
      />
    </div>
    <textarea
      :id="noteId"
      v-model="noteDraft"
      class="favorite-note"
      :data-note-for="paper.id"
      rows="3"
      :aria-label="t('favoriteTools.noteAria')"
      :placeholder="t('favoriteTools.notePlaceholder')"
    ></textarea>
    <div class="favorite-note-actions">
      <IconButton
        icon="check"
        class="icon-color-save"
        data-action="save-note"
        :data-paper-id="paper.id"
        :tooltip="t('favoriteTools.saveNote')"
        :label="t('favoriteTools.saveNote')"
        @click="favorites.saveFavoriteNote(paper.id, noteDraft)"
      />
    </div>
  </div>
</template>
