import { errorMessage } from "../domain";
import { defineStore } from "pinia";
import { nextTick, reactive, ref } from "vue";
import { router } from "../router";
import { generateInsightApi } from "../services/insights";
import { translatePaperApi } from "../services/translation";
import type { InsightField } from "../types/api";
import { useContentStore } from "./content";
import { useUiStore } from "./ui";
import { translate as t } from "../i18n";

/** Stable field names shared by card layout, expansion state and translation cache. */
export type CardField = "abstract" | "method" | "contribution";
export const LONG_TEXT_LIMIT = 360;

export const useReadingStore = defineStore("reading", () => {
  const content = useContentStore();
  const ui = useUiStore();

  const expandedFields = reactive(new Set<string>());
  const chineseFields = reactive(new Set<string>());
  const translatingIds = reactive(new Set<string>());
  const generatingInsights = reactive(new Set<string>());
  const pendingTranslationPaperId = ref<string | null>(null);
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

  function setExpandedKeys(keys: string[]): void {
    const next = new Set(keys);
    if (next.size === expandedFields.size && [...next].every((key) => expandedFields.has(key))) return;
    expandedFields.clear();
    for (const key of next) expandedFields.add(key);
  }

  function setChineseKeys(keys: string[]): void {
    const next = new Set(keys);
    if (next.size === chineseFields.size && [...next].every((key) => chineseFields.has(key))) return;
    chineseFields.clear();
    for (const key of next) chineseFields.add(key);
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
      ui.showToast(t("stores.reading.needKey"));
      await router.push({ name: "settings", query: { section: "ai" } });
      await nextTick();
      document.getElementById("ai-api-key-input")?.focus();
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

  function isGeneratingInsight(paperId: string, field: InsightField): boolean {
    return generatingInsights.has(fieldKey(paperId, field));
  }

  async function generateInsight(paperId: string, field: InsightField): Promise<void> {
    if (!content.aiFeatures.insights) return;
    const paper = content.paperById(paperId);
    if (!paper) return;
    if ((paper[field] || "").trim()) return;
    const key = fieldKey(paperId, field);
    if (generatingInsights.has(key)) return;
    if (!content.aiConfigured) {
      pendingInsight.value = { paperId, field };
      ui.showToast(t("stores.reading.needKey"));
      await router.push({ name: "settings", query: { section: "ai" } });
      await nextTick();
      document.getElementById("ai-settings-form")?.scrollIntoView({ block: "center" });
      return;
    }
    generatingInsights.add(key);
    try {
      const result = await generateInsightApi(paperId, field);
      if (!result.text?.trim()) throw new Error(t("stores.reading.noInsight"));
      if (result.localPdf) content.setLocalPdf(paperId, result.localPdf);
      const fresh = content.paperById(paperId);
      if (fresh) {
        if (field === "method") {
          fresh.method = result.text;
          fresh.methodGeneratedAt = result.generatedAt || new Date().toISOString();
        } else {
          fresh.contribution = result.text;
          fresh.contributionGeneratedAt = result.generatedAt || new Date().toISOString();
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
    expandedFields,
    chineseFields,
    translatingIds,
    pendingTranslationPaperId,
    pendingInsight,
    isExpanded,
    toggleField,
    toggleAbstract,
    isLong,
    showChinese,
    setExpandedKeys,
    setChineseKeys,
    translateAbstract,
    isGeneratingInsight,
    generateInsight,
  };
});
