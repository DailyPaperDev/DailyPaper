<script setup lang="ts">
import { onMounted, ref } from "vue";
import { useAppStore } from "../stores/app";
import { useContentStore } from "../stores/content";
import { useSettingsStore } from "../stores/settings";
import { useUiStore } from "../stores/ui";

const app = useAppStore();
const content = useContentStore();
const settings = useSettingsStore();
const ui = useUiStore();
const apiKey = ref("");

onMounted(() => settings.refresh());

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
  </section>
</template>
