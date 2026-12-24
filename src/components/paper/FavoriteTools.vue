<script setup lang="ts">
import { computed } from "vue";
import { useFavoritesStore } from "../../stores/favorites";
import { usePdfStore } from "../../stores/pdf";
import type { Paper } from "../../types/api";
import AppIcon from "../ui/AppIcon.vue";
import IconButton from "../ui/IconButton.vue";
import { useI18n } from "vue-i18n";

const { t } = useI18n();

const props = defineProps<{ paper: Paper }>();
const favorites = useFavoritesStore();
const pdf = usePdfStore();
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
</script>

<template>
  <div class="favorite-tools">
    <div v-if="loadingPdf || downloadingPdf || showRetry || showDownload || showLookup" class="favorite-tool-row">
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
    </div>
  </div>
</template>
