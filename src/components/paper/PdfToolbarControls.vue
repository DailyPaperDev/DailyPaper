<script setup lang="ts">
import { iconSvg } from "../../domain";

defineProps<{
  ready: boolean;
  canPrevPage: boolean;
  canNextPage: boolean;
  zoomPercent: number;
  zoomMode: string;
  notesOpen: boolean;
  annotationCount: number;
  movingWindow: boolean;
  windowStandalone: boolean;
  canToggleWindow: boolean;
}>();

const emit = defineEmits<{
  (event: "prev-page"): void;
  (event: "next-page"): void;
  (event: "zoom-out"): void;
  (event: "zoom-in"): void;
  (event: "fit-width"): void;
  (event: "toggle-notes"): void;
  (event: "toggle-window"): void;
}>();
</script>

<template>
  <div class="pdf-overlay-tools" role="toolbar" aria-label="PDF 阅读工具栏">
    <button type="button" class="pdf-tool-btn pdf-icon-btn" id="pdf-prev-page" :disabled="!canPrevPage" data-tooltip="上一页 (PageUp / ←)" aria-label="上一页" @click="emit('prev-page')">
      <span class="icon-svg" aria-hidden="true" v-html="iconSvg('chevron-left')"></span>
    </button>
    <button type="button" class="pdf-tool-btn pdf-icon-btn" id="pdf-next-page" :disabled="!canNextPage" data-tooltip="下一页 (PageDown / →)" aria-label="下一页" @click="emit('next-page')">
      <span class="icon-svg" aria-hidden="true" v-html="iconSvg('chevron-right')"></span>
    </button>
    <span class="pdf-zoom-group">
      <button type="button" class="pdf-tool-btn pdf-icon-btn" id="pdf-zoom-out" :disabled="!ready" data-tooltip="缩小 (-)" aria-label="缩小" @click="emit('zoom-out')">
        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('minus')"></span>
      </button>
      <span class="pdf-zoom-level" id="pdf-zoom-level" aria-live="polite">{{ zoomPercent }}%</span>
      <button type="button" class="pdf-tool-btn pdf-icon-btn" id="pdf-zoom-in" :disabled="!ready" data-tooltip="放大 (+)" aria-label="放大" @click="emit('zoom-in')">
        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('plus')"></span>
      </button>
    </span>
    <button type="button" class="pdf-tool-btn pdf-icon-btn" id="pdf-fit-width" :class="{ 'is-active': zoomMode === 'fit-width' }" :disabled="!ready" data-tooltip="适应宽度 (0)" aria-label="适应宽度" @click="emit('fit-width')">
      <span class="icon-svg" aria-hidden="true" v-html="iconSvg('move-horizontal')"></span>
    </button>
    <button type="button" class="pdf-tool-btn pdf-icon-btn" id="pdf-notes-toggle" :class="{ 'is-active': notesOpen }" aria-controls="pdf-notes-panel" :aria-expanded="notesOpen" data-tooltip="标注与备注" aria-label="标注与备注" @click="emit('toggle-notes')">
      <span class="icon-svg" aria-hidden="true" v-html="iconSvg('panel-right')"></span>
      <span v-if="annotationCount" class="pdf-tool-badge">{{ annotationCount }}</span>
    </button>
    <button
      type="button"
      class="pdf-tool-btn pdf-icon-btn"
      id="pdf-window-toggle"
      :disabled="movingWindow || !canToggleWindow"
      :data-tooltip="windowStandalone ? '还原到主窗口' : '分离到独立窗口'"
      :aria-label="windowStandalone ? '还原到主窗口' : '分离到独立窗口'"
      @click="emit('toggle-window')"
    >
      <span class="icon-svg" aria-hidden="true" v-html="iconSvg('picture-in-picture-2')"></span>
    </button>
  </div>
</template>
