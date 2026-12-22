<script setup lang="ts">
import { appScroller, errorMessage } from "./domain";
import { computed, defineAsyncComponent, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useRoute } from "vue-router";
import AppTabs from "./components/layout/AppTabs.vue";
import DesktopTitleBar from "./components/layout/DesktopTitleBar.vue";
import ToastHost from "./components/layout/ToastHost.vue";
const PdfViewer = defineAsyncComponent(() => import("./components/paper/PdfViewer.vue"));
import { iconSvg } from "./domain";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow, LogicalSize, PhysicalSize } from "@tauri-apps/api/window";
import { useDocumentTitle } from "./composables/useDocumentTitle";
import { useUrlStateSync } from "./composables/useUrlStateSync";
import { FAVORITE_PDF_EVENT, openDesktopExternalUrl, PDF_RESTORE_EVENT } from "./services/desktop";
import OnboardingPage from "./pages/OnboardingPage.vue";
import { useAppStore } from "./stores/app";
import { useCollectorStore } from "./stores/collector";
import { useFavoritesStore } from "./stores/favorites";
import { useOnboardingStore } from "./stores/onboarding";
import { useThemeStore } from "./stores/theme";
import { useUiStore } from "./stores/ui";
import type { FavoritePdfProgress, PdfWindowViewState } from "./types/api";

const route = useRoute();
const app = useAppStore();
const ui = useUiStore();
const onboarding = useOnboardingStore();
const collector = useCollectorStore();
const favorites = useFavoritesStore();
const currentWindow = getCurrentWindow();
const ONBOARDING_WINDOW_SIZE = { width: 780, height: 720 };
const ONBOARDING_MIN_SIZE = { width: 660, height: 600 };
const APP_MIN_SIZE = { width: 1024, height: 680 };
const APP_DEFAULT_SIZE = { width: 1360, height: 900 };
const onboardingWindowMode = computed(
  () => onboarding.active && Boolean(onboarding.status?.firstRun),
);
const onboardingWindowActive = ref(false);
let onboardingWindowEntered = false;
let savedWindowBounds: { width: number; height: number } | null = null;

async function enterOnboardingWindow(): Promise<void> {
  if (onboardingWindowEntered) return;
  onboardingWindowEntered = true;
  try {
    const size = await currentWindow.outerSize();
    if (!savedWindowBounds && size.width > 0 && size.height > 0) {
      savedWindowBounds = { width: size.width, height: size.height };
    }
    if (await currentWindow.isMaximized()) await currentWindow.unmaximize();
    await currentWindow.setResizable(true);
    await currentWindow.setMinSize(new LogicalSize(ONBOARDING_MIN_SIZE.width, ONBOARDING_MIN_SIZE.height));
    await currentWindow.setMaxSize(null);
    await currentWindow.setDecorations(true);
    onboardingWindowActive.value = true;
    document.documentElement.classList.add("onboarding-window-mode");
    await currentWindow.setTitle("DailyPaper 设置");
    await currentWindow.setSize(new LogicalSize(ONBOARDING_WINDOW_SIZE.width, ONBOARDING_WINDOW_SIZE.height));
    await currentWindow.center();
  } catch {
    onboardingWindowEntered = false;
  }
}

async function leaveOnboardingWindow(): Promise<void> {
  if (!onboardingWindowEntered) return;
  onboardingWindowEntered = false;
  try {
    await currentWindow.setDecorations(false);
    onboardingWindowActive.value = false;
    document.documentElement.classList.remove("onboarding-window-mode");
    await currentWindow.setMinSize(new LogicalSize(APP_MIN_SIZE.width, APP_MIN_SIZE.height));
    await currentWindow.setTitle("DailyPaper");
    if (savedWindowBounds) {
      await currentWindow.setSize(new PhysicalSize(savedWindowBounds.width, savedWindowBounds.height));
    } else {
      await currentWindow.setSize(new LogicalSize(APP_DEFAULT_SIZE.width, APP_DEFAULT_SIZE.height));
    }
    await currentWindow.center();
  } catch {
    onboardingWindowActive.value = false;
    document.documentElement.classList.remove("onboarding-window-mode");
  }
}

watch(onboardingWindowMode, (active) => {
  if (active) void enterOnboardingWindow();
  else void leaveOnboardingWindow();
}, { immediate: true });
useDocumentTitle();
useThemeStore();
useUrlStateSync();

const showBackToTop = ref(false);
let backToTopTicking = false;
const pdfOpen = computed(() => Boolean(ui.pdfViewerId) && ui.pdfViewerVisible);
let desktopExternalLinkHandler: ((event: MouseEvent) => void) | undefined;
let unlistenPdfRestore: (() => void) | undefined;
let unlistenFavoritePdf: (() => void) | undefined;
let favoritePdfResumeRequested = false;

interface PdfRestoreEventPayload {
  paperId: string;
  view?: PdfWindowViewState;
}

function onDesktopExternalLink(event: MouseEvent): void {
  if (event.defaultPrevented) return;
  if (event.type === "click" ? event.button !== 0 : event.button !== 1) return;
  const target = event.target instanceof Element ? event.target.closest("a[href]") : null;
  if (!(target instanceof HTMLAnchorElement)) return;
  const href = target.getAttribute("href");
  if (!href) return;
  let url: URL;
  try {
    url = new URL(href, window.location.href);
  } catch {
    return;
  }
  if (url.protocol !== "http:" && url.protocol !== "https:") return;
  const isExternal = target.target === "_blank" || url.origin !== window.location.origin;
  if (!isExternal) return;
  event.preventDefault();
  void openDesktopExternalUrl(url.href).catch((error) => {
    ui.showToast(`无法打开链接：${errorMessage(error)}`, true);
  });
}

function updateBackToTop(): void {
  backToTopTicking = false;
  if (pdfOpen.value) {
    showBackToTop.value = false;
    return;
  }
  const scroller = appScroller();
  const scrollTop = scroller.scrollTop;
  const remaining = scroller.scrollHeight - (scrollTop + scroller.clientHeight);
  showBackToTop.value = scrollTop > 120 && remaining <= 160;
}

function scheduleBackToTopUpdate(): void {
  if (backToTopTicking) return;
  backToTopTicking = true;
  window.requestAnimationFrame(updateBackToTop);
}

function scrollToTop(): void {
  const reduced = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
  appScroller().scrollTo({ top: 0, left: 0, behavior: reduced ? "auto" : "smooth" });
  showBackToTop.value = false;
}

watch(() => [route.fullPath, ui.pdfViewerId, ui.pdfViewerVisible], async () => {
  await nextTick();
  scheduleBackToTopUpdate();
});

let pdfBackgroundScrollY = 0;
watch(
  pdfOpen,
  (open, wasOpen) => {
    if (open) {
      pdfBackgroundScrollY = appScroller().scrollTop;
      document.documentElement.classList.add("pdf-viewer-open");
    } else {
      document.documentElement.classList.remove("pdf-viewer-open");
      if (wasOpen) {
        const targetY = pdfBackgroundScrollY;
        window.requestAnimationFrame(() => {
          appScroller().scrollTo({ top: targetY, left: 0, behavior: "auto" });
        });
      }
    }
  },
  { immediate: true },
);

function maybeResumeFavoritePdfs(): void {
  if (favoritePdfResumeRequested || !app.ready || !onboarding.loaded || onboarding.active) return;
  favoritePdfResumeRequested = true;
  void favorites.resumePdfDownloads();
}

watch(() => [app.ready, onboarding.loaded, onboarding.active], maybeResumeFavoritePdfs);

onMounted(async () => {
  desktopExternalLinkHandler = onDesktopExternalLink;
  window.addEventListener("click", desktopExternalLinkHandler, true);
  window.addEventListener("auxclick", desktopExternalLinkHandler, true);
  window.addEventListener("scroll", scheduleBackToTopUpdate, { passive: true });
  window.addEventListener("resize", scheduleBackToTopUpdate);
  try {
    unlistenPdfRestore = await listen<PdfRestoreEventPayload>(PDF_RESTORE_EVENT, (event) => {
      const payload = event.payload;
      if (!payload || typeof payload.paperId !== "string" || !payload.paperId) return;
      ui.openPdfViewerWithRestore(payload.paperId, payload.view || {});
    });
  } catch {
    // Restoring a detached PDF is best-effort if event listening is unavailable.
  }
  try {
    unlistenFavoritePdf = await listen<FavoritePdfProgress>(FAVORITE_PDF_EVENT, (event) => {
      favorites.handlePdfProgressEvent(event.payload);
    });
  } catch {
    // Favorite PDF progress events are best-effort if listening is unavailable.
  }
  await app.init();
  if (app.ready) await onboarding.load();
  maybeResumeFavoritePdfs();
  scheduleBackToTopUpdate();
});
onBeforeUnmount(() => {
  unlistenPdfRestore?.();
  unlistenFavoritePdf?.();
  if (desktopExternalLinkHandler) {
    window.removeEventListener("click", desktopExternalLinkHandler, true);
    window.removeEventListener("auxclick", desktopExternalLinkHandler, true);
  }
  window.removeEventListener("scroll", scheduleBackToTopUpdate);
  window.removeEventListener("resize", scheduleBackToTopUpdate);
  document.documentElement.classList.remove("pdf-viewer-open");
});

function reload(): void {
  window.location.reload();
}
</script>

<template>
  <DesktopTitleBar v-if="!onboardingWindowActive" />
  <div v-if="app.fatalError" class="page-width">
    <div id="app-state" role="alert">
      <strong>桌面后端启动失败。</strong><br>
      {{ app.fatalError }}<br>
      请重新启动 DailyPaper，或检查本地数据目录与日志。
      <br><button type="button" class="text-btn" id="retry-button" @click="reload">重新加载</button>
    </div>
  </div>
  <template v-else-if="app.ready && onboarding.loaded">
    <OnboardingPage v-if="onboarding.active" />
    <template v-else>
      <AppTabs />
      <div v-if="collector.running" class="page-width collection-banner" role="status" aria-live="polite">
        <div class="progress-meta">
          <span>{{ collector.progressMessage || "正在采集论文…" }}</span>
          <strong>{{ collector.percent }}%</strong>
        </div>
        <div
          class="progress-track"
          role="progressbar"
          aria-label="采集进度"
          aria-valuemin="0"
          aria-valuemax="100"
          :aria-valuenow="collector.percent"
        >
          <div class="progress-fill" :style="{ width: `${collector.percent}%` }"></div>
        </div>
      </div>
      <main class="page-width">
        <router-view v-slot="{ Component }">
          <keep-alive>
            <component :is="Component" />
          </keep-alive>
        </router-view>
      </main>
    </template>
    <button
      v-if="showBackToTop && !pdfOpen"
      type="button"
      class="back-to-top"
      data-action="back-to-top"
      data-tooltip="回到顶部"
      aria-label="回到顶部"
      @click="scrollToTop"
    >
      <span class="icon-svg" aria-hidden="true" v-html="iconSvg('arrow-up')"></span>
    </button>
    <ToastHost />
    <Suspense>
      <PdfViewer v-if="ui.pdfViewerId" />
      <template #fallback>
        <div v-if="pdfOpen" class="pdf-overlay" id="pdf-loader" role="status" aria-live="polite">
          <div class="pdf-overlay-hint">正在加载 PDF 阅读器…</div>
        </div>
      </template>
    </Suspense>
  </template>
  <div v-else class="page-width app-loading">正在启动桌面后端…</div>
</template>
