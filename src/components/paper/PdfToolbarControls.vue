<script setup lang="ts">
import { iconSvg } from "../../domain";
import { useI18n } from "vue-i18n";

const { t } = useI18n();

const props = withDefaults(defineProps<{
  ready: boolean;
  canPrevPage: boolean;
  canNextPage: boolean;
  zoomPercent: number;
  notesOpen: boolean;
  movingWindow: boolean;
  windowStandalone: boolean;
  canToggleWindow: boolean;
  active?: boolean;
}>(), { active: true });

function domId(name: string): string | undefined {
  return props.active ? name : undefined;
}

const emit = defineEmits<{
  (event: "prev-page"): void;
  (event: "next-page"): void;
  (event: "zoom-out"): void;
  (event: "zoom-in"): void;
  (event: "toggle-notes"): void;
  (event: "toggle-window"): void;
}>();
</script>

<template>
  <div class="pdf-overlay-tools" role="toolbar" :aria-label="t('pdfToolbar.toolbarAria')">
    <button type="button" class="pdf-tool-btn pdf-icon-btn" :id="domId('pdf-prev-page')" :disabled="!canPrevPage" :data-tooltip="t('pdfToolbar.prevTip')" :aria-label="t('pdfToolbar.prevPage')" @click="emit('prev-page')">
      <span class="icon-svg" aria-hidden="true" v-html="iconSvg('chevron-left')"></span>
    </button>
    <button type="button" class="pdf-tool-btn pdf-icon-btn" :id="domId('pdf-next-page')" :disabled="!canNextPage" :data-tooltip="t('pdfToolbar.nextTip')" :aria-label="t('pdfToolbar.nextPage')" @click="emit('next-page')">
      <span class="icon-svg" aria-hidden="true" v-html="iconSvg('chevron-right')"></span>
    </button>
    <span class="pdf-zoom-group">
      <button type="button" class="pdf-tool-btn pdf-icon-btn" :id="domId('pdf-zoom-out')" :disabled="!ready" :data-tooltip="t('pdfToolbar.zoomOutTip')" :aria-label="t('pdfToolbar.zoomOut')" @click="emit('zoom-out')">
        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('minus')"></span>
      </button>
      <span class="pdf-zoom-level" :id="domId('pdf-zoom-level')" aria-live="polite">{{ zoomPercent }}%</span>
      <button type="button" class="pdf-tool-btn pdf-icon-btn" :id="domId('pdf-zoom-in')" :disabled="!ready" :data-tooltip="t('pdfToolbar.zoomInTip')" :aria-label="t('pdfToolbar.zoomIn')" @click="emit('zoom-in')">
        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('plus')"></span>
      </button>
    </span>
    <button type="button" class="pdf-tool-btn pdf-icon-btn" :id="domId('pdf-notes-toggle')" :class="{ 'is-active': notesOpen }" :aria-controls="domId('pdf-notes-panel')" :aria-expanded="notesOpen" :data-tooltip="t('pdfToolbar.notes')" :aria-label="t('pdfToolbar.notes')" @click="emit('toggle-notes')">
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
  </div>
</template>
