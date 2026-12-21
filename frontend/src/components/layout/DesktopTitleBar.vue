<script setup lang="ts">
import { getCurrentWindow } from "@tauri-apps/api/window";
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useRoute, useRouter } from "vue-router";
import { iconSvg } from "../../domain";
import { useAppStore } from "../../stores/app";
import { useCollectorStore } from "../../stores/collector";
import { useOnboardingStore } from "../../stores/onboarding";
import { useThemeStore } from "../../stores/theme";
import { useUiStore } from "../../stores/ui";

const route = useRoute();
const router = useRouter();
const app = useAppStore();
const collector = useCollectorStore();
const onboarding = useOnboardingStore();
const theme = useThemeStore();
const ui = useUiStore();
const currentWindow = getCurrentWindow();

const pageLabels: Record<string, string> = {
  recommend: "每日推荐",
  favorites: "收藏夹",
  daily: "论文池",
  preferences: "偏好",
  settings: "设置",
};
const pageLabel = computed(() => (
  onboarding.active ? "首次设置" : pageLabels[String(route.name || "")] || "每日推荐"
));
const checking = ref(false);
const maximized = ref(false);
let unlistenResize: (() => void) | undefined;

async function refreshMaximized(): Promise<void> {
  try {
    maximized.value = await currentWindow.isMaximized();
  } catch {
    // Keep the last known window state when the platform query is unavailable.
  }
}

async function checkUpdates(): Promise<void> {
  if (checking.value) return;
  checking.value = true;
  try {
    await app.checkForUpdates(true);
  } finally {
    checking.value = false;
  }
}

async function minimize(): Promise<void> {
  try {
    await currentWindow.minimize();
  } catch (error) {
    ui.showToast(`无法最小化窗口：${error instanceof Error ? error.message : String(error)}`, true);
  }
}

async function toggleMaximize(): Promise<void> {
  try {
    await currentWindow.toggleMaximize();
    await refreshMaximized();
  } catch (error) {
    ui.showToast(`无法调整窗口：${error instanceof Error ? error.message : String(error)}`, true);
  }
}

async function close(): Promise<void> {
  if (collector.running && !window.confirm("采集任务正在进行，确定关闭 DailyPaper 吗？")) return;
  try {
    await currentWindow.close();
  } catch (error) {
    ui.showToast(`无法关闭窗口：${error instanceof Error ? error.message : String(error)}`, true);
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
      <span class="desktop-titlebar-app" data-tauri-drag-region>DailyPaper</span>
      <span class="desktop-titlebar-sep" aria-hidden="true">/</span>
      <span class="desktop-titlebar-page" data-tauri-drag-region>{{ pageLabel }}</span>
    </div>
    <div class="desktop-titlebar-drag" data-tauri-drag-region></div>
    <div class="desktop-titlebar-actions">
      <button
        v-if="collector.running"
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
        type="button"
        class="desktop-titlebar-btn"
        id="desktop-check-updates"
        :class="{ 'is-busy': checking }"
        data-tooltip="检查更新"
        aria-label="检查更新"
        :disabled="checking"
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
