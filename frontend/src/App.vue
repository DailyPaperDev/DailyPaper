<script setup lang="ts">
import { defineAsyncComponent, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useRoute } from "vue-router";
import AppTabs from "./components/layout/AppTabs.vue";
import DesktopTitleBar from "./components/layout/DesktopTitleBar.vue";
import ToastHost from "./components/layout/ToastHost.vue";
import { isTauri } from "@tauri-apps/api/core";
const PdfViewer = defineAsyncComponent(() => import("./components/paper/PdfViewer.vue"));
import { iconSvg } from "./domain";
import { useDocumentTitle } from "./composables/useDocumentTitle";
import { useUrlStateSync } from "./composables/useUrlStateSync";
import OnboardingPage from "./pages/OnboardingPage.vue";
import { useAppStore } from "./stores/app";
import { useCollectorStore } from "./stores/collector";
import { useOnboardingStore } from "./stores/onboarding";
import { useThemeStore } from "./stores/theme";
import { useUiStore } from "./stores/ui";

const route = useRoute();
const desktopShell = isTauri();
const app = useAppStore();
const ui = useUiStore();
const onboarding = useOnboardingStore();
const collector = useCollectorStore();
useDocumentTitle();
useThemeStore();
useUrlStateSync();

const showBackToTop = ref(false);
let backToTopTicking = false;

function updateBackToTop(): void {
  backToTopTicking = false;
  if (ui.pdfViewerId) {
    showBackToTop.value = false;
    return;
  }
  const doc = document.documentElement;
  const scrollTop = window.scrollY || doc.scrollTop || 0;
  const remaining = doc.scrollHeight - (scrollTop + window.innerHeight);
  showBackToTop.value = scrollTop > 120 && remaining <= 160;
}

function scheduleBackToTopUpdate(): void {
  if (backToTopTicking) return;
  backToTopTicking = true;
  window.requestAnimationFrame(updateBackToTop);
}

function scrollToTop(): void {
  const reduced = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
  window.scrollTo({ top: 0, left: 0, behavior: reduced ? "auto" : "smooth" });
  showBackToTop.value = false;
}

watch(() => [route.fullPath, ui.pdfViewerId], async () => {
  await nextTick();
  scheduleBackToTopUpdate();
});

let pdfBackgroundScrollY = 0;
watch(
  () => Boolean(ui.pdfViewerId),
  (open, wasOpen) => {
    if (open) {
      pdfBackgroundScrollY = window.scrollY || document.documentElement.scrollTop || 0;
      document.documentElement.classList.add("pdf-viewer-open");
    } else {
      document.documentElement.classList.remove("pdf-viewer-open");
      if (wasOpen) {
        const targetY = pdfBackgroundScrollY;
        window.requestAnimationFrame(() => {
          window.scrollTo({ top: targetY, left: 0, behavior: "auto" });
        });
      }
    }
  },
  { immediate: true },
);

onMounted(async () => {
  window.addEventListener("scroll", scheduleBackToTopUpdate, { passive: true });
  window.addEventListener("resize", scheduleBackToTopUpdate);
  await app.init();
  if (app.ready) await onboarding.load();
  scheduleBackToTopUpdate();
});
onBeforeUnmount(() => {
  window.removeEventListener("scroll", scheduleBackToTopUpdate);
  window.removeEventListener("resize", scheduleBackToTopUpdate);
  document.documentElement.classList.remove("pdf-viewer-open");
});

function reload(): void {
  window.location.reload();
}
</script>

<template>
  <DesktopTitleBar v-if="desktopShell" />
  <div v-if="app.fatalError" class="page-width">
    <div id="app-state" role="alert">
      <template v-if="desktopShell">
        <strong>桌面后端启动失败。</strong><br>
        {{ app.fatalError }}<br>
        请重新启动 DailyPaper，或检查本地数据目录与日志。
      </template>
      <template v-else>
        <strong>无法连接本地论文日报服务。</strong><br>
        {{ app.fatalError }}<br>
        请确认本地服务正在运行：后端执行 <code>uv run dailypaper serve</code>，前端执行 <code>npm run dev</code>；或使用项目根目录的 <code>start.sh</code> / <code>start.cmd</code>。
      </template>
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
        <router-view />
      </main>
    </template>
    <button
      v-if="showBackToTop && !ui.pdfViewerId"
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
        <div v-if="ui.pdfViewerId" class="pdf-overlay" id="pdf-loader" role="status" aria-live="polite">
          <div class="pdf-overlay-hint">正在加载 PDF 阅读器…</div>
        </div>
      </template>
    </Suspense>
  </template>
  <div v-else class="page-width app-loading">{{ desktopShell ? "正在启动桌面后端…" : "正在连接本地论文日报服务…" }}</div>
</template>
