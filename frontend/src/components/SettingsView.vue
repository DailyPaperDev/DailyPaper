<script setup>
import { computed, ref } from "vue";
import {
  checkForUpdates,
  clearAiSettings,
  saveAiSettings,
  showToast,
  state,
} from "../store";

const apiKey = ref("");
const statusText = computed(() => {
  if (!state.data.aiConfigured) return "未配置";
  const hint = state.aiSettings?.apiKeyHint ? `（${state.aiSettings.apiKeyHint}）` : "";
  return `已配置${hint} · ${state.aiSettings?.model || "deepseek-v4.1-flash"}`;
});

async function onSubmit() {
  const key = apiKey.value.trim();
  if (!key) {
    showToast("请输入 API Key", true);
    document.getElementById("ai-api-key-input")?.focus();
    return;
  }
  const ok = await saveAiSettings(key);
  if (ok) apiKey.value = "";
}
</script>

<template>
  <section class="tab-view" id="settings-view" aria-label="设置">
    <form id="ai-settings-form" class="settings-panel" @submit.prevent="onSubmit">
      <h2 class="section-title">设置</h2>
      <p class="settings-status" id="ai-settings-status">{{ statusText }}</p>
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
          :hidden="!state.data.aiConfigured"
          @click="clearAiSettings"
        >清除 Key</button>
        <span class="settings-spacer"></span>
        <button type="button" class="text-btn" id="refresh-button" @click="checkForUpdates(true)">检查更新</button>
      </div>
    </form>
  </section>
</template>
