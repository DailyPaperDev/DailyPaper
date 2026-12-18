<script setup>
import { onMounted, watchEffect } from "vue";
import AppTabs from "./components/AppTabs.vue";
import DailyView from "./components/DailyView.vue";
import FavoritesView from "./components/FavoritesView.vue";
import PreferencesView from "./components/PreferencesView.vue";
import RecommendView from "./components/RecommendView.vue";
import SettingsView from "./components/SettingsView.vue";
import ToastHost from "./components/ToastHost.vue";
import { documentTitle, init, state } from "./store";

function reload() {
  window.location.reload();
}

onMounted(() => init());
watchEffect(() => {
  document.title = documentTitle();
});
</script>

<template>
  <div v-if="state.fatalError" class="page-width">
    <div id="app-state" role="alert">
      <strong>无法连接本地论文日报服务。</strong><br>
      {{ state.fatalError }}<br>
      请确认本地服务正在运行：后端执行 <code>uv run dailypaper serve</code>，前端执行 <code>npm run dev</code>；或使用项目根目录的 <code>start.cmd</code>。
      <br><button type="button" class="text-btn" id="retry-button" @click="reload">重新加载</button>
    </div>
  </div>
  <template v-else-if="state.ready">
    <AppTabs />
    <main class="page-width">
      <RecommendView v-show="state.tab === 'recommend'" />
      <FavoritesView v-show="state.tab === 'favorites'" />
      <DailyView v-show="state.tab === 'daily'" />
      <PreferencesView v-show="state.tab === 'preferences'" />
      <SettingsView v-show="state.tab === 'settings'" />
    </main>
    <ToastHost />
  </template>
  <div v-else class="page-width" style="padding:40px 0;color:#727a75;font-size:14px;">正在连接本地 SQLite 数据库…</div>
</template>
