<script setup lang="ts">
import { getCurrentWindow } from "@tauri-apps/api/window";
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useRoute, useRouter } from "vue-router";
import { errorMessage, iconSvg } from "../../domain";
import { useConfigStore } from "../../stores/config";
import { useCollectorStore } from "../../stores/collector";
import { useContentStore } from "../../stores/content";
import { useThemeStore } from "../../stores/theme";
import { useUiStore } from "../../stores/ui";
import { useConfirmStore } from "../../stores/confirm";
import { useI18n } from "vue-i18n";

const { t } = useI18n();
const route = useRoute();
const router = useRouter();
const props = defineProps<{ pdfWindow?: boolean }>();
const collector = useCollectorStore();
const config = useConfigStore();
const content = useContentStore();
const theme = useThemeStore();
const ui = useUiStore();
const confirmDialog = useConfirmStore();
const currentWindow = getCurrentWindow();

interface PdfTabView {
  id: string;
  title: string;
  tooltip: string;
}

const pdfTabs = computed<PdfTabView[]>(() => ui.pdfTabIds.map((paperId) => {
  const paper = content.paperById(paperId);
  const fullTitle = paper?.title?.trim() || content.paperTitle(paperId) || paperId;
  const title = paper?.shortTitle?.trim() || fullTitle;
  return { id: paperId, title, tooltip: fullTitle };
}));
const pdfWindowTitle = computed(() => {
  const paperId = ui.pdfViewerId;
  if (!paperId) return t("titlebar.pdfReader");
  const paper = content.paperById(paperId);
  return paper?.title?.trim() || content.paperTitle(paperId) || t("titlebar.pdfReader");
});
const maximized = ref(false);
let unlistenResize: (() => void) | undefined;

async function refreshMaximized(): Promise<void> {
  try {
    maximized.value = await currentWindow.isMaximized();
  } catch {
    // Keep the last known window state when the platform query is unavailable.
  }
}

async function minimize(): Promise<void> {
  try {
    if (!props.pdfWindow && config.config.general.minimizeToTray) {
      await currentWindow.hide();
    } else {
      await currentWindow.minimize();
    }
  } catch (error) {
    ui.showToast(t("titlebar.minimizeFailed", { error: errorMessage(error) }), true);
  }
}

function toggleTheme(): void {
  theme.toggle();
  void config.syncThemeFromStore();
}

async function toggleMaximize(): Promise<void> {
  try {
    await currentWindow.toggleMaximize();
    await refreshMaximized();
  } catch (error) {
    ui.showToast(t("titlebar.adjustWindowFailed", { error: errorMessage(error) }), true);
  }
}

async function close(): Promise<void> {
  if (collector.running) {
    const confirmed = await confirmDialog.ask({
      message: t("titlebar.closeWhileCollecting"),
      danger: true,
    });
    if (!confirmed) return;
  }
  try {
    if (!props.pdfWindow && config.config.general.minimizeToTray) {
      await currentWindow.hide();
      return;
    }
    await currentWindow.close();
  } catch (error) {
    ui.showToast(t("titlebar.closeFailed", { error: errorMessage(error) }), true);
  }
}

function openProgress(): void {
  if (route.name !== "settings") void router.push({ name: "settings" });
}

onMounted(async () => {
  await refreshMaximized();
  try {
    unlistenResize = await currentWindow.onResized(() => {
      void refreshMaximized();
    });
  } catch {
    // Window resize events are best-effort; the maximize button still toggles.
  }
});

onBeforeUnmount(() => {
  unlistenResize?.();
});
</script>

<template>
  <header
    class="desktop-titlebar"
    id="desktop-titlebar"
    data-tauri-drag-region
  >
    <div class="desktop-titlebar-brand" data-tauri-drag-region>
      <img class="desktop-titlebar-logo" src="/favicon.svg" alt="" draggable="false" data-tauri-drag-region>
    </div>
    <nav
      v-if="!pdfWindow && pdfTabs.length"
      class="desktop-pdf-tabs"
      :aria-label="t('titlebar.pdfTabsLabel')"
    >
      <div
        v-for="tab in pdfTabs"
        :key="tab.id"
        class="desktop-pdf-tab"
        :class="{ 'is-active': ui.pdfViewerId === tab.id }"
        :data-pdf-tab="tab.id"
      >
        <button
          type="button"
          class="desktop-pdf-tab-main"
          :data-tooltip="tab.tooltip"
          :aria-label="t('titlebar.switchPdfTab', { title: tab.title })"
          :aria-current="ui.pdfViewerId === tab.id ? 'page' : undefined"
          @click="ui.activatePdfTab(tab.id)"
        >
          <span class="icon-svg desktop-pdf-tab-icon" aria-hidden="true" v-html="iconSvg('file-pdf')"></span>
          <span class="desktop-pdf-tab-title">{{ tab.title }}</span>
        </button>
        <button
          type="button"
          class="desktop-pdf-tab-close"
          :aria-label="t('titlebar.closePdfTab', { title: tab.title })"
          @click="ui.closePdfTab(tab.id)"
        >
          <span class="icon-svg" aria-hidden="true" v-html="iconSvg('x')"></span>
        </button>
      </div>
    </nav>
    <div v-if="pdfWindow" class="desktop-titlebar-document" :data-tooltip="pdfWindowTitle">
      <span class="desktop-titlebar-document-name">{{ pdfWindowTitle }}</span>
      <span id="desktop-titlebar-pdf-status" class="desktop-titlebar-document-status"></span>
    </div>
    <div class="desktop-titlebar-drag" data-tauri-drag-region></div>
    <div class="desktop-titlebar-actions">
      <div v-if="pdfWindow" id="desktop-titlebar-pdf-tools" class="desktop-titlebar-pdf-tools"></div>
      <span v-if="pdfWindow" class="desktop-titlebar-divider" aria-hidden="true"></span>
      <button
        v-if="!pdfWindow && collector.running"
        type="button"
        class="desktop-titlebar-progress"
        id="desktop-collector-progress"
        :data-tooltip="collector.progressMessage || t('titlebar.collectingFallback')"
        :aria-label="t('titlebar.collectingProgressLabel', { percent: collector.percent })"
        @click="openProgress"
      >
        <span class="desktop-titlebar-progress-track" aria-hidden="true">
          <span :style="{ width: `${collector.percent}%` }"></span>
        </span>
        <span class="desktop-titlebar-progress-text">{{ collector.percent }}%</span>
      </button>
      <button
        type="button"
        class="desktop-titlebar-btn theme-toggle"
        id="theme-toggle"
        :data-tooltip="theme.resolved === 'dark' ? t('titlebar.lightMode') : t('titlebar.darkMode')"
        :aria-label="theme.resolved === 'dark' ? t('titlebar.switchToLight') : t('titlebar.switchToDark')"
        @click="toggleTheme"
      >
        <span class="icon-svg" aria-hidden="true" v-html="iconSvg(theme.resolved === 'dark' ? 'sun' : 'moon')"></span>
      </button>
      <span class="desktop-titlebar-divider" aria-hidden="true"></span>
      <button
        type="button"
        class="desktop-titlebar-btn window-control"
        id="desktop-window-minimize"
        :data-tooltip="t('titlebar.minimize')"
        :aria-label="t('titlebar.minimize')"
        @click="minimize"
      >
        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('minus')"></span>
      </button>
      <button
        type="button"
        class="desktop-titlebar-btn window-control"
        id="desktop-window-maximize"
        :data-tooltip="maximized ? t('titlebar.restore') : t('titlebar.maximize')"
        :aria-label="maximized ? t('titlebar.restoreWindow') : t('titlebar.maximizeWindow')"
        @click="toggleMaximize"
      >
        <span class="icon-svg" aria-hidden="true" v-html="iconSvg(maximized ? 'copy' : 'square')"></span>
      </button>
      <button
        type="button"
        class="desktop-titlebar-btn window-control is-close"
        id="desktop-window-close"
        :data-tooltip="t('titlebar.close')"
        :aria-label="t('titlebar.closeWindow')"
        @click="close"
      >
        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('x')"></span>
      </button>
    </div>
  </header>
</template>
