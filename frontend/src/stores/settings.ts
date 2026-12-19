import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { router } from "../router";
import {
  clearAiKeyApi,
  getAiSettingsApi,
  saveAiKeyApi,
} from "../services/settings";
import {
  createProviderApi,
  deleteProviderApi,
  getProvidersApi,
  setDefaultProviderApi,
  testProviderApi,
  updateProviderApi,
  type ProviderInput,
} from "../services/aiproviders";
import type { AiProvider, AiProvidersResponse, AiSettingsResponse } from "../types/api";
import { useContentStore } from "./content";
import { useReadingStore } from "./reading";
import { useUiStore } from "./ui";

export const useSettingsStore = defineStore("settings", () => {
  const content = useContentStore();
  const ui = useUiStore();
  const reading = useReadingStore();

  const aiSettings = ref<AiSettingsResponse | null>(null);
  const providers = ref<AiProvider[]>([]);
  const defaultId = ref<string | null>(null);

  const activeProvider = computed<AiProvider | null>(
    () => providers.value.find((item) => item.id === defaultId.value) ?? providers.value[0] ?? null,
  );
  const statusText = computed<string>(() => {
    const active = activeProvider.value;
    if (!active?.configured) return "未配置 API Key";
    return `${active.name} · ${active.model}（${active.apiKeyHint || "已配置"}）`;
  });

  function applyProviderState(data: AiProvidersResponse): void {
    providers.value = data.providers;
    defaultId.value = data.defaultId;
    if (content.data) {
      content.data.aiConfigured = Boolean(data.configured);
    }
  }

  async function refresh(): Promise<void> {
    try {
      const [settings, providerState] = await Promise.all([
        getAiSettingsApi(),
        getProvidersApi(),
      ]);
      aiSettings.value = settings;
      applyProviderState(providerState);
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
      await refresh();
      ui.showToast("已保存");
      await resumePendingTranslation();
      return true;
    } catch (error) {
      ui.showToast(`保存失败：${error instanceof Error ? error.message : String(error)}`, true);
      return false;
    }
  }

  async function clear(): Promise<void> {
    if (!window.confirm("清除当前 provider 保存的 API Key？")) return;
    try {
      const settings = await clearAiKeyApi();
      aiSettings.value = settings;
      await refresh();
      ui.showToast("已清除 API Key");
    } catch (error) {
      ui.showToast(`清除失败：${error instanceof Error ? error.message : String(error)}`, true);
    }
  }

  async function create(input: ProviderInput, quiet = false): Promise<boolean> {
    try {
      applyProviderState(await createProviderApi(input));
      if (!quiet) ui.showToast("已新增 provider");
      return true;
    } catch (error) {
      ui.showToast(`新增失败：${error instanceof Error ? error.message : String(error)}`, true);
      return false;
    }
  }

  async function update(id: string, input: ProviderInput, quiet = false): Promise<boolean> {
    try {
      applyProviderState(await updateProviderApi(id, input));
      if (!quiet) ui.showToast("已保存 provider");
      await resumePendingTranslation();
      return true;
    } catch (error) {
      ui.showToast(`保存失败：${error instanceof Error ? error.message : String(error)}`, true);
      return false;
    }
  }

  async function remove(id: string): Promise<void> {
    if (!window.confirm("删除该 provider？本地保存的 API Key 也会一并删除。")) return;
    try {
      applyProviderState(await deleteProviderApi(id));
      ui.showToast("已删除 provider");
    } catch (error) {
      ui.showToast(`删除失败：${error instanceof Error ? error.message : String(error)}`, true);
    }
  }

  async function setDefault(id: string): Promise<void> {
    try {
      applyProviderState(await setDefaultProviderApi(id));
      ui.showToast("已切换默认 provider");
    } catch (error) {
      ui.showToast(`切换失败：${error instanceof Error ? error.message : String(error)}`, true);
    }
  }

  async function test(id: string): Promise<void> {
    ui.showToast("正在测试连接…");
    try {
      const result = await testProviderApi(id);
      if (result.ok) {
        ui.showToast("连接成功");
      } else {
        ui.showToast(`连接失败（${result.category || "unknown"}）：${result.error || "未知错误"}`, true);
      }
    } catch (error) {
      ui.showToast(`测试失败：${error instanceof Error ? error.message : String(error)}`, true);
    }
  }

  async function resumePendingTranslation(): Promise<void> {
    const pending = reading.pendingTranslationPaperId;
    reading.pendingTranslationPaperId = null;
    const pendingInsight = reading.pendingInsight;
    reading.pendingInsight = null;
    if (pending || pendingInsight) {
      await router.push({ name: "recommend" });
    }
    if (pending) {
      await reading.translateAbstract(pending);
    }
    if (pendingInsight) {
      await reading.generateInsight(pendingInsight.paperId, pendingInsight.field);
    }
  }

  return {
    aiSettings, providers, defaultId, activeProvider, statusText,
    refresh, save, clear, create, update, remove, setDefault, test,
  };
});
