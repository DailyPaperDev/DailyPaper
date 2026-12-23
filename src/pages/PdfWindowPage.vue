<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import PdfViewer from "../components/paper/PdfViewer.vue";
import DesktopTitleBar from "../components/layout/DesktopTitleBar.vue";
import ToastHost from "../components/layout/ToastHost.vue";
import { parsePdfAttachmentId, parsePdfPaperId, queryValue } from "../domain/urlState";
import { useAppStore } from "../stores/app";
import { useContentStore } from "../stores/content";
import { useThemeStore } from "../stores/theme";
import { useUiStore } from "../stores/ui";
import { useI18n } from "vue-i18n";

const { t } = useI18n();

const route = useRoute();
const router = useRouter();
const app = useAppStore();
const content = useContentStore();
const ui = useUiStore();
useThemeStore();

const routeReady = ref(false);
const missingPaper = ref(false);
const paperId = computed(() => parsePdfPaperId(route.query));
const paperTitle = computed(() => queryValue(route.query, "pdfTitle").trim().slice(0, 300));
const attachmentId = computed(() => parsePdfAttachmentId(route.query));

watch([paperId, paperTitle, attachmentId], ([id, title, attachment]) => {
  if (id && title) content.rememberPaperTitle(id, title);
  if (id) {
    ui.setPdfAttachment(id, attachment);
    missingPaper.value = false;
    ui.openPdfViewer(id);
  } else if (routeReady.value) {
    missingPaper.value = true;
  }
}, { immediate: true });

onMounted(async () => {
  void app.init({ poll: false });
  await router.isReady();
  routeReady.value = true;
  if (!paperId.value) missingPaper.value = true;
});
</script>

<template>
  <DesktopTitleBar pdf-window />
  <Suspense>
    <PdfViewer v-if="ui.pdfViewerId" :paper-id="ui.pdfViewerId" standalone />
    <template #fallback>
      <div class="pdf-overlay is-standalone" role="status" aria-live="polite">
        <div class="pdf-overlay-hint">{{ t("pdfViewer.loadingViewer") }}</div>
      </div>
    </template>
  </Suspense>
  <div
    v-if="!ui.pdfViewerId"
    class="pdf-overlay is-standalone"
    id="pdf-window-state"
    role="alert"
  >
    <div class="pdf-overlay-hint" :class="{ 'is-error': missingPaper || app.fatalError }">
      {{ app.fatalError || (missingPaper ? t("pdfViewer.missingPaper") : t("pdfViewer.loadingViewer")) }}
    </div>
  </div>
  <ToastHost />
</template>
