import { afterEach, describe, expect, it, vi } from "vitest";
import { nextTick } from "vue";
import FavoriteTools from "../../src/components/paper/FavoriteTools.vue";
import { useContentStore } from "../../src/stores/content";
import { useFavoritesStore } from "../../src/stores/favorites";
import { usePdfStore } from "../../src/stores/pdf";
import type { BootstrapData, Favorite, Paper } from "../../src/types/api";
import { createTestPinia, mountWithI18n } from "./helpers";
import { translate as t } from "../../src/i18n";

function makePaper(partial: Partial<Paper> = {}): Paper {
  return {
    id: "p1",
    title: "Paper One",
    published: "2024-01-01",
    journal: "Nature",
    doi: "10.1000/test",
    method: "",
    contribution: "",
    dataCode: "",
    links: [],
    tags: [],
    ...partial,
  };
}

function setup(options: {
  paper?: Paper;
  favorite?: Favorite;
  insights?: boolean;
  beforeMount?: (stores: {
    content: ReturnType<typeof useContentStore>;
    favorites: ReturnType<typeof useFavoritesStore>;
    pdf: ReturnType<typeof usePdfStore>;
  }) => void;
} = {}) {
  const pinia = createTestPinia();
  const content = useContentStore();
  const favorites = useFavoritesStore();
  const pdf = usePdfStore();
  if (options.insights === false) {
    content.applyBootstrap({
      aiConfigured: false,
      aiFeatures: { translation: true, insights: false, recommendation: true },
      summary: { favoriteCount: 0 },
      signature: "",
    } as unknown as BootstrapData);
  }
  options.beforeMount?.({ content, favorites, pdf });
  const lookup = vi.spyOn(favorites, "lookupFavoritePdf").mockResolvedValue();
  const copy = vi.spyOn(favorites, "copyAiPrompt").mockResolvedValue();
  const saveNote = vi.spyOn(favorites, "saveFavoriteNote").mockResolvedValue();
  const download = vi.spyOn(pdf, "download").mockResolvedValue();
  const paper = options.paper ?? makePaper();
  const favorite = options.favorite ?? { paperId: paper.id, note: "initial" };
  const wrapper = mountWithI18n(FavoriteTools, {
    props: { paper, favorite },
    global: { plugins: [pinia] },
  });
  return { wrapper, content, favorites, pdf, lookup, copy, saveNote, download };
}

function failedState(overrides: Partial<{
  attempts: number;
  maxAttempts: number;
  autoExhausted: boolean;
  lastError: string | null;
}> = {}) {
  return {
    paperId: "p1",
    attempts: 3,
    maxAttempts: 3,
    autoExhausted: true,
    lastError: "timeout",
    lastAttemptAt: null,
    ...overrides,
  };
}

afterEach(() => {
  vi.restoreAllMocks();
});

describe("FavoriteTools", () => {
  it("renders lookup, copy prompt and note actions and wires clicks", async () => {
    const { wrapper, lookup, copy, saveNote } = setup();
    const row = wrapper.find(".favorite-tool-row");
    expect(row.exists()).toBe(true);

    const lookupBtn = wrapper.find<HTMLButtonElement>("button[data-action='lookup-pdf']");
    expect(lookupBtn.exists()).toBe(true);
    expect(lookupBtn.classes()).toContain("icon-color-search");
    expect(lookupBtn.attributes("data-paper-id")).toBe("p1");
    expect(lookupBtn.attributes("aria-label")).toBe(t("favoriteTools.lookupFind"));
    expect(lookupBtn.attributes("data-tooltip")).toBe(t("favoriteTools.lookupFind"));
    expect(lookupBtn.attributes("disabled")).toBeUndefined();
    lookupBtn.element.click();
    expect(lookup).toHaveBeenCalledWith("p1");

    const copyBtn = wrapper.find<HTMLButtonElement>("button[data-action='copy-ai-prompt']");
    expect(copyBtn.exists()).toBe(true);
    expect(copyBtn.classes()).toContain("icon-color-copy");
    expect(copyBtn.attributes("aria-label")).toBe(t("favoriteTools.copyPrompt"));
    copyBtn.element.click();
    expect(copy).toHaveBeenCalledWith("p1");

    const note = wrapper.find<HTMLTextAreaElement>("textarea.favorite-note");
    expect(note.attributes("id")).toBe("favorite-note-p1");
    expect(note.attributes("data-note-for")).toBe("p1");
    expect(note.attributes("rows")).toBe("3");
    expect(note.attributes("aria-label")).toBe(t("favoriteTools.noteAria"));
    expect(note.attributes("placeholder")).toBe(t("favoriteTools.notePlaceholder"));
    expect(note.element.value).toBe("initial");

    const save = wrapper.find<HTMLButtonElement>("button[data-action='save-note']");
    expect(save.exists()).toBe(true);
    expect(save.classes()).toContain("icon-color-save");
    expect(save.attributes("aria-label")).toBe(t("favoriteTools.saveNote"));
    save.element.click();
    expect(saveNote).toHaveBeenLastCalledWith("p1", "initial");

    await note.setValue("更新后的笔记");
    save.element.click();
    expect(saveNote).toHaveBeenLastCalledWith("p1", "更新后的笔记");
  });

  it("shows download action when paper has pdfUrl and emits pdf download", async () => {
    const { wrapper, download, lookup } = setup({
      paper: makePaper({ pdfUrl: "https://example.test/a.pdf" }),
    });
    expect(wrapper.find("button[data-action='lookup-pdf']").exists()).toBe(false);
    const downloadBtn = wrapper.find<HTMLButtonElement>("button[data-action='download-local-pdf']");
    expect(downloadBtn.exists()).toBe(true);
    expect(downloadBtn.classes()).toContain("icon-color-pdf");
    expect(downloadBtn.attributes("aria-label")).toBe(t("favoriteTools.downloadPdf"));
    expect(downloadBtn.attributes("data-tooltip")).toBe(t("favoriteTools.downloadPdf"));
    downloadBtn.element.click();
    expect(download).toHaveBeenCalledWith("p1");
    expect(lookup).not.toHaveBeenCalled();
  });

  it("shows neither lookup nor download when only oaUrl is available", () => {
    const { wrapper } = setup({
      paper: makePaper({ oaUrl: "https://example.test/oa" }),
    });
    expect(wrapper.find("button[data-action='lookup-pdf']").exists()).toBe(false);
    expect(wrapper.find("button[data-action='download-local-pdf']").exists()).toBe(false);
    expect(wrapper.find("button[data-action='copy-ai-prompt']").exists()).toBe(true);
  });

  it("uses checked and last-error lookup tooltips", () => {
    const checked = setup({
      paper: makePaper({ pdfCheckedAt: "2024-02-01T00:00:00Z" }),
    });
    expect(checked.wrapper.find("button[data-action='lookup-pdf']").attributes("aria-label")).toBe(
      t("favoriteTools.lookupNotFoundChecked"),
    );

    const failed = setup({
      beforeMount({ favorites }) {
        favorites.handlePdfProgressEvent({
          paperId: "p1",
          phase: "cancelled",
          maxAttempts: 3,
          message: "",
          response: null,
          state: failedState({
            attempts: 1,
            autoExhausted: false,
            lastError: "bad gateway",
          }),
        });
      },
    });
    const button = failed.wrapper.find<HTMLButtonElement>("button[data-action='lookup-pdf']");
    expect(button.attributes("aria-label")).toBe(
      t("favoriteTools.lookupPreviousFailed", { reason: "bad gateway" }),
    );
    expect(button.attributes("disabled")).toBeUndefined();
    button.element.click();
    expect(failed.lookup).toHaveBeenCalledWith("p1");
  });

  it("renders disabled spinner while looking up a PDF and uses progress fallback", async () => {
    const { wrapper, favorites, lookup } = setup({
      beforeMount({ favorites: store }) {
        store.pdfLoadingIds.add("p1");
      },
    });
    let button = wrapper.find<HTMLButtonElement>("button[data-action='lookup-pdf']");
    expect(button.exists()).toBe(true);
    expect(button.classes()).toContain("icon-color-pdf");
    expect(button.attributes("disabled")).toBeDefined();
    expect(button.attributes("aria-label")).toBe(t("favoriteTools.fetchingPdf"));
    expect(button.find(".icon-svg").classes()).toContain("is-spinning");
    expect(wrapper.find("button[data-action='copy-ai-prompt']").exists()).toBe(true);

    favorites.pdfProgressById.p1 = "正在查找开放获取 PDF";
    await nextTick();
    button = wrapper.find<HTMLButtonElement>("button[data-action='lookup-pdf']");
    expect(button.attributes("aria-label")).toBe("正在查找开放获取 PDF");
    expect(button.attributes("data-tooltip")).toBe("正在查找开放获取 PDF");
    button.element.click();
    expect(lookup).not.toHaveBeenCalled();
  });

  it("renders disabled spinner while downloading local PDF", () => {
    const { wrapper, pdf, download } = setup({
      beforeMount({ pdf: store }) {
        store.downloadingIds.add("p1");
      },
    });
    const button = wrapper.find<HTMLButtonElement>("button[data-action='download-local-pdf']");
    expect(button.exists()).toBe(true);
    expect(button.attributes("disabled")).toBeDefined();
    expect(button.attributes("aria-label")).toBe(t("favoriteTools.downloadingPdf"));
    expect(button.attributes("data-tooltip")).toBe(t("favoriteTools.downloadingPdf"));
    expect(button.find(".icon-svg").classes()).toContain("is-spinning");
    button.element.click();
    expect(pdf).toBeTruthy();
    expect(download).not.toHaveBeenCalled();
  });

  it("hides pdf actions when a local PDF already exists", () => {
    const { wrapper, content } = setup({
      beforeMount({ content: store }) {
        store.setLocalPdf("p1", {
          paperId: "p1",
          fileName: "paper.pdf",
          sizeBytes: 100,
          status: "ready",
        });
      },
    });
    expect(content.localPdf("p1")).not.toBeNull();
    expect(wrapper.find("button[data-action='lookup-pdf']").exists()).toBe(false);
    expect(wrapper.find("button[data-action='download-local-pdf']").exists()).toBe(false);
    expect(wrapper.find("button[data-action='copy-ai-prompt']").exists()).toBe(true);
  });

  it("shows retry button when auto retrieval is exhausted even if pdfUrl exists", () => {
    const { wrapper, lookup } = setup({
      paper: makePaper({ pdfUrl: "https://example.test/a.pdf" }),
      beforeMount({ favorites }) {
        favorites.handlePdfProgressEvent({
          paperId: "p1",
          phase: "cancelled",
          maxAttempts: 3,
          message: "",
          response: null,
          state: failedState({ attempts: 3, lastError: "timeout" }),
        });
      },
    });
    expect(wrapper.find("button[data-action='download-local-pdf']").exists()).toBe(false);
    const retry = wrapper.find<HTMLButtonElement>("button[data-action='lookup-pdf']");
    expect(retry.exists()).toBe(true);
    expect(retry.attributes("disabled")).toBeUndefined();
    expect(retry.attributes("aria-label")).toBe(
      t("favoriteTools.autoFailedReason", { attempts: 3, reason: "timeout" }),
    );
    retry.element.click();
    expect(lookup).toHaveBeenCalledWith("p1");
  });

  it("falls back to maxAttempts and generic retry tooltip without lastError", () => {
    const { wrapper } = setup({
      beforeMount({ favorites }) {
        favorites.handlePdfProgressEvent({
          paperId: "p1",
          phase: "cancelled",
          maxAttempts: 3,
          message: "",
          response: null,
          state: failedState({ attempts: 0, maxAttempts: 3, lastError: null }),
        });
      },
    });
    const retry = wrapper.find("button[data-action='lookup-pdf']");
    expect(retry.attributes("aria-label")).toBe(t("favoriteTools.autoFailed"));
    expect(retry.attributes("data-tooltip")).toBe(t("favoriteTools.autoFailed"));
    expect(retry.attributes("data-paper-id")).toBe("p1");
  });

  it("hides AI copy prompt and empty tool row when insights are disabled", () => {
    const withLookup = setup({ insights: false });
    expect(withLookup.wrapper.find("button[data-action='copy-ai-prompt']").exists()).toBe(false);
    expect(withLookup.wrapper.find("button[data-action='lookup-pdf']").exists()).toBe(true);
    expect(withLookup.wrapper.find("textarea.favorite-note").exists()).toBe(true);

    const noTools = setup({
      insights: false,
      beforeMount({ content }) {
        content.setLocalPdf("p1", {
          paperId: "p1",
          fileName: "paper.pdf",
          sizeBytes: 100,
          status: "ready",
        });
      },
    });
    expect(noTools.wrapper.find(".favorite-tool-row").exists()).toBe(false);
    expect(noTools.wrapper.find("textarea.favorite-note").exists()).toBe(true);
  });

  it("syncs the note draft when the favorite prop note changes", async () => {
    const { wrapper } = setup({ favorite: { paperId: "p1", note: "旧笔记" } });
    const note = wrapper.find<HTMLTextAreaElement>("textarea.favorite-note");
    expect(note.element.value).toBe("旧笔记");
    await wrapper.setProps({ favorite: { paperId: "p1", note: "新笔记" } });
    await nextTick();
    expect(note.element.value).toBe("新笔记");
    await wrapper.setProps({ favorite: { paperId: "p1", note: "" } });
    await nextTick();
    expect(note.element.value).toBe("");
  });
});
