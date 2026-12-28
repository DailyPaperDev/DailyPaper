import { defineStore } from "pinia";
import { nextTick, reactive, ref } from "vue";
import { errorMessage } from "../domain";
import { router } from "../router";
import { generateInsightApi } from "../services/insights";
import { translatePaperApi } from "../services/translation";
import type { InsightField } from "../types/api";
import { useContentStore } from "./content";
import { useUiStore } from "./ui";
import { translate as t } from "../i18n";

/** Stable field names shared by card layout, expansion state and translation cache. */
type CardField = "abstract" | "method" | "contribution";
const LONG_TEXT_LIMIT = 360;

function replaceSet(target: Set<string>, keys: string[]): void {
  const next = new Set(keys);
  if (next.size === target.size && [...next].every((key) => target.has(key))) return;
  target.clear();
  for (const key of next) target.add(key);
}

export const useReadingStore = defineStore("reading", () => {
  const content = useContentStore();
  const ui = useUiStore();
  const expandedFields = reactive(new Set<string>());
  const chineseFields = reactive(new Set<string>());
  const chineseTitles = reactive(new Set<string>());
  const translatingIds = reactive(new Set<string>());
  const translatingTitleIds = reactive(new Set<string>());
  const generatingInsights = reactive(new Set<string>());
  const pendingTranslationPaperId = ref<string | null>(null);
  const pendingTitleTranslationPaperId = ref<string | null>(null);
  const pendingInsight = ref<{ paperId: string; field: InsightField } | null>(null);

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
    return content.aiFeatures.translation && chineseFields.has(fieldKey(paperId, "abstract"));
  }

  function showChineseTitle(paperId: string): boolean {
    return content.aiFeatures.translation && chineseTitles.has(paperId);
  }

  function setExpandedKeys(keys: string[]): void {
    replaceSet(expandedFields, keys);
  }

  function setChineseKeys(keys: string[]): void {
    replaceSet(chineseFields, keys);
  }

  async function redirectToAiSetup(onReady: () => void): Promise<void> {
    ui.showToast(t("stores.reading.needKey"));
    await router.push({ name: "settings", query: { section: "ai" } });
    await nextTick();
    onReady();
  }

  async function translateAbstract(paperId: string): Promise<void> {
    if (!content.aiFeatures.translation) return;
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
      ui.showToast(t("stores.reading.noAbstract"), true);
      return;
    }
    if (!content.aiConfigured) {
      pendingTranslationPaperId.value = paperId;
      await redirectToAiSetup(() => document.getElementById("ai-api-key-input")?.focus());
      return;
    }
    if (translatingIds.has(paperId)) return;
    translatingIds.add(paperId);
    try {
      const result = await translatePaperApi(paperId, "abstract");
      if (!result.text) throw new Error(t("stores.reading.noTranslation"));
      const fresh = content.paperById(paperId);
      if (fresh) {
        fresh.abstractZh = result.text;
        fresh.translationModel = result.model || "";
        fresh.translatedAt = new Date().toISOString();
      }
      chineseFields.add(key);
      ui.showToast(result.cached ? t("stores.reading.switchedChinese") : t("stores.reading.translated"));
    } catch (error) {
      ui.showToast(t("stores.reading.translateFailed", { error: errorMessage(error) }), true);
    } finally {
      translatingIds.delete(paperId);
    }
  }

  async function translateTitle(paperId: string): Promise<void> {
    if (!content.aiFeatures.translation) return;
    const paper = content.paperById(paperId);
    if (!paper) return;
    if (chineseTitles.has(paperId)) {
      chineseTitles.delete(paperId);
      return;
    }
    if (paper.titleZh) {
      chineseTitles.add(paperId);
      return;
    }
    if (!paper.title.trim()) {
      ui.showToast(t("stores.reading.noTitle"), true);
      return;
    }
    if (!content.aiConfigured) {
      pendingTitleTranslationPaperId.value = paperId;
      await redirectToAiSetup(() => document.getElementById("ai-api-key-input")?.focus());
      return;
    }
    if (translatingTitleIds.has(paperId)) return;
    translatingTitleIds.add(paperId);
    try {
      const result = await translatePaperApi(paperId, "title");
      if (!result.text) throw new Error(t("stores.reading.noTranslation"));
      const fresh = content.paperById(paperId);
      if (fresh) {
        fresh.titleZh = result.text;
        fresh.titleTranslationModel = result.model || "";
        fresh.titleTranslatedAt = new Date().toISOString();
      }
      chineseTitles.add(paperId);
      ui.showToast(result.cached ? t("stores.reading.switchedChinese") : t("stores.reading.translated"));
    } catch (error) {
      ui.showToast(t("stores.reading.translateFailed", { error: errorMessage(error) }), true);
    } finally {
      translatingTitleIds.delete(paperId);
    }
  }

  function isGeneratingInsight(paperId: string, field: InsightField): boolean {
    return generatingInsights.has(fieldKey(paperId, field));
  }

  async function generateInsight(paperId: string, field: InsightField): Promise<void> {
    if (!content.aiFeatures.insights) return;
    const paper = content.paperById(paperId);
    if (!paper || (paper[field] || "").trim()) return;
    const key = fieldKey(paperId, field);
    if (generatingInsights.has(key)) return;
    if (!content.aiConfigured) {
      pendingInsight.value = { paperId, field };
      await redirectToAiSetup(() => document.getElementById("ai-settings-form")?.scrollIntoView({ block: "center" }));
      return;
    }
    generatingInsights.add(key);
    try {
      const result = await generateInsightApi(paperId, field);
      if (!result.text?.trim()) throw new Error(t("stores.reading.noInsight"));
      if (result.localPdf) content.setLocalPdf(paperId, result.localPdf);
      const fresh = content.paperById(paperId);
      if (fresh) {
        const generatedAt = result.generatedAt || new Date().toISOString();
        if (field === "method") {
          fresh.method = result.text;
          fresh.methodGeneratedAt = generatedAt;
        } else {
          fresh.contribution = result.text;
          fresh.contributionGeneratedAt = generatedAt;
        }
        if (result.model) fresh.insightModel = result.model;
      }
      ui.showToast(field === "method" ? t("stores.reading.methodGenerated") : t("stores.reading.contributionGenerated"));
    } catch (error) {
      ui.showToast(t("stores.reading.generateFailed", { error: errorMessage(error) }), true);
    } finally {
      generatingInsights.delete(key);
    }
  }

  return {
    expandedFields, chineseFields, chineseTitles, translatingIds, translatingTitleIds,
    pendingTranslationPaperId, pendingTitleTranslationPaperId, pendingInsight,
    isExpanded, toggleField, toggleAbstract, isLong, showChinese, showChineseTitle,
    setExpandedKeys, setChineseKeys, translateAbstract, translateTitle,
    isGeneratingInsight, generateInsight,
  };
});
