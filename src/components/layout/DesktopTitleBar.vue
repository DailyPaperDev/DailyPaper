<script setup lang="ts">
import { getCurrentWindow } from "@tauri-apps/api/window";
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useRoute, useRouter } from "vue-router";
import { errorMessage, iconSvg } from "../../domain";
import { useAppStore } from "../../stores/app";
import { useCollectorStore } from "../../stores/collector";
import { useContentStore } from "../../stores/content";
import { useThemeStore } from "../../stores/theme";
import { useUiStore } from "../../stores/ui";

const route = useRoute();
const router = useRouter();
const app = useAppStore();
const collector = useCollectorStore();
const content = useContentStore();
const theme = useThemeStore();
const ui = useUiStore();
const currentWindow = getCurrentWindow();
defineProps<{ pdfWindow?: boolean }>();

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
  if (!paperId) return "PDF 阅读";
  const paper = content.paperById(paperId);
  return paper?.title?.trim() || content.paperTitle(paperId) || "PDF 阅读";
});
const checking = ref(false);
const maximized = ref(false);
const checkUpdatesTooltip = computed(() => {
  if (app.appUpdateStatus === "downloading") return app.appUpdateProgress === null
    ? `正在下载新版本 v${app.appUpdateVersion}`
    : `正在下载新版本 v${app.appUpdateVersion}（${app.appUpdateProgress}%）`;
  if (app.appUpdateStatus === "installing") return "正在重启并应用更新";
  if (app.appUpdateStatus === "ready") return `新版本 v${app.appUpdateVersion} 已就绪，请重启更新`;
  return "检查更新";
});
const updateBusy = computed(() => checking.value || app.appUpdateBusy);
let unlistenResize: (() => void) | undefined;

async function refreshMaximized(): Promise<void> {
  try {
    maximized.value = await currentWindow.isMaximized();
  } catch {
    // Keep the last known window state when the platform query is unavailable.
  }
}

async function checkUpdates(): Promise<void> {
  if (checking.value || app.appUpdateBusy) return;
  checking.value = true;
  try {
    await app.checkForUpdates(false);
    await app.checkAppUpdate(true);
  } finally {
    checking.value = false;
  }
}

async function minimize(): Promise<void> {
  try {
    await currentWindow.minimize();
  } catch (error) {
    ui.showToast(`无法最小化窗口：${errorMessage(error)}`, true);
  }
}

async function toggleMaximize(): Promise<void> {
  try {
    await currentWindow.toggleMaximize();
    await refreshMaximized();
  } catch (error) {
    ui.showToast(`无法调整窗口：${errorMessage(error)}`, true);
  }
}

async function close(): Promise<void> {
  if (collector.running && !window.confirm("采集任务正在进行，确定关闭 DailyPaper 吗？")) return;
  try {
    await currentWindow.close();
  } catch (error) {
    ui.showToast(`无法关闭窗口：${errorMessage(error)}`, true);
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
      aria-label="打开的 PDF 标签页"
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
          :aria-label="`切换到 ${tab.title}`"
          :aria-current="ui.pdfViewerId === tab.id ? 'page' : undefined"
          @click="ui.activatePdfTab(tab.id)"
        >
          <span class="icon-svg desktop-pdf-tab-icon" aria-hidden="true" v-html="iconSvg('file-pdf')"></span>
          <span class="desktop-pdf-tab-title">{{ tab.title }}</span>
        </button>
        <button
          type="button"
          class="desktop-pdf-tab-close"
          :data-tooltip="`关闭 ${tab.title}`"
          :aria-label="`关闭 ${tab.title}`"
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
        :data-tooltip="collector.progressMessage || '正在采集论文'"
        :aria-label="`正在采集 ${collector.percent}%，打开设置`"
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
        :data-tooltip="theme.resolved === 'dark' ? '浅色模式' : '深色模式'"
        :aria-label="theme.resolved === 'dark' ? '切换为浅色模式' : '切换为深色模式'"
        @click="theme.toggle()"
      >
        <span class="icon-svg" aria-hidden="true" v-html="iconSvg(theme.resolved === 'dark' ? 'sun' : 'moon')"></span>
      </button>
      <button
        v-if="!pdfWindow"
        type="button"
        class="desktop-titlebar-btn"
        id="desktop-check-updates"
        :class="{ 'is-busy': updateBusy }"
        :data-tooltip="checkUpdatesTooltip"
        :aria-label="checkUpdatesTooltip"
        :aria-disabled="updateBusy"
        @click="checkUpdates"
      >
        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('refresh-cw')"></span>
      </button>
      <span class="desktop-titlebar-divider" aria-hidden="true"></span>
      <button
        type="button"
        class="desktop-titlebar-btn window-control"
        id="desktop-window-minimize"
        data-tooltip="最小化"
        aria-label="最小化"
        @click="minimize"
      >
        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('minus')"></span>
      </button>
      <button
        type="button"
        class="desktop-titlebar-btn window-control"
        id="desktop-window-maximize"
        :data-tooltip="maximized ? '还原' : '最大化'"
        :aria-label="maximized ? '还原窗口' : '最大化窗口'"
        @click="toggleMaximize"
      >
        <span class="icon-svg" aria-hidden="true" v-html="iconSvg(maximized ? 'copy' : 'square')"></span>
      </button>
      <button
        type="button"
        class="desktop-titlebar-btn window-control is-close"
        id="desktop-window-close"
        data-tooltip="关闭"
        aria-label="关闭窗口"
        @click="close"
      >
        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('x')"></span>
      </button>
    </div>
  </header>
</template>
