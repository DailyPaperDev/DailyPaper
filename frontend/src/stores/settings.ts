import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { router } from "../router";
import {
  clearAiKeyApi,
  getAiSettingsApi,
  saveAiKeyApi,
} from "../services/settings";
import type { AiSettingsResponse } from "../types/api";
import { useContentStore } from "./content";
import { useReadingStore } from "./reading";
import { useUiStore } from "./ui";

export const useSettingsStore = defineStore("settings", () => {
  const content = useContentStore();
  const ui = useUiStore();
  const reading = useReadingStore();

  const aiSettings = ref<AiSettingsResponse | null>(null);
  const statusText = computed<string>(() => {
    if (!content.data?.aiConfigured) return "未配置";
    const hint = aiSettings.value?.apiKeyHint ? `（${aiSettings.value.apiKeyHint}）` : "";
    return `已配置${hint} · ${aiSettings.value?.model || "deepseek-v4.1-flash"}`;
  });

  async function refresh(): Promise<void> {
    try {
      const settings = await getAiSettingsApi();
      aiSettings.value = settings;
      if (content.data) content.data.aiConfigured = Boolean(settings.configured);
    } catch (error) {
      ui.showToast(`读取 AI 设置失败：${error instanceof Error ? error.message : String(error)}`, true);
    }
  }

  async function save(apiKey: string): Promise<boolean> {
    const trimmed = apiKey.trim();
    if (!trimmed) {
      ui.showToast("请输入 API Key", true);
      return false;
    }
    try {
      const settings = await saveAiKeyApi(trimmed);
      aiSettings.value = settings;
      if (content.data) content.data.aiConfigured = Boolean(settings.configured);
      ui.showToast("已保存");
      const pending = reading.pendingTranslationPaperId;
      reading.pendingTranslationPaperId = null;
      if (pending) {
        await router.push({ name: "recommend" });
        await reading.translateAbstract(pending);
      }
      return true;
    } catch (error) {
      ui.showToast(`保存失败：${error instanceof Error ? error.message : String(error)}`, true);
      return false;
    }
  }

  async function clear(): Promise<void> {
    if (!window.confirm("清除本机保存的 OpenCode Go API Key？")) return;
    try {
      const settings = await clearAiKeyApi();
      aiSettings.value = settings;
      if (content.data) content.data.aiConfigured = Boolean(settings.configured);
      ui.showToast("已清除 API Key");
    } catch (error) {
      ui.showToast(`清除失败：${error instanceof Error ? error.message : String(error)}`, true);
    }
  }

  return { aiSettings, statusText, refresh, save, clear };
});
