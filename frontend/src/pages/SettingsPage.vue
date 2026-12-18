<script setup lang="ts">
import { onMounted, ref } from "vue";
import { useAppStore } from "../stores/app";
import { useCollectorStore } from "../stores/collector";
import { useContentStore } from "../stores/content";
import { useSettingsStore } from "../stores/settings";
import { useUiStore } from "../stores/ui";

const app = useAppStore();
const content = useContentStore();
const settings = useSettingsStore();
const ui = useUiStore();
const collector = useCollectorStore();
const apiKey = ref("");
const showJournals = ref(false);

onMounted(() => {
  settings.refresh();
  collector.refresh();
  collector.refreshJournals();
});

async function onSubmit(): Promise<void> {
  const key = apiKey.value.trim();
  if (!key) {
    ui.showToast("请输入 API Key", true);
    document.getElementById("ai-api-key-input")?.focus();
    return;
  }
  const ok = await settings.save(key);
  if (ok) apiKey.value = "";
}
</script>

<template>
  <section class="tab-view" id="settings-view" aria-label="设置">
    <form id="ai-settings-form" class="settings-panel" @submit.prevent="onSubmit">
      <h2 class="section-title">设置</h2>
      <p class="settings-status" id="ai-settings-status">{{ settings.statusText }}</p>
      <label for="ai-api-key-input">OpenCode Go API Key</label>
      <input
        id="ai-api-key-input"
        v-model="apiKey"
        type="password"
        autocomplete="off"
        spellcheck="false"
        placeholder="输入 API Key"
      >
      <div class="settings-actions">
        <button type="submit" class="primary-btn">保存</button>
        <button
          type="button"
          class="text-btn"
          id="ai-clear-key"
          :hidden="!content.data?.aiConfigured"
          @click="settings.clear"
        >清除 Key</button>
        <span class="settings-spacer"></span>
        <button type="button" class="text-btn" id="refresh-button" @click="app.checkForUpdates(true)">检查更新</button>
      </div>
    </form>

    <div class="settings-panel" id="collector-settings">
      <h2 class="section-title">论文自动采集</h2>
      <p class="settings-status" id="collector-status">{{ collector.statusText }}</p>
      <p class="settings-status">
        每天 {{ collector.status?.scheduledHour ?? 6 }} 点自动采集；也可手动触发。候选进入待审核池，不会自动精编。
      </p>
      <div class="settings-actions">
        <button
          type="button"
          class="primary-btn"
          id="collect-apply-btn"
          :disabled="collector.running"
          @click="collector.trigger(true)"
        >{{ collector.running ? "采集中…" : "立即采集并入池" }}</button>
        <button
          type="button"
          class="text-btn"
          id="collect-preview-btn"
          :disabled="collector.running"
          @click="collector.trigger(false)"
        >预览采集</button>
      </div>

      <div class="collector-journals">
        <button
          type="button"
          class="text-btn"
          id="toggle-journals-btn"
          @click="showJournals = !showJournals"
        >{{ showJournals ? "收起期刊列表" : `采集期刊（已选 ${collector.selectedJournals.length}）` }}</button>
      </div>
      <div v-if="showJournals" class="collector-journal-list">
        <label class="collector-journal-item" v-for="name in collector.availableJournals" :key="name">
          <input type="checkbox" :value="name" v-model="collector.selectedJournals">
          <span>{{ name }}</span>
        </label>
        <div class="settings-actions">
          <button type="button" class="text-btn" @click="collector.selectAll()">全选</button>
          <button type="button" class="text-btn" @click="collector.clearJournals()">清空</button>
          <span class="settings-spacer"></span>
          <button type="button" class="primary-btn" id="save-journals-btn" @click="collector.saveJournals()">保存期刊</button>
        </div>
      </div>
    </div>
  </section>
</template>
