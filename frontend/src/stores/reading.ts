import { defineStore } from "pinia";
import { nextTick, reactive, ref } from "vue";
import { router } from "../router";
import { translatePaperApi } from "../services/translation";
import { useContentStore } from "./content";
import { useUiStore } from "./ui";

export const useReadingStore = defineStore("reading", () => {
  const content = useContentStore();
  const ui = useUiStore();

  const expandedAbstracts = reactive(new Set<string>());
  const chineseView = reactive(new Set<string>());
  const translatingIds = reactive(new Set<string>());
  const pendingTranslationPaperId = ref<string | null>(null);

  function toggleAbstract(paperId: string): void {
    if (expandedAbstracts.has(paperId)) expandedAbstracts.delete(paperId);
    else expandedAbstracts.add(paperId);
  }

  async function translateAbstract(paperId: string): Promise<void> {
    const paper = content.paperById(paperId);
    if (!paper) return;
    if (chineseView.has(paperId)) {
      chineseView.delete(paperId);
      return;
    }
    if (paper.abstractZh) {
      chineseView.add(paperId);
      return;
    }
    if (!content.data?.aiConfigured) {
      pendingTranslationPaperId.value = paperId;
      ui.showToast("请先配置 API Key");
      await router.push({ name: "settings" });
      await nextTick();
      document.getElementById("ai-api-key-input")?.focus();
      return;
    }
    if (translatingIds.has(paperId)) return;
    translatingIds.add(paperId);
    try {
      const result = await translatePaperApi(paperId);
      if (!result.text) throw new Error("没有返回译文");
      const fresh = content.paperById(paperId);
      if (fresh) {
        fresh.abstractZh = result.text;
        fresh.translationModel = result.model || "";
        fresh.translatedAt = new Date().toISOString();
      }
      chineseView.add(paperId);
      ui.showToast(result.cached ? "已切换中文" : "已翻译");
    } catch (error) {
      ui.showToast(`翻译失败：${error instanceof Error ? error.message : String(error)}`, true);
    } finally {
      translatingIds.delete(paperId);
    }
  }

  return {
    expandedAbstracts,
    chineseView,
    translatingIds,
    pendingTranslationPaperId,
    toggleAbstract,
    translateAbstract,
  };
});
