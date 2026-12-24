<script setup lang="ts">
import { computed } from "vue";
import { formatBytes } from "../../domain";
import type { PdfMetadataResponse } from "../../types/api";
import AppIcon from "../ui/AppIcon.vue";
import { useI18n } from "vue-i18n";

const props = defineProps<{
  active: boolean;
  loading: boolean;
  error: string;
  metadata: PdfMetadataResponse | null;
}>();

defineEmits<{
  (event: "close"): void;
  (event: "retry"): void;
}>();

const { t } = useI18n();
const DOCUMENT_FIELD_KEYS = [
  "title",
  "author",
  "subject",
  "keywords",
  "creator",
  "producer",
  "creationDate",
  "modificationDate",
] as const;

const metadataRows = computed(() => {
  const info = props.metadata;
  if (!info) return [];
  const rows: Array<{ key: string; label: string; value: string }> = DOCUMENT_FIELD_KEYS.flatMap((key) => {
    const value = info[key]?.trim();
    return value ? [{ key, label: t(`pdfViewer.metadata.${key}`), value }] : [];
  });
  rows.push({ key: "pageCount", label: t("pdfViewer.metadata.pageCount"), value: String(info.pageCount) });
  rows.push({ key: "fileSize", label: t("pdfViewer.metadata.fileSize"), value: formatBytes(info.fileSize) });
  const fileName = info.fileName?.trim();
  if (fileName) rows.push({ key: "fileName", label: t("pdfViewer.metadata.fileName"), value: fileName });
  return rows;
});

const hasDocumentFields = computed(() => (
  Boolean(props.metadata)
  && DOCUMENT_FIELD_KEYS.some((key) => Boolean(props.metadata?.[key]?.trim()))
));
</script>

<template>
  <div class="pdf-metadata-backdrop" @click="$emit('close')"></div>
  <section
    class="pdf-metadata-dialog"
    :id="active ? 'pdf-metadata-panel' : undefined"
    role="dialog"
    aria-modal="true"
    :aria-label="t('pdfViewer.metadata.panelTitle')"
  >
    <header class="pdf-metadata-head">
      <strong>{{ t("pdfViewer.metadata.panelTitle") }}</strong>
      <button
        type="button"
        class="pdf-icon-btn pdf-metadata-close"
        :id="active ? 'pdf-metadata-close' : undefined"
        :data-tooltip="t('common.close')"
        :aria-label="t('common.close')"
        @click="$emit('close')"
      >
        <AppIcon name="x" />
      </button>
    </header>
    <div class="pdf-metadata-body">
      <div v-if="loading" class="pdf-overlay-hint" role="status">{{ t("pdfViewer.metadata.loading") }}</div>
      <div v-else-if="error" class="pdf-overlay-hint is-error" role="alert">
        {{ error }}
        <button type="button" class="text-btn" @click="$emit('retry')">{{ t("common.retry") }}</button>
      </div>
      <template v-else-if="metadata">
        <p v-if="!hasDocumentFields" class="pdf-metadata-empty">{{ t("pdfViewer.metadata.empty") }}</p>
        <dl class="pdf-metadata-list">
          <div v-for="row in metadataRows" :key="row.key" class="pdf-metadata-row" :data-metadata-key="row.key">
            <dt>{{ row.label }}</dt>
            <dd>{{ row.value }}</dd>
          </div>
        </dl>
      </template>
    </div>
  </section>
</template>
