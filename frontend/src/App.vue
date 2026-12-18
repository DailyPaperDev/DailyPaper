<script setup lang="ts">
import { onMounted } from "vue";
import AppTabs from "./components/layout/AppTabs.vue";
import ToastHost from "./components/layout/ToastHost.vue";
import PdfViewer from "./components/paper/PdfViewer.vue";
import { useDocumentTitle } from "./composables/useDocumentTitle";
import { useAppStore } from "./stores/app";
import { useUiStore } from "./stores/ui";

const app = useAppStore();
const ui = useUiStore();
useDocumentTitle();
onMounted(() => app.init());

function reload(): void {
  window.location.reload();
}
</script>

<template>
  <div v-if="app.fatalError" class="page-width">
    <div id="app-state" role="alert">
      <strong>无法连接本地论文日报服务。</strong><br>
      {{ app.fatalError }}<br>
      请确认本地服务正在运行：后端执行 <code>uv run dailypaper serve</code>，前端执行 <code>npm run dev</code>；或使用项目根目录的 <code>start.cmd</code>。
      <br><button type="button" class="text-btn" id="retry-button" @click="reload">重新加载</button>
    </div>
  </div>
  <template v-else-if="app.ready">
    <AppTabs />
    <main class="page-width">
      <router-view />
    </main>
    <ToastHost />
    <PdfViewer v-if="ui.pdfViewerId" />
  </template>
  <div v-else class="page-width" style="padding:40px 0;color:#727a75;font-size:14px;">正在连接本地 SQLite 数据库…</div>
</template>
