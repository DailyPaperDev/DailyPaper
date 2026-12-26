<script setup lang="ts">
import AppIcon from "../ui/AppIcon.vue";
import { useI18n } from "vue-i18n";

const { t } = useI18n();

const props = withDefaults(defineProps<{
  notesOpen: boolean;
  infoOpen: boolean;
  movingWindow: boolean;
  windowStandalone: boolean;
  canToggleWindow: boolean;
  active?: boolean;
  agentOpen?: boolean;
  agentEnabled?: boolean;
}>(), { active: true, infoOpen: false, agentEnabled: false });

function domId(name: string): string | undefined {
  return props.active ? name : undefined;
}

const emit = defineEmits<{
  (event: "toggle-notes"): void;
  (event: "toggle-info"): void;
  (event: "toggle-window"): void;
  (event: "toggle-agent"): void;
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
      <AppIcon name="panel-right" />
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
      <AppIcon name="picture-in-picture-2" />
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
      <AppIcon name="info" />
    </button>
    <button
      v-if="agentEnabled"
      type="button"
      class="pdf-tool-btn pdf-icon-btn"
      :id="domId('pdf-agent-toggle')"
      :class="{ 'is-active': agentOpen }"
      :aria-controls="domId('pdf-agent-panel')"
      :aria-expanded="agentOpen"
      :data-tooltip="agentOpen ? t('agent.ui.sidebarCollapse') : t('agent.ui.sidebarExpand')"
      :aria-label="agentOpen ? t('agent.ui.sidebarCollapse') : t('agent.ui.sidebarExpand')"
      @click="emit('toggle-agent')"
    >
      <AppIcon name="sparkles" />
    </button>
  </div>
</template>
