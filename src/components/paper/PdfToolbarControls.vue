<script setup lang="ts">
import { iconSvg } from "../../domain";
import { useI18n } from "vue-i18n";

const { t } = useI18n();

const props = withDefaults(defineProps<{
  notesOpen: boolean;
  infoOpen: boolean;
  movingWindow: boolean;
  windowStandalone: boolean;
  canToggleWindow: boolean;
  active?: boolean;
}>(), { active: true, infoOpen: false });

function domId(name: string): string | undefined {
  return props.active ? name : undefined;
}

const emit = defineEmits<{
  (event: "toggle-notes"): void;
  (event: "toggle-info"): void;
  (event: "toggle-window"): void;
}>();
</script>

<template>
  <div class="pdf-overlay-tools" role="toolbar" :aria-label="t('pdfToolbar.toolbarAria')">
    <button
      type="button"
      class="pdf-tool-btn pdf-icon-btn"
      :id="domId('pdf-notes-toggle')"
      :class="{ 'is-active': notesOpen }"
      :aria-controls="domId('pdf-notes-panel')"
      :aria-expanded="notesOpen"
      :data-tooltip="t('pdfToolbar.notes')"
      :aria-label="t('pdfToolbar.notes')"
      @click="emit('toggle-notes')"
    >
      <span class="icon-svg" aria-hidden="true" v-html="iconSvg('panel-right')"></span>
    </button>
    <button
      type="button"
      class="pdf-tool-btn pdf-icon-btn"
      :id="domId('pdf-window-toggle')"
      :disabled="movingWindow || !canToggleWindow"
      :data-tooltip="windowStandalone ? t('pdfToolbar.restoreMain') : t('pdfToolbar.detachWindow')"
      :aria-label="windowStandalone ? t('pdfToolbar.restoreMain') : t('pdfToolbar.detachWindow')"
      @click="emit('toggle-window')"
    >
      <span class="icon-svg" aria-hidden="true" v-html="iconSvg('picture-in-picture-2')"></span>
    </button>
    <button
      type="button"
      class="pdf-tool-btn pdf-icon-btn"
      :id="domId('pdf-info-btn')"
      :class="{ 'is-active': infoOpen }"
      :aria-controls="domId('pdf-metadata-panel')"
      :aria-expanded="infoOpen"
      :data-tooltip="t('pdfToolbar.metadataTip')"
      :aria-label="t('pdfToolbar.metadata')"
      @click="emit('toggle-info')"
    >
      <span class="icon-svg" aria-hidden="true" v-html="iconSvg('info')"></span>
    </button>
  </div>
</template>
