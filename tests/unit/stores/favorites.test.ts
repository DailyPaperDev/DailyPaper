import { flushPromises } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const hoisted = vi.hoisted(() => ({
  setFavorite: null as any,
  saveNote: null as any,
  lookupPdf: null as any,
  resumePdfs: null as any,
  fetchPage: null as any,
  exportMarkdown: null as any,
}));

vi.mock("../../../src/services/favorites", () => ({
  setFavoriteApi: (...args: unknown[]) => hoisted.setFavorite(...args),
  saveFavoriteNoteApi: (...args: unknown[]) => hoisted.saveNote(...args),
  lookupFavoritePdfApi: (...args: unknown[]) => hoisted.lookupPdf(...args),
  resumeFavoritePdfDownloadsApi: (...args: unknown[]) => hoisted.resumePdfs(...args),
  fetchFavoritesPageApi: (...args: unknown[]) => hoisted.fetchPage(...args),
  exportFavoritesMarkdownApi: (...args: unknown[]) => hoisted.exportMarkdown(...args),
}));

import { buildAiPrompt } from "../../../src/domain";
import { translate as t } from "../../../src/i18n";
import { useContentStore } from "../../../src/stores/content";
import { useFavoritesStore } from "../../../src/stores/favorites";
import { useUiStore } from "../../../src/stores/ui";
import type { FavoritePdfProgress, FavoritePdfResponse } from "../../../src/types/api";
import {
  deferred,
  makeBootstrap,
  makeFavoriteMutation,
  makeFavoritePdfResponse,
  makeFavoritesPageResponse,
  makeLocalPdf,
  makePaper,
} from "../helpers";

function setup() {
  const content = useContentStore();
  content.applyBootstrap(makeBootstrap({
    summary: { paperCount: 10, favoriteCount: 2, latestRun: null },
    aiFeatures: {
      translation: true,
      insights: true,
      recommendation: true,
      agentFollowUps: true,
      agentMemory: true,
      agentAutoCompact: true,
    },
  }));
  const ui = useUiStore();
  const favorites = useFavoritesStore();
  return { content, ui, favorites };
}

function progress(overrides: Partial<FavoritePdfProgress> = {}): FavoritePdfProgress {
  return {
    paperId: "p1",
    phase: "attempting",
    maxAttempts: 3,
    message: "",
    response: null,
    state: {
      paperId: "p1",
      attempts: 1,
      maxAttempts: 3,
      autoExhausted: false,
      lastError: null,
      lastAttemptAt: null,
    },
    ...overrides,
  };
}

beforeEach(() => {
  window.localStorage.clear();
  setActivePinia(createPinia());
  hoisted.setFavorite = vi.fn();
  hoisted.saveNote = vi.fn();
  hoisted.lookupPdf = vi.fn();
  hoisted.resumePdfs = vi.fn().mockResolvedValue({ ok: true, started: 0 });
  hoisted.fetchPage = vi.fn().mockResolvedValue(makeFavoritesPageResponse());
  hoisted.exportMarkdown = vi.fn();
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe("useFavoritesStore paging and hidden filtering", () => {
  it("loads pages with current hidden flag and applies totals and visible papers", async () => {
    const items = [
      makePaper({ id: "p1", title: "Hidden" }),
      makePaper({ id: "p2", title: "Visible" }),
    ];
    hoisted.fetchPage.mockResolvedValueOnce(makeFavoritesPageResponse(items, {
      ratings: { p1: 1, p2: 4 },
      totalFavorites: 7,
      hiddenCount: 2,
      page: 2,
      total: 7,
      totalPages: 2,
    }));
    const { favorites, content, ui } = setup();
    ui.showHidden = true;

    await favorites.applyRouteState(2);
    expect(hoisted.fetchPage).toHaveBeenCalledWith({ page: 2, pageSize: 10, showHidden: true });
    expect(favorites.totalFavorites).toBe(7);
    expect(favorites.hiddenCount).toBe(2);
    expect(favorites.total).toBe(7);
    expect(favorites.totalPages).toBe(2);
    expect(favorites.page).toBe(2);
    expect(favorites.loaded).toBe(true);
    expect(favorites.hasPrev).toBe(true);
    expect(favorites.hasNext).toBe(false);
    expect(content.favoriteCount).toBe(7);
    expect(content.ratingOf("p1")).toBe(1);
    expect(content.ratingOf("p2")).toBe(4);

    ui.showHidden = false;
    expect(favorites.visiblePapers.map((paper) => paper.id)).toEqual(["p2"]);
    ui.showHidden = true;
    expect(favorites.visiblePapers.map((paper) => paper.id)).toEqual(["p1", "p2"]);
  });

  it("clamps route page numbers and reports fetch errors", async () => {
    const { favorites } = setup();
    hoisted.fetchPage.mockRejectedValueOnce(new Error("favorites offline"));
    await favorites.applyRouteState(0);
    expect(hoisted.fetchPage).toHaveBeenCalledWith(expect.objectContaining({ page: 1 }));
    expect(favorites.error).toBe("favorites offline");
    expect(favorites.loaded).toBe(false);

    hoisted.fetchPage.mockResolvedValueOnce(makeFavoritesPageResponse());
    await favorites.applyRouteState(3);
    expect(favorites.error).toBe("");
    expect(favorites.page).toBe(1);
  });

  it("applies and clears PDF attempt states for items in the page", async () => {
    const { favorites } = setup();
    hoisted.fetchPage.mockResolvedValueOnce(makeFavoritesPageResponse([
      makePaper({ id: "p1" }),
      makePaper({ id: "p2" }),
    ], {
      pdfStates: {
        p1: {
          paperId: "p1",
          attempts: 2,
          maxAttempts: 3,
          autoExhausted: false,
          lastError: "timeout",
          lastAttemptAt: "2026-01-01",
        },
        p2: {
          paperId: "p2",
          attempts: 0,
          maxAttempts: 3,
          autoExhausted: false,
          lastError: null,
        },
      },
    }));
    await favorites.applyRouteState(1);
    expect(favorites.pdfStateOf("p1")).toMatchObject({ attempts: 2, lastError: "timeout" });
    expect(favorites.pdfStateOf("p2")).toMatchObject({ attempts: 0, lastError: null });

    hoisted.fetchPage.mockResolvedValueOnce(makeFavoritesPageResponse([makePaper({ id: "p1" })], {
      pdfStates: {},
    }));
    await favorites.applyRouteState(1);
    expect(favorites.pdfStateOf("p1")).toMatchObject({ attempts: 0, lastError: null });
  });

  it("updates local totals when an item is hidden", async () => {
    const { favorites, content } = setup();
    hoisted.fetchPage.mockResolvedValueOnce(makeFavoritesPageResponse([makePaper({ id: "p1" })], {
      ratings: { p1: 1 },
      total: 11,
      totalPages: 2,
      totalFavorites: 10,
      hiddenCount: 1,
    }));
    await favorites.applyRouteState(1);
    expect(favorites.total).toBe(11);
    expect(favorites.totalPages).toBe(2);

    favorites.markHiddenLocally();
    expect(favorites.total).toBe(10);
    expect(favorites.hiddenCount).toBe(2);
    expect(favorites.totalPages).toBe(1);
    expect(content.favoriteCount).toBe(10);
  });

  it("reloads only after a successful load", async () => {
    const { favorites } = setup();
    await favorites.reload();
    expect(hoisted.fetchPage).not.toHaveBeenCalled();

    await favorites.applyRouteState(1);
    expect(hoisted.fetchPage).toHaveBeenCalledTimes(1);
    await favorites.reload();
    expect(hoisted.fetchPage).toHaveBeenCalledTimes(2);
  });
});

describe("useFavoritesStore toggleFavorite", () => {
  it("favorites a paper, updates counts, starts PDF loading and reloads visible pages", async () => {
    const { favorites, content, ui } = setup();
    ui.currentPage = "favorites";
    hoisted.fetchPage.mockResolvedValueOnce(makeFavoritesPageResponse([makePaper({ id: "p2" })], {
      totalFavorites: 2,
    }));
    await favorites.applyRouteState(1);
    const initialFetches = hoisted.fetchPage.mock.calls.length;
    hoisted.fetchPage.mockResolvedValueOnce(makeFavoritesPageResponse(
      [makePaper({ id: "p1" }), makePaper({ id: "p2" })],
      {
        totalFavorites: 3,
        favorites: [{ paperId: "p1", note: "saved" }],
      },
    ));

    hoisted.setFavorite.mockResolvedValueOnce(makeFavoriteMutation({
      favorite: true,
      favoriteRecord: { paperId: "p1", note: "saved" },
      pdfAutoStarted: true,
    }));
    await favorites.toggleFavorite("p1", true);

    expect(hoisted.setFavorite).toHaveBeenCalledWith("p1", true);
    expect(content.favoriteRecord("p1")).toEqual({ paperId: "p1", note: "saved" });
    expect(content.favoriteCount).toBe(3);
    expect(favorites.pdfLoadingIds.has("p1")).toBe(true);
    expect(favorites.pdfStateOf("p1").attempts).toBe(0);
    expect(hoisted.fetchPage.mock.calls.length).toBe(initialFetches + 1);
    expect(ui.toast).toMatchObject({ isError: false, message: t("favorites.marked") });
  });

  it("unfavorites a paper and clears loading, progress and PDF state", async () => {
    const { favorites, content } = setup();
    content.rememberPaper(makePaper({ id: "p1" }));
    content.applyFavoriteMutation({
      ok: true,
      paperId: "p1",
      favorite: true,
      favoriteRecord: { paperId: "p1", note: "old" },
    });
    favorites.handlePdfProgressEvent(progress({ phase: "attempting", message: "Downloading" }));
    expect(favorites.pdfLoadingIds.has("p1")).toBe(true);
    expect(favorites.pdfStateOf("p1").attempts).toBe(1);

    hoisted.setFavorite.mockResolvedValueOnce(makeFavoriteMutation({
      favorite: false,
      favoriteRecord: null,
      pdfAutoStarted: false,
    }));
    await favorites.toggleFavorite("p1", false);

    expect(content.favoriteRecord("p1")).toBeNull();
    expect(content.favoriteCount).toBe(1);
    expect(favorites.pdfLoadingIds.has("p1")).toBe(false);
    expect(favorites.pdfProgressById.p1).toBeUndefined();
    expect(favorites.pdfStateOf("p1").attempts).toBe(0);
  });

  it("ignores concurrent toggles and reports failures", async () => {
    const { favorites, ui } = setup();
    const pending = deferred<ReturnType<typeof makeFavoriteMutation>>();
    hoisted.setFavorite.mockReturnValueOnce(pending.promise);

    const first = favorites.toggleFavorite("p1", true);
    const second = favorites.toggleFavorite("p1", true);
    await second;
    expect(hoisted.setFavorite).toHaveBeenCalledTimes(1);

    pending.resolve(makeFavoriteMutation({ favorite: true }));
    await first;
    expect(hoisted.setFavorite).toHaveBeenCalledTimes(1);

    hoisted.setFavorite.mockRejectedValueOnce(new Error("write failed"));
    await favorites.toggleFavorite("p1", false);
    expect(ui.toast).toMatchObject({
      visible: true,
      isError: true,
      message: t("favorites.toggleFailed", { error: "write failed" }),
    });
  });

  it("does not change the favorite count when the state was already in sync", async () => {
    const { favorites, content } = setup();
    hoisted.setFavorite.mockResolvedValueOnce(makeFavoriteMutation({
      favorite: false,
      favoriteRecord: null,
    }));
    await favorites.toggleFavorite("p1", false);
    expect(content.favoriteCount).toBe(2);
  });
});

describe("useFavoritesStore saveFavoriteNote", () => {
  it("saves notes and reports errors", async () => {
    const { favorites, content, ui } = setup();
    hoisted.saveNote.mockResolvedValueOnce(makeFavoriteMutation({
      favoriteRecord: { paperId: "p1", note: "updated note" },
    }));
    await favorites.saveFavoriteNote("p1", "updated note");
    expect(hoisted.saveNote).toHaveBeenCalledWith("p1", "updated note");
    expect(content.favoriteRecord("p1")?.note).toBe("updated note");
    expect(ui.toast).toMatchObject({ isError: false, message: t("favorites.noteSaved") });

    hoisted.saveNote.mockRejectedValueOnce(new Error("disk full"));
    await favorites.saveFavoriteNote("p1", "next");
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("favorites.noteSaveFailed", { error: "disk full" }),
    });
  });
});

describe("useFavoritesStore lookupFavoritePdf", () => {
  it("downloads a PDF, updates the cache and shows success", async () => {
    const response = makeFavoritePdfResponse({
      localPdf: makeLocalPdf({ paperId: "p1", fileName: "fresh.pdf" }),
      attempts: 2,
    });
    hoisted.lookupPdf.mockResolvedValueOnce(response);
    const { favorites, content, ui } = setup();
    content.rememberPaper(makePaper({ id: "p1" }));

    const promise = favorites.lookupFavoritePdf("p1");
    expect(favorites.pdfLoadingIds.has("p1")).toBe(true);
    expect(favorites.pdfProgressById.p1).toBe(t("favorites.retryingPdf"));
    await promise;

    expect(favorites.pdfLoadingIds.has("p1")).toBe(false);
    expect(favorites.pdfProgressById.p1).toBeUndefined();
    expect(content.localPdf("p1")?.fileName).toBe("fresh.pdf");
    expect(content.paperById("p1")?.pdfUrl).toBe("https://example.org/paper.pdf");
    expect(favorites.pdfStateOf("p1").attempts).toBe(2);
    expect(ui.toast).toMatchObject({ isError: false, message: t("favorites.pdfDownloaded") });
  });

  it("reports lookup failures, errors and missing open access", async () => {
    const { favorites, ui } = setup();

    hoisted.lookupPdf.mockResolvedValueOnce(makeFavoritePdfResponse({
      localPdf: null,
      downloadError: "rate limited",
      attempts: 1,
      lastError: "rate limited",
    }));
    await favorites.lookupFavoritePdf("p1");
    expect(favorites.pdfStateOf("p1").lastError).toBe("rate limited");
    expect(ui.toast).toMatchObject({ isError: true, message: "rate limited" });

    hoisted.lookupPdf.mockResolvedValueOnce(makeFavoritePdfResponse({
      localPdf: null,
      downloadError: null,
      message: "",
      attempts: 1,
    }));
    await favorites.lookupFavoritePdf("p1");
    expect(ui.toast).toMatchObject({ isError: true, message: t("favorites.oaNotFound") });

    hoisted.lookupPdf.mockRejectedValueOnce(new Error("network"));
    await favorites.lookupFavoritePdf("p1");
    expect(favorites.pdfLoadingIds.has("p1")).toBe(false);
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("favorites.pdfLookupFailed", { error: "network" }),
    });
  });

  it("ignores duplicate lookups while one is in flight", async () => {
    const pending = deferred<FavoritePdfResponse>();
    hoisted.lookupPdf.mockReturnValueOnce(pending.promise);
    const { favorites } = setup();

    const first = favorites.lookupFavoritePdf("p1");
    await favorites.lookupFavoritePdf("p1");
    expect(hoisted.lookupPdf).toHaveBeenCalledTimes(1);
    expect(favorites.pdfLoadingIds.has("p1")).toBe(true);

    pending.resolve(makeFavoritePdfResponse());
    await first;
    expect(favorites.pdfLoadingIds.has("p1")).toBe(false);
  });
});

describe("useFavoritesStore PDF progress events", () => {
  it("ignores invalid progress payloads", () => {
    const { favorites } = setup();
    favorites.handlePdfProgressEvent({ paperId: "" } as FavoritePdfProgress);
    favorites.handlePdfProgressEvent(null as unknown as FavoritePdfProgress);
    expect(favorites.pdfLoadingIds.size).toBe(0);
  });

  it("tracks attempting and retrying phases with state and messages", () => {
    const { favorites } = setup();
    favorites.handlePdfProgressEvent(progress({
      phase: "attempting",
      message: "Downloading PDF (1/3)",
      state: {
        paperId: "p1",
        attempts: 1,
        maxAttempts: 3,
        autoExhausted: false,
        lastError: null,
      },
    }));
    expect(favorites.pdfLoadingIds.has("p1")).toBe(true);
    expect(favorites.pdfProgressById.p1).toBe("Downloading PDF (1/3)");
    expect(favorites.pdfStateOf("p1").attempts).toBe(1);

    favorites.handlePdfProgressEvent(progress({
      phase: "retrying",
      message: "Retrying (2/3)",
      state: {
        paperId: "p1",
        attempts: 2,
        maxAttempts: 3,
        autoExhausted: false,
        lastError: "timeout",
      },
    }));
    expect(favorites.pdfProgressById.p1).toBe("Retrying (2/3)");
    expect(favorites.pdfStateOf("p1")).toMatchObject({ attempts: 2, lastError: "timeout" });
  });

  it("handles ready responses, applies downloaded PDFs and shows success", async () => {
    const { favorites, content, ui } = setup();
    content.rememberPaper(makePaper({ id: "p1" }));
    const response = makeFavoritePdfResponse({
      localPdf: makeLocalPdf({ paperId: "p1", fileName: "auto.pdf" }),
      attempts: 1,
    });
    favorites.handlePdfProgressEvent(progress({
      phase: "ready",
      message: "Done",
      response,
      state: {
        paperId: "p1",
        attempts: 1,
        maxAttempts: 3,
        autoExhausted: false,
        lastError: null,
      },
    }));

    expect(favorites.pdfLoadingIds.has("p1")).toBe(false);
    expect(favorites.pdfProgressById.p1).toBeUndefined();
    expect(content.localPdf("p1")?.fileName).toBe("auto.pdf");
    expect(favorites.pdfStateOf("p1").attempts).toBe(1);
    expect(ui.toast).toMatchObject({ isError: false, message: t("favorites.pdfAutoDownloaded") });
  });

  it("handles failed events using state error or fallback message", () => {
    const { favorites, ui } = setup();
    favorites.handlePdfProgressEvent(progress({
      phase: "failed",
      message: "request failed",
      state: {
        paperId: "p1",
        attempts: 2,
        maxAttempts: 3,
        autoExhausted: true,
        lastError: "404 not found",
      },
    }));
    expect(favorites.pdfLoadingIds.has("p1")).toBe(false);
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("favorites.pdfAutoFailed", { attempts: 2, reason: "404 not found" }),
    });

    favorites.handlePdfProgressEvent(progress({
      phase: "failed",
      message: "request failed",
      maxAttempts: 4,
      state: null as never,
    }));
    expect(ui.toast.message).toBe(t("favorites.pdfAutoFailed", {
      attempts: 4,
      reason: "request failed",
    }));
  });

  it("handles cancelled events without showing a toast", () => {
    const { favorites, ui } = setup();
    favorites.handlePdfProgressEvent(progress({ phase: "attempting", message: "Working" }));
    expect(favorites.pdfLoadingIds.has("p1")).toBe(true);
    expect(ui.toast.visible).toBe(false);

    favorites.handlePdfProgressEvent(progress({ phase: "cancelled", message: "Cancelled" }));
    expect(favorites.pdfLoadingIds.has("p1")).toBe(false);
    expect(favorites.pdfProgressById.p1).toBeUndefined();
    expect(ui.toast.visible).toBe(false);
  });

  it("supports started phases and unknown phases", () => {
    const { favorites } = setup();
    favorites.handlePdfProgressEvent(progress({ phase: "started", state: undefined as never }));
    expect(favorites.pdfLoadingIds.has("p1")).toBe(true);
    favorites.handlePdfProgressEvent(progress({ phase: "unknown-phase", state: undefined as never }));
    expect(favorites.pdfLoadingIds.has("p1")).toBe(true);
  });
});

describe("useFavoritesStore resume, prompt copy and export", () => {
  it("resumes background downloads silently, even on failure", async () => {
    const { favorites } = setup();
    await favorites.resumePdfDownloads();
    expect(hoisted.resumePdfs).toHaveBeenCalledTimes(1);

    hoisted.resumePdfs.mockRejectedValueOnce(new Error("unavailable"));
    await expect(favorites.resumePdfDownloads()).resolves.toBeUndefined();
  });

  it("copies the AI prompt and reports clipboard failures", async () => {
    const { favorites, content, ui } = setup();
    const paper = makePaper({
      id: "p1",
      title: "Prompt Paper",
      abstract: "Prompt abstract",
      poolOnly: true,
    });
    content.rememberPaper(paper);
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText },
    });

    await favorites.copyAiPrompt("p1");
    expect(writeText).toHaveBeenCalledWith(buildAiPrompt(paper));
    expect(ui.toast).toMatchObject({ isError: false, message: t("favorites.promptCopied") });

    writeText.mockRejectedValueOnce(new Error("denied"));
    const execCommand = vi.fn(() => true);
    Object.defineProperty(document, "execCommand", { configurable: true, value: execCommand });
    await favorites.copyAiPrompt("p1");
    expect(execCommand).toHaveBeenCalledWith("copy");
    expect(ui.toast).toMatchObject({ isError: false, message: t("favorites.promptCopied") });

    writeText.mockRejectedValueOnce(new Error("denied"));
    execCommand.mockReturnValueOnce(false);
    await favorites.copyAiPrompt("p1");
    expect(ui.toast).toMatchObject({ isError: true, message: t("favorites.copyFailed") });
  });

  it("skips prompt copies when insights are disabled or the paper is missing", async () => {
    const { favorites, content } = setup();
    const writeText = vi.fn();
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
    content.setAiFeatures({ insights: false });
    content.rememberPaper(makePaper({ id: "p1" }));

    await favorites.copyAiPrompt("p1");
    await favorites.copyAiPrompt("missing");
    expect(writeText).not.toHaveBeenCalled();

    content.setAiFeatures({ insights: true });
    await favorites.copyAiPrompt("missing");
    expect(writeText).not.toHaveBeenCalled();
  });

  it("exports favorites markdown to a downloaded file", async () => {
    vi.useFakeTimers();
    const { favorites, ui } = setup();
    hoisted.fetchPage.mockResolvedValueOnce(makeFavoritesPageResponse([], { totalFavorites: 2 }));
    await favorites.applyRouteState(1);
    hoisted.exportMarkdown.mockResolvedValueOnce("# Favorites");
    const createUrl = vi.fn(() => "blob:favorites");
    const revokeUrl = vi.fn();
    const originalCreate = URL.createObjectURL;
    const originalRevoke = URL.revokeObjectURL;
    URL.createObjectURL = createUrl;
    URL.revokeObjectURL = revokeUrl;
    const click = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(() => undefined);

    await favorites.exportFavoritesMarkdown();
    expect(createUrl).toHaveBeenCalledTimes(1);
    expect(click).toHaveBeenCalledTimes(1);
    expect(ui.toast).toMatchObject({
      isError: false,
      message: t("favorites.exported", { count: 2 }),
    });

    await vi.advanceTimersByTimeAsync(1000);
    expect(revokeUrl).toHaveBeenCalledWith("blob:favorites");

    URL.createObjectURL = originalCreate;
    URL.revokeObjectURL = originalRevoke;
  });

  it("returns early for empty exports and reports export failures", async () => {
    const { favorites, ui } = setup();
    const originalCreate = URL.createObjectURL;
    const createUrl = vi.fn();
    URL.createObjectURL = createUrl;
    hoisted.exportMarkdown.mockResolvedValueOnce("");
    await favorites.exportFavoritesMarkdown();
    expect(createUrl).not.toHaveBeenCalled();
    expect(ui.toast.visible).toBe(false);

    hoisted.exportMarkdown.mockRejectedValueOnce(new Error("io error"));
    await favorites.exportFavoritesMarkdown();
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("favorites.exportFailed", { error: "io error" }),
    });
    URL.createObjectURL = originalCreate;
  });
});
