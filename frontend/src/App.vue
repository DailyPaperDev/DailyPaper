<script setup lang="ts">
import { onMounted } from "vue";
import AppTabs from "./components/layout/AppTabs.vue";
import ToastHost from "./components/layout/ToastHost.vue";
import PdfViewer from "./components/paper/PdfViewer.vue";
import { useDocumentTitle } from "./composables/useDocumentTitle";
import OnboardingPage from "./pages/OnboardingPage.vue";
import { useAppStore } from "./stores/app";
import { useCollectorStore } from "./stores/collector";
import { useOnboardingStore } from "./stores/onboarding";
import { useUiStore } from "./stores/ui";

const app = useAppStore();
const ui = useUiStore();
const onboarding = useOnboardingStore();
const collector = useCollectorStore();
useDocumentTitle();

onMounted(async () => {
  await app.init();
  if (app.ready) await onboarding.load();
});

function reload(): void {
  window.location.reload();
}
</script>

<template>
  <div v-if="app.fatalError" class="page-width">
    <div id="app-state" role="alert">
      <strong>无法连接本地论文日报服务。</strong><br>
      {{ app.fatalError }}<br>
      请确认本地服务正在运行：后端执行 <code>uv run dailypaper serve</code>，前端执行 <code>npm run dev</code>；或使用项目根目录的 <code>start.sh</code> / <code>start.cmd</code>。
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
    <ToastHost />
    <PdfViewer v-if="ui.pdfViewerId" />
  </template>
  <div v-else class="page-width app-loading">正在连接本地论文日报服务…</div>
</template>
