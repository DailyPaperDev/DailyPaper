import { describe, expect, it } from "vitest";
import {
  ARXIV_CATEGORY_LABELS,
  ARXIV_GROUP_LABELS,
  BIORXIV_CATEGORY_LABELS,
  categoryGroupLabel,
  categoryLabel,
  categorySearchText,
} from "../../../src/domain/collectorCategories";

describe("collector category labels", () => {
  it("provides readable Chinese and English labels for all 155 arXiv categories", () => {
    expect(Object.keys(ARXIV_CATEGORY_LABELS)).toHaveLength(155);
    expect(Object.keys(ARXIV_GROUP_LABELS)).toHaveLength(8);
    for (const [id, label] of Object.entries(ARXIV_CATEGORY_LABELS)) {
      expect(label.zh.trim(), id).not.toBe("");
      expect(label.en.trim(), id).not.toBe("");
      expect(label.zh, id).not.toBe(id);
    }
    expect(ARXIV_CATEGORY_LABELS["cs.LG"]).toEqual({ zh: "机器学习", en: "Machine Learning" });
    expect(ARXIV_CATEGORY_LABELS["physics.flu-dyn"]).toEqual({ zh: "流体力学", en: "Fluid Dynamics" });
    expect(ARXIV_CATEGORY_LABELS["q-bio.GN"]).toEqual({ zh: "基因组学", en: "Genomics" });
  });

  it("provides localized bioRxiv subject labels and fallback behavior", () => {
    expect(Object.keys(BIORXIV_CATEGORY_LABELS)).toHaveLength(27);
    expect(categoryLabel("biorxiv", "Bioinformatics", "zh-CN")).toBe("生物信息学");
    expect(categoryLabel("biorxiv", "Bioinformatics", "en-US")).toBe("Bioinformatics");
    expect(categoryLabel("biorxiv", "Custom Subject", "zh-CN")).toBe("Custom Subject");
    expect(categoryGroupLabel("arxiv", "cs", "zh-CN")).toBe("计算机科学");
    expect(categoryGroupLabel("arxiv", "cs", "en-US")).toBe("Computer Science");
    expect(categoryGroupLabel("arxiv", "custom", "zh-CN")).toBe("custom");
    expect(categoryGroupLabel("biorxiv", "all", "zh-CN")).toBe("全部学科");
  });

  it("builds search text from the raw ID and both localized labels", () => {
    const text = categorySearchText("arxiv", "cs.LG");
    expect(text).toContain("cs.lg");
    expect(text).toContain("机器学习");
    expect(text).toContain("machine learning");
  });
});
