import { defineStore } from "pinia";
import { nextTick, reactive, ref } from "vue";
import { router } from "../router";
import { translatePaperApi } from "../services/translation";
import { useContentStore } from "./content";
import { useUiStore } from "./ui";

/** Stable field names shared by card layout, expansion state and translation cache. */
export type CardField = "abstract" | "method" | "contribution";
export const LONG_TEXT_LIMIT = 360;

export const useReadingStore = defineStore("reading", () => {
  const content = useContentStore();
  const ui = useUiStore();

  const expandedFields = reactive(new Set<string>());
  const chineseFields = reactive(new Set<string>());
  const translatingIds = reactive(new Set<string>());
  const pendingTranslationPaperId = ref<string | null>(null);

  function fieldKey(paperId: string, field: CardField): string {
    return `${paperId}::${field}`;
  }

  function isExpanded(paperId: string, field: CardField): boolean {
    return expandedFields.has(fieldKey(paperId, field));
  }

  function toggleField(paperId: string, field: CardField): void {
    const key = fieldKey(paperId, field);
    if (expandedFields.has(key)) expandedFields.delete(key);
    else expandedFields.add(key);
  }

  function toggleAbstract(paperId: string): void {
    toggleField(paperId, "abstract");
  }

  function isLong(text: string | null | undefined): boolean {
    return (text || "").length > LONG_TEXT_LIMIT;
  }

  function showChinese(paperId: string): boolean {
    return chineseFields.has(fieldKey(paperId, "abstract"));
  }

  async function translateAbstract(paperId: string): Promise<void> {
    const paper = content.paperById(paperId);
    if (!paper) return;
    const key = fieldKey(paperId, "abstract");
    if (chineseFields.has(key)) {
      chineseFields.delete(key);
      return;
    }
    if (paper.abstractZh) {
      chineseFields.add(key);
      return;
    }
    if (!paper.abstract) {
      ui.showToast("这篇论文暂无公开摘要可翻译", true);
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
      const result = await translatePaperApi(paperId, "abstract");
      if (!result.text) throw new Error("没有返回译文");
      const fresh = content.paperById(paperId);
      if (fresh) {
        fresh.abstractZh = result.text;
        fresh.translationModel = result.model || "";
        fresh.translatedAt = new Date().toISOString();
      }
      chineseFields.add(key);
      ui.showToast(result.cached ? "已切换中文" : "已翻译");
    } catch (error) {
      ui.showToast(`翻译失败：${error instanceof Error ? error.message : String(error)}`, true);
    } finally {
      translatingIds.delete(paperId);
    }
  }

  return {
    expandedFields,
    chineseFields,
    translatingIds,
    pendingTranslationPaperId,
    fieldKey,
    isExpanded,
    toggleField,
    toggleAbstract,
    isLong,
    showChinese,
    translateAbstract,
  };
});
