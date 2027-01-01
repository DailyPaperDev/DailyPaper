import { flushPromises } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const hoisted = vi.hoisted(() => ({
  translatePaper: null as any,
  generateInsight: null as any,
  push: null as any,
}));

vi.mock("../../../src/services/translation", () => ({
  translatePaperApi: (...args: unknown[]) => hoisted.translatePaper(...args),
}));

vi.mock("../../../src/services/insights", () => ({
  generateInsightApi: (...args: unknown[]) => hoisted.generateInsight(...args),
}));

vi.mock("../../../src/router", () => ({
  router: { push: (...args: unknown[]) => hoisted.push(...args) },
}));

import { translate as t } from "../../../src/i18n";
import { useContentStore } from "../../../src/stores/content";
import { useReadingStore } from "../../../src/stores/reading";
import { useUiStore } from "../../../src/stores/ui";
import { deferred, makeBootstrap, makeLocalPdf, makePaper } from "../helpers";

function setup(options: { aiConfigured?: boolean; translation?: boolean; insights?: boolean } = {}) {
  const content = useContentStore();
  content.applyBootstrap(makeBootstrap({
    aiConfigured: options.aiConfigured ?? true,
    aiFeatures: {
      translation: options.translation ?? true,
      insights: options.insights ?? true,
      recommendation: true,
      agentFollowUps: true,
      agentMemory: true,
      agentAutoCompact: true,
    },
  }));
  content.rememberPaper(makePaper({ id: "p1", title: "Paper 1", abstract: "Abstract one", method: "", contribution: "" }));
  content.rememberPaper(makePaper({ id: "p2", title: "Paper 2", abstract: "Abstract two", method: "", contribution: "" }));
  content.rememberPaper(makePaper({ id: "p3", title: "Paper 3", abstract: "Abstract three", method: "Existing method", contribution: "Existing contribution" }));
  content.rememberPaper(makePaper({ id: "p4", title: "Paper 4", abstract: "Abstract four", abstractZh: "已有译文", method: "", contribution: "" }));
  content.rememberPaper(makePaper({ id: "p5", title: "Paper 5", abstract: "", method: "", contribution: "" }));
  const reading = useReadingStore();
  const ui = useUiStore();
  return { content, reading, ui };
}

beforeEach(() => {
  window.localStorage.clear();
  setActivePinia(createPinia());
  hoisted.translatePaper = vi.fn();
  hoisted.generateInsight = vi.fn();
  hoisted.push = vi.fn().mockResolvedValue(undefined);
});

afterEach(() => {
  vi.restoreAllMocks();
});

describe("useReadingStore expansion helpers", () => {
  it("toggles expanded fields and abstracts", () => {
    const { reading } = setup();
    expect(reading.isExpanded("p1", "abstract")).toBe(false);

    reading.toggleAbstract("p1");
    expect(reading.isExpanded("p1", "abstract")).toBe(true);
    expect(reading.expandedFields.has("p1::abstract")).toBe(true);

    reading.toggleField("p1", "abstract");
    expect(reading.isExpanded("p1", "abstract")).toBe(false);
    reading.toggleField("p1", "method");
    expect(reading.isExpanded("p1", "method")).toBe(true);
  });

  it("replaces expanded and Chinese key sets", () => {
    const { reading } = setup();
    reading.setExpandedKeys(["p1::abstract", "p2::method"]);
    expect([...reading.expandedFields]).toEqual(["p1::abstract", "p2::method"]);
    reading.setExpandedKeys(["p3::abstract"]);
    expect([...reading.expandedFields]).toEqual(["p3::abstract"]);

    reading.setChineseKeys(["p1::abstract"]);
    expect(reading.showChinese("p1")).toBe(true);
    reading.setChineseKeys(["p1::abstract"]);
    expect([...reading.chineseFields]).toEqual(["p1::abstract"]);
  });

  it("detects long text boundaries", () => {
    const { reading } = setup();
    expect(reading.isLong(null)).toBe(false);
    expect(reading.isLong(undefined)).toBe(false);
    expect(reading.isLong("a".repeat(360))).toBe(false);
    expect(reading.isLong("a".repeat(361))).toBe(true);
  });

  it("gates Chinese display on the translation feature flag", () => {
    const { reading, content } = setup();
    reading.setChineseKeys(["p1::abstract"]);
    expect(reading.showChinese("p1")).toBe(true);
    expect(reading.showChinese("p2")).toBe(false);

    content.setAiFeatures({ translation: false });
    expect(reading.showChinese("p1")).toBe(false);
  });
});

describe("useReadingStore translateAbstract", () => {
  it("does nothing when translation is disabled or the paper is missing", async () => {
    const { reading, content } = setup({ translation: false });
    await reading.translateAbstract("p1");
    expect(hoisted.translatePaper).not.toHaveBeenCalled();
    expect(reading.chineseFields.size).toBe(0);

    content.setAiFeatures({ translation: true });
    await reading.translateAbstract("missing");
    expect(hoisted.translatePaper).not.toHaveBeenCalled();
  });

  it("toggles off an already translated field", async () => {
    const { reading } = setup();
    reading.setChineseKeys(["p1::abstract"]);
    await reading.translateAbstract("p1");
    expect(reading.showChinese("p1")).toBe(false);
    expect(hoisted.translatePaper).not.toHaveBeenCalled();
  });

  it("reveals an existing cached translation without calling the backend", async () => {
    const { reading } = setup();
    await reading.translateAbstract("p4");
    expect(reading.showChinese("p4")).toBe(true);
    expect(hoisted.translatePaper).not.toHaveBeenCalled();
  });

  it("shows an error when the paper has no abstract", async () => {
    const { reading, ui } = setup();
    await reading.translateAbstract("p5");
    expect(hoisted.translatePaper).not.toHaveBeenCalled();
    expect(ui.toast).toMatchObject({
      visible: true,
      isError: true,
      message: t("stores.reading.noAbstract"),
    });
  });

  it("redirects to AI settings when no provider is configured", async () => {
    const { reading, ui } = setup({ aiConfigured: false });
    const input = document.createElement("input");
    input.id = "ai-api-key-input";
    const focus = vi.spyOn(input, "focus").mockImplementation(() => undefined);
    document.body.appendChild(input);

    await reading.translateAbstract("p1");
    expect(hoisted.translatePaper).not.toHaveBeenCalled();
    expect(hoisted.push).toHaveBeenCalledWith({ name: "settings", query: { section: "ai" } });
    expect(reading.pendingTranslationPaperId).toBe("p1");
    expect(focus).toHaveBeenCalled();
    expect(ui.toast).toMatchObject({
      visible: true,
      isError: false,
      message: t("stores.reading.needKey"),
    });
  });

  it("translates an abstract, updates the paper cache and shows a toast", async () => {
    const { reading, ui, content } = setup();
    hoisted.translatePaper.mockResolvedValue({
      ok: true,
      paperId: "p1",
      field: "abstract",
      text: "译文一",
      cached: false,
      model: "gpt-test",
    });

    const promise = reading.translateAbstract("p1");
    expect(reading.translatingIds.has("p1")).toBe(true);
    await promise;

    expect(hoisted.translatePaper).toHaveBeenCalledWith("p1", "abstract");
    expect(reading.showChinese("p1")).toBe(true);
    expect(reading.translatingIds.has("p1")).toBe(false);
    expect(content.paperById("p1")).toMatchObject({
      abstractZh: "译文一",
      translationModel: "gpt-test",
    });
    expect(content.paperById("p1")?.translatedAt).toBeTruthy();
    expect(ui.toast).toMatchObject({
      visible: true,
      isError: false,
      message: t("stores.reading.translated"),
    });
  });

  it("uses the cached translation toast when the backend reports a cache hit", async () => {
    const { reading, ui } = setup();
    hoisted.translatePaper.mockResolvedValue({
      ok: true,
      paperId: "p2",
      field: "abstract",
      text: "缓存译文",
      cached: true,
      model: "",
    });
    await reading.translateAbstract("p2");
    expect(reading.showChinese("p2")).toBe(true);
    expect(ui.toast).toMatchObject({
      isError: false,
      message: t("stores.reading.switchedChinese"),
    });
  });

  it("ignores duplicate requests while a translation is in flight", async () => {
    const { reading } = setup();
    const pending = deferred<Record<string, unknown>>();
    hoisted.translatePaper.mockReturnValue(pending.promise);

    const first = reading.translateAbstract("p1");
    const second = reading.translateAbstract("p1");
    expect(reading.translatingIds.has("p1")).toBe(true);
    await second;
    expect(hoisted.translatePaper).toHaveBeenCalledTimes(1);

    pending.resolve({ ok: true, paperId: "p1", text: "done", cached: false, model: "m" });
    await first;
    expect(reading.showChinese("p1")).toBe(true);
  });

  it("reports empty translations as errors and clears loading state", async () => {
    const { reading, ui } = setup();
    hoisted.translatePaper.mockResolvedValue({
      ok: true,
      paperId: "p1",
      text: "",
      cached: false,
      model: "m",
    });
    await reading.translateAbstract("p1");
    expect(reading.showChinese("p1")).toBe(false);
    expect(reading.translatingIds.has("p1")).toBe(false);
    expect(ui.toast).toMatchObject({ visible: true, isError: true });
    expect(ui.toast.message).toContain(t("stores.reading.noTranslation"));
  });

  it("reports translation request failures", async () => {
    const { reading, ui } = setup();
    hoisted.translatePaper.mockRejectedValue(new Error("network down"));
    await reading.translateAbstract("p1");
    expect(reading.showChinese("p1")).toBe(false);
    expect(reading.translatingIds.has("p1")).toBe(false);
    expect(ui.toast.message).toBe(t("stores.reading.translateFailed", { error: "network down" }));
    expect(ui.toast.isError).toBe(true);
  });
});

describe("useReadingStore translateTitle", () => {
  it("translates a title and caches it independently from the abstract", async () => {
    const { reading, content, ui } = setup();
    hoisted.translatePaper.mockResolvedValue({
      ok: true,
      paperId: "p1",
      field: "title",
      text: "论文一",
      cached: false,
      model: "m-title",
    });
    await reading.translateTitle("p1");
    expect(hoisted.translatePaper).toHaveBeenCalledWith("p1", "title");
    expect(reading.showChineseTitle("p1")).toBe(true);
    expect(reading.showChinese("p1")).toBe(false);
    expect(reading.translatingTitleIds.has("p1")).toBe(false);
    expect(content.paperById("p1")).toMatchObject({
      titleZh: "论文一",
      titleTranslationModel: "m-title",
    });
    expect(content.paperById("p1")?.titleTranslatedAt).toBeTruthy();
    expect(ui.toast).toMatchObject({
      visible: true,
      isError: false,
      message: t("stores.reading.translated"),
    });
    await reading.translateTitle("p1");
    expect(reading.showChineseTitle("p1")).toBe(false);
    expect(hoisted.translatePaper).toHaveBeenCalledTimes(1);
  });

  it("reveals an existing cached title without calling the backend", async () => {
    const { reading, content } = setup();
    content.rememberPaper(makePaper({ id: "p6", title: "Paper 6", titleZh: "已有标题" }));
    await reading.translateTitle("p6");
    expect(reading.showChineseTitle("p6")).toBe(true);
    expect(hoisted.translatePaper).not.toHaveBeenCalled();
  });

  it("redirects to AI settings and remembers a pending title when no provider is configured", async () => {
    const { reading, ui } = setup({ aiConfigured: false });
    const input = document.createElement("input");
    input.id = "ai-api-key-input";
    document.body.appendChild(input);
    const focus = vi.spyOn(input, "focus").mockImplementation(() => undefined);
    await reading.translateTitle("p1");
    expect(hoisted.translatePaper).not.toHaveBeenCalled();
    expect(hoisted.push).toHaveBeenCalledWith({ name: "settings", query: { section: "ai" } });
    expect(reading.pendingTitleTranslationPaperId).toBe("p1");
    expect(focus).toHaveBeenCalled();
    expect(ui.toast).toMatchObject({
      visible: true,
      isError: false,
      message: t("stores.reading.needKey"),
    });
    input.remove();
  });

  it("reports empty titles rather than calling the backend", async () => {
    const { reading, content, ui } = setup();
    content.rememberPaper(makePaper({ id: "p7", title: "   " }));
    await reading.translateTitle("p7");
    expect(hoisted.translatePaper).not.toHaveBeenCalled();
    expect(ui.toast).toMatchObject({
      visible: true,
      isError: true,
      message: t("stores.reading.noTitle"),
    });
  });

  it("gates Chinese title display on the translation feature flag", async () => {
    const { reading, content } = setup();
    content.rememberPaper(makePaper({ id: "p6", title: "Paper 6", titleZh: "已有标题" }));
    await reading.translateTitle("p6");
    expect(reading.showChineseTitle("p6")).toBe(true);
    content.setAiFeatures({ translation: false });
    expect(reading.showChineseTitle("p6")).toBe(false);
  });
});

describe("useReadingStore generateInsight", () => {
  it("does nothing when insights are disabled, the paper is missing or the field already has content", async () => {
    const { reading, content } = setup({ insights: false });
    await reading.generateInsight("p1", "method");
    expect(hoisted.generateInsight).not.toHaveBeenCalled();

    content.setAiFeatures({ insights: true });
    await reading.generateInsight("missing", "method");
    expect(hoisted.generateInsight).not.toHaveBeenCalled();

    await reading.generateInsight("p3", "method");
    await reading.generateInsight("p3", "contribution");
    expect(hoisted.generateInsight).not.toHaveBeenCalled();
  });

  it("redirects to AI settings when no provider is configured", async () => {
    const { reading, ui } = setup({ aiConfigured: false });
    const form = document.createElement("div");
    form.id = "ai-settings-form";
    const scrollIntoView = vi.fn();
    form.scrollIntoView = scrollIntoView;
    document.body.appendChild(form);

    await reading.generateInsight("p1", "method");
    expect(hoisted.generateInsight).not.toHaveBeenCalled();
    expect(hoisted.push).toHaveBeenCalledWith({ name: "settings", query: { section: "ai" } });
    expect(reading.pendingInsight).toEqual({ paperId: "p1", field: "method" });
    expect(scrollIntoView).toHaveBeenCalledWith({ block: "center" });
    expect(ui.toast).toMatchObject({
      visible: true,
      isError: false,
      message: t("stores.reading.needKey"),
    });
  });

  it("generates a method insight and updates the paper cache and local PDF", async () => {
    const { reading, ui, content } = setup();
    hoisted.generateInsight.mockResolvedValue({
      ok: true,
      paperId: "p1",
      field: "method",
      text: "核心方法解读",
      cached: false,
      model: "insight-model",
      generatedAt: "2026-03-01T10:00:00Z",
      localPdf: makeLocalPdf({ paperId: "p1", fileName: "p1.pdf" }),
    });

    const promise = reading.generateInsight("p1", "method");
    expect(reading.isGeneratingInsight("p1", "method")).toBe(true);
    await promise;

    expect(hoisted.generateInsight).toHaveBeenCalledWith("p1", "method");
    expect(reading.isGeneratingInsight("p1", "method")).toBe(false);
    expect(content.paperById("p1")).toMatchObject({
      method: "核心方法解读",
      methodGeneratedAt: "2026-03-01T10:00:00Z",
      insightModel: "insight-model",
    });
    expect(content.localPdf("p1")?.fileName).toBe("p1.pdf");
    expect(ui.toast).toMatchObject({
      isError: false,
      message: t("stores.reading.methodGenerated"),
    });
  });

  it("generates a contribution insight with a fallback timestamp", async () => {
    const { reading, ui, content } = setup();
    hoisted.generateInsight.mockResolvedValue({
      ok: true,
      paperId: "p2",
      field: "contribution",
      text: "贡献解读",
      cached: false,
      model: "",
    });
    await reading.generateInsight("p2", "contribution");
    expect(content.paperById("p2")?.contribution).toBe("贡献解读");
    expect(content.paperById("p2")?.contributionGeneratedAt).toBeTruthy();
    expect(content.paperById("p2")?.insightModel).toBeUndefined();
    expect(ui.toast.message).toBe(t("stores.reading.contributionGenerated"));
  });

  it("ignores duplicate generation requests while a request is in flight", async () => {
    const { reading } = setup();
    const pending = deferred<Record<string, unknown>>();
    hoisted.generateInsight.mockReturnValue(pending.promise);

    const first = reading.generateInsight("p1", "method");
    const second = reading.generateInsight("p1", "method");
    expect(reading.isGeneratingInsight("p1", "method")).toBe(true);
    await second;
    expect(hoisted.generateInsight).toHaveBeenCalledTimes(1);

    pending.resolve({ ok: true, paperId: "p1", field: "method", text: "done", cached: false, model: "m" });
    await first;
    expect(reading.isGeneratingInsight("p1", "method")).toBe(false);
    expect(useContentStore().paperById("p1")?.method).toBe("done");
  });

  it("reports empty insights and request failures", async () => {
    const { reading, ui, content } = setup();
    hoisted.generateInsight.mockResolvedValueOnce({
      ok: true,
      paperId: "p1",
      field: "method",
      text: "   ",
      cached: false,
      model: "m",
    });
    await reading.generateInsight("p1", "method");
    expect(reading.isGeneratingInsight("p1", "method")).toBe(false);
    expect(content.paperById("p1")?.method).toBe("");
    expect(ui.toast).toMatchObject({ isError: true, visible: true });
    expect(ui.toast.message).toContain(t("stores.reading.noInsight"));

    hoisted.generateInsight.mockRejectedValueOnce(new Error("timeout"));
    await reading.generateInsight("p1", "contribution");
    expect(reading.isGeneratingInsight("p1", "contribution")).toBe(false);
    expect(ui.toast.message).toBe(t("stores.reading.generateFailed", { error: "timeout" }));
    expect(ui.toast.isError).toBe(true);
    await flushPromises();
  });
});
