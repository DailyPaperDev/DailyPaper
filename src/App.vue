<script setup lang="ts">
import { appScroller, errorMessage } from "./domain";
import { computed, defineAsyncComponent, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useRoute } from "vue-router";
import AppTabs from "./components/layout/AppTabs.vue";
import DesktopTitleBar from "./components/layout/DesktopTitleBar.vue";
import ToastHost from "./components/layout/ToastHost.vue";
import ConfirmDialog from "./components/ui/ConfirmDialog.vue";
const PdfViewer = defineAsyncComponent(() => import("./components/paper/PdfViewer.vue"));
import { iconSvg } from "./domain";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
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
import { useI18n } from "vue-i18n";
import type { FavoritePdfProgress, PdfWindowViewState } from "./types/api";

const { t } = useI18n();
const route = useRoute();
const app = useAppStore();
const ui = useUiStore();
const onboarding = useOnboardingStore();
const collector = useCollectorStore();
const favorites = useFavoritesStore();
const isOnboardingWindow = getCurrentWindow().label === "onboarding";
if (isOnboardingWindow) document.documentElement.classList.add("onboarding-window-mode");
watch(() => onboarding.active, () => ui.hideToast());
if (!isOnboardingWindow) {
  useDocumentTitle();
  useUrlStateSync();
}
useThemeStore();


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
    ui.showToast(t("app.openLinkFailed", { error: errorMessage(error) }), true);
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
  if (isOnboardingWindow || favoritePdfResumeRequested || !app.ready || !onboarding.loaded || onboarding.active) return;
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
  <template v-if="isOnboardingWindow">
    <div v-if="app.fatalError" class="onboarding-window-state" role="alert">
      <strong>{{ t("app.backendStartFailedTitle") }}</strong>
      <span>{{ app.fatalError }}</span>
    </div>
    <OnboardingPage v-else-if="app.ready && onboarding.loaded" />
    <div v-else class="onboarding-window-state">{{ t("app.preparingSetup") }}</div>
  </template>
  <template v-else>
    <DesktopTitleBar />
    <div v-if="app.fatalError" class="page-width">
      <div id="app-state" role="alert">
        <strong>{{ t("app.backendStartFailedTitle") }}</strong><br>
        {{ app.fatalError }}<br>
        {{ t("app.backendStartFailedDetail") }}
        <br><button type="button" class="text-btn" id="retry-button" @click="reload">{{ t("app.reload") }}</button>
      </div>
    </div>
    <template v-else-if="app.ready && onboarding.loaded">
      <OnboardingPage v-if="onboarding.active" />
      <template v-else>
        <AppTabs />
        <div v-if="collector.running" class="page-width collection-banner" role="status" aria-live="polite">
          <div class="progress-meta">
            <span>{{ collector.progressMessage || t("app.collectingPapers") }}</span>
            <strong>{{ collector.percent }}%</strong>
          </div>
          <div
            class="progress-track"
            role="progressbar"
            :aria-label="t('app.collectionProgress')"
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
        :data-tooltip="t('app.backToTop')"
        :aria-label="t('app.backToTop')"
        @click="scrollToTop"
      >
        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('arrow-up')"></span>
      </button>
      <ToastHost v-if="!onboarding.active" />
      <ConfirmDialog v-if="!onboarding.active" />
      <Suspense>
        <PdfViewer
          v-for="tabId in ui.pdfTabIds"
          :key="tabId"
          :paper-id="tabId"
          :active="ui.pdfViewerVisible && ui.pdfViewerId === tabId"
        />
        <template #fallback>
          <div v-if="pdfOpen" class="pdf-overlay" id="pdf-loader" role="status" aria-live="polite">
            <div class="pdf-overlay-hint">{{ t("app.loadingPdfViewer") }}</div>
          </div>
        </template>
      </Suspense>
    </template>
    <div v-else class="page-width app-loading">{{ t("app.startingBackend") }}</div>
  </template>
</template>
