import { createPinia, setActivePinia } from "pinia";
import { beforeEach, describe, expect, it } from "vitest";
import { useContentStore } from "../../../src/stores/content";
import {
  makeBootstrap,
  makeFavoritesPageResponse,
  makeLocalPdf,
  makePaper,
  makePoolPageResponse,
  makePreferencesResponse,
  makeRecommendationInfo,
  makeRecommendationPageResponse,
} from "../helpers";

beforeEach(() => {
  setActivePinia(createPinia());
});

describe("useContentStore bootstrap and AI flags", () => {
  it("starts empty with default AI features", () => {
    const store = useContentStore();
    expect(store.ready).toBe(false);
    expect(store.aiConfigured).toBe(false);
    expect(store.aiFeatures).toEqual({
      translation: true,
      insights: true,
      recommendation: true,
      agentFollowUps: true,
      agentMemory: true,
      agentAutoCompact: true,
    });
    expect(store.summary).toBeNull();
    expect(store.signature).toBe("");
    expect(store.favoriteCount).toBe(0);
  });

  it("applies bootstrap data and derived flags", () => {
    const store = useContentStore();
    store.applyBootstrap(makeBootstrap({
      aiConfigured: true,
      aiFeatures: {
        translation: false,
        insights: true,
        recommendation: false,
        agentFollowUps: true,
        agentMemory: true,
        agentAutoCompact: true,
      },
      summary: { paperCount: 42, favoriteCount: 7, latestRun: "2026-02-01" },
      signature: "sig-42",
    }));
    expect(store.ready).toBe(true);
    expect(store.aiConfigured).toBe(true);
    expect(store.aiFeatures).toEqual({
      translation: false,
      insights: true,
      recommendation: false,
      agentFollowUps: true,
      agentMemory: true,
      agentAutoCompact: true,
    });
    expect(store.summary).toEqual({ paperCount: 42, favoriteCount: 7, latestRun: "2026-02-01" });
    expect(store.signature).toBe("sig-42");
    expect(store.favoriteCount).toBe(7);
  });

  it("merges AI feature patches and ignores updates before bootstrap", () => {
    const store = useContentStore();
    store.setAiFeatures({ translation: false });
    store.setAiConfigured(true);
    expect(store.aiFeatures.translation).toBe(true);
    expect(store.aiConfigured).toBe(false);

    store.applyBootstrap(makeBootstrap({
      aiConfigured: false,
      aiFeatures: {
        translation: true,
        insights: false,
        recommendation: true,
        agentFollowUps: true,
        agentMemory: true,
        agentAutoCompact: true,
      },
    }));
    store.setAiFeatures({ translation: false, recommendation: false });
    expect(store.aiFeatures).toEqual({
      translation: false,
      insights: false,
      recommendation: false,
      agentFollowUps: true,
      agentMemory: true,
      agentAutoCompact: true,
    });
    store.setAiConfigured(true);
    expect(store.aiConfigured).toBe(true);
  });
});

describe("useContentStore paper cache", () => {
  it("remembers and merges papers by id", () => {
    const store = useContentStore();
    const first = store.rememberPaper(makePaper({ id: "p1", title: "Original" }));
    expect(store.paperById("p1")).toBe(first);
    expect(store.paperById("missing")).toBeNull();

    const merged = store.rememberPaper(makePaper({ id: "p1", title: "Updated", abstractZh: "翻译" }));
    expect(merged).toBe(first);
    expect(first.title).toBe("Updated");
    expect(first.abstractZh).toBe("翻译");
  });

  it("marks papers as Library members and keeps that state across merges", () => {
    const store = useContentStore();
    store.rememberPaper(makePaper({ id: "p1" }));
    store.markLibraryMember("p1");
    expect(store.paperById("p1")?.libraryMember).toBe(true);

    store.rememberPaper(makePaper({ id: "p1", title: "Updated from pool" }));
    expect(store.paperById("p1")?.libraryMember).toBe(true);
    store.markLibraryMember("missing");
  });

  it("falls back to remembered titles when the paper is absent", () => {
    const store = useContentStore();
    store.rememberPaperTitle("p1", "  Remembered Title  ");
    store.rememberPaperTitle("p2", "   ");
    store.rememberPaperTitle("", "Ignored");
    expect(store.paperTitle("p1")).toBe("Remembered Title");
    expect(store.paperTitle("p2")).toBe("");
    expect(store.paperTitle("missing")).toBe("");

    store.rememberPaper(makePaper({ id: "p1", title: "  Paper Title  " }));
    expect(store.paperTitle("p1")).toBe("Paper Title");
  });
});

describe("useContentStore ratings, favorites and PDFs", () => {
  it("stores, replaces and clears ratings", () => {
    const store = useContentStore();
    expect(store.ratingOf("p1")).toBeNull();
    store.setRating("p1", 5);
    store.setRating("p2", 1);
    expect(store.ratingOf("p1")).toBe(5);
    expect(store.ratingOf("p2")).toBe(1);

    store.setRating("p1", null);
    expect(store.ratingOf("p1")).toBeNull();

    store.replaceRatings({ p3: 3, p4: 4 });
    expect(store.ratingOf("p2")).toBeNull();
    expect(store.ratingOf("p3")).toBe(3);
    expect(store.ratingOf("p4")).toBe(4);

    store.clearRatings();
    expect(store.ratingOf("p3")).toBeNull();
  });

  it("tracks favorite records and local PDFs", () => {
    const store = useContentStore();
    expect(store.favoriteRecord("p1")).toBeNull();
    store.applyFavoriteMutation({
      ok: true,
      paperId: "p1",
      favorite: true,
      favoriteRecord: { paperId: "p1", note: "note" },
    });
    expect(store.favoriteRecord("p1")).toEqual({ paperId: "p1", note: "note" });
    store.applyFavoriteMutation({ ok: true, paperId: "p1", favorite: false, favoriteRecord: null });
    expect(store.favoriteRecord("p1")).toBeNull();
    store.applyFavoriteMutation({
      ok: true,
      paperId: "other",
      favorite: true,
      favoriteRecord: { paperId: "p2", note: "x" },
    });
    expect(store.favoriteRecord("p2")).toEqual({ paperId: "p2", note: "x" });

    expect(store.localPdf("p1")).toBeNull();
    store.setLocalPdf("p1", makeLocalPdf({ paperId: "p1" }));
    expect(store.localPdf("p1")?.fileName).toBe("p1.pdf");
    store.setLocalPdf("p1", null);
    expect(store.localPdf("p1")).toBeNull();
  });

  it("clamps favorite counts and stores profiles", () => {
    const store = useContentStore();
    store.setFavoriteCount(5);
    expect(store.favoriteCount).toBe(5);
    store.adjustFavoriteCount(-10);
    expect(store.favoriteCount).toBe(0);
    store.adjustFavoriteCount(3);
    expect(store.favoriteCount).toBe(3);
    store.setFavoriteCount(-5);
    expect(store.favoriteCount).toBe(0);

    const profile = { keywords: ["k"], description: "d", aiEnabled: true, aiError: null, updatedAt: "t" };
    store.setProfile(profile);
    expect(store.recommendationProfile).toEqual(profile);
  });
});

describe("useContentStore applyPage", () => {
  it("applies pool page papers, ratings, favorites, PDFs and recommendation scores", () => {
    const store = useContentStore();
    store.setRating("stale", 2);
    store.applyFavoriteMutation({
      ok: true,
      paperId: "p1",
      favorite: true,
      favoriteRecord: { paperId: "p1", note: "old" },
    });
    store.applyFavoriteMutation({
      ok: true,
      paperId: "not-on-page",
      favorite: true,
      favoriteRecord: { paperId: "not-on-page", note: "keep" },
    });
    store.setLocalPdf("p1", makeLocalPdf({ paperId: "p1", fileName: "old.pdf" }));
    store.setLocalPdf("not-on-page", makeLocalPdf({ paperId: "not-on-page" }));

    store.applyPage(makePoolPageResponse(
      [makePaper({ id: "p1", title: "Page Paper" })],
      {
        ratings: { p1: 4 },
        ratingsLabels: { 1: "不感兴趣", 4: "不错" },
        favorites: [],
        localPdfs: { p1: makeLocalPdf({ paperId: "p1", fileName: "new.pdf" }) },
        recommendation: makeRecommendationInfo({
          hasSignal: true,
          stats: { rated: 1, positive: 1, negative: 0, neutral: 0 },
          positiveTags: ["genome"],
          negativeTags: ["noise"],
          signals: { ratings: true, intent: false, ai: true },
          scores: {
            p1: { match: 88, tone: "positive" } as any,
            other: { match: 10, tone: "negative" } as any,
          },
        }),
      },
    ));

    expect(store.paperById("p1")?.title).toBe("Page Paper");
    expect(store.ratingOf("p1")).toBe(4);
    expect(store.ratingOf("stale")).toBe(2);
    expect(store.favoriteRecord("p1")).toBeNull();
    expect(store.favoriteRecord("not-on-page")?.note).toBe("keep");
    expect(store.localPdf("p1")?.fileName).toBe("new.pdf");
    expect(store.localPdf("not-on-page")?.fileName).toBe("p1.pdf");
    expect(store.ratingsLabels).toEqual({ 1: "不感兴趣", 4: "不错" });
    expect(store.recommendation.hasSignal).toBe(true);
    expect(store.recommendation.stats.rated).toBe(1);
    expect(store.recommendation.positiveTags).toEqual(["genome"]);
    expect(store.recommendation.negativeTags).toEqual(["noise"]);
    expect(store.recommendation.signals).toEqual({ ratings: true, intent: false, ai: true });
    expect(store.recommendation.scores.p1).toEqual({ match: 88, tone: "positive" });
    expect(store.recommendation.scores.other).toBeUndefined();
  });

  it("removes ratings for page papers when the response omits them", () => {
    const store = useContentStore();
    store.setRating("p1", 5);
    store.setRating("other", 5);
    store.applyPage(makeFavoritesPageResponse([makePaper({ id: "p1" })], { ratings: {} }));
    expect(store.ratingOf("p1")).toBeNull();
    expect(store.ratingOf("other")).toBe(5);
  });

  it("flattens recommendation sections and stores favorite/local PDF maps", () => {
    const store = useContentStore();
    const response = makeRecommendationPageResponse([makePaper({ id: "p1" })], {
      sections: [
        { key: "top", title: "Top", items: [makePaper({ id: "p1", title: "Section One" })] },
        { key: "more", title: "More", items: [makePaper({ id: "p2", title: "Section Two" })] },
      ],
      favorites: [{ paperId: "p1", note: "fav" }],
      localPdfs: { p2: makeLocalPdf({ paperId: "p2", fileName: "p2.pdf" }) },
      ratings: { p1: 3, p2: 1 },
      recommendation: makeRecommendationInfo({
        hasSignal: true,
        scores: { p1: { match: 60, tone: "positive" } as any },
      }),
    });
    store.applyPage(response);

    expect(store.paperById("p1")?.title).toBe("Section One");
    expect(store.paperById("p2")?.title).toBe("Section Two");
    expect(store.favoriteRecord("p1")?.note).toBe("fav");
    expect(store.localPdf("p2")?.fileName).toBe("p2.pdf");
    expect(store.ratingOf("p1")).toBe(3);
    expect(store.ratingOf("p2")).toBe(1);
    expect(store.recommendation.hasSignal).toBe(true);
    expect(store.recommendation.scores.p1).toEqual({ match: 60, tone: "positive" });
  });
});

describe("useContentStore preferences and mutations", () => {
  it("applies preferences and updates bootstrap AI config", () => {
    const store = useContentStore();
    store.applyBootstrap(makeBootstrap({
      aiConfigured: false,
      aiFeatures: {
        translation: true,
        insights: true,
        recommendation: true,
        agentFollowUps: false,
        agentMemory: true,
        agentAutoCompact: true,
      },
    }));
    store.applyPreferences(makePreferencesResponse({
      recommendation: {
        hasSignal: true,
        stats: { rated: 3, positive: 2, negative: 1, neutral: 0 },
        positiveTags: ["a"],
        negativeTags: ["b"],
      },
      recommendationProfile: {
        keywords: ["genome"],
        description: "desc",
        aiEnabled: true,
        aiError: null,
        updatedAt: "2026-01-01",
      },
      archives: [{
        id: "arch1",
        label: "Archive",
        source: "manual",
        createdAt: "2026-01-01",
        count: 2,
        stats: { positive: 1, negative: 1, neutral: 0 },
        ratings: { p1: 5 },
      }],
      aiConfigured: true,
      aiFeatures: {
        translation: false,
        insights: true,
        recommendation: false,
        agentFollowUps: false,
        agentMemory: true,
        agentAutoCompact: true,
      },
    }));

    expect(store.recommendationProfile?.keywords).toEqual(["genome"]);
    expect(store.archives).toHaveLength(1);
    expect(store.recommendation).toMatchObject({
      hasSignal: true,
      stats: { rated: 3, positive: 2, negative: 1, neutral: 0 },
      positiveTags: ["a"],
      negativeTags: ["b"],
    });
    expect(store.aiConfigured).toBe(true);
    expect(store.aiFeatures).toEqual({
      translation: false,
      insights: true,
      recommendation: false,
      agentFollowUps: false,
      agentMemory: true,
      agentAutoCompact: true,
    });
  });

  it("applies preferences without a bootstrap without crashing", () => {
    const store = useContentStore();
    store.applyPreferences(makePreferencesResponse());
    expect(store.recommendationProfile).not.toBeNull();
    expect(store.ready).toBe(false);
  });

  it("applies favorite mutations", () => {
    const store = useContentStore();
    store.applyFavoriteMutation({ ok: true, paperId: "p1", favorite: true, favoriteRecord: { paperId: "p1", note: "saved" } });
    expect(store.favoriteRecord("p1")?.note).toBe("saved");

    store.applyFavoriteMutation({ ok: true, paperId: "p1", favorite: false, favoriteRecord: null });
    expect(store.favoriteRecord("p1")).toBeNull();
  });

  it("applies favorite PDF responses to the paper cache while preserving errors correctly", () => {
    const store = useContentStore();
    store.rememberPaper(makePaper({ id: "p1" }));
    store.setLocalPdf("p1", makeLocalPdf({ paperId: "p1", fileName: "old.pdf" }));

    store.applyFavoritePdf({
      ok: true,
      cached: false,
      paperId: "p1",
      pdfUrl: "https://example.org/p1.pdf",
      oaUrl: "https://example.org/p1",
      pdfCheckedAt: "2026-02-02T00:00:00Z",
      message: "",
      downloadError: null,
      localPdf: makeLocalPdf({ paperId: "p1", fileName: "new.pdf" }),
      attempts: 1,
      maxAttempts: 3,
      autoExhausted: false,
      lastError: null,
    });
    expect(store.paperById("p1")).toMatchObject({
      pdfUrl: "https://example.org/p1.pdf",
      oaUrl: "https://example.org/p1",
      pdfCheckedAt: "2026-02-02T00:00:00Z",
    });
    expect(store.localPdf("p1")?.fileName).toBe("new.pdf");

    // An error keeps the existing local PDF.
    store.applyFavoritePdf({
      ok: false,
      cached: false,
      paperId: "p1",
      pdfUrl: null,
      oaUrl: null,
      message: "",
      downloadError: "timeout",
      localPdf: null,
      attempts: 2,
      maxAttempts: 3,
      autoExhausted: false,
      lastError: "timeout",
    });
    expect(store.localPdf("p1")?.fileName).toBe("new.pdf");
    expect(store.paperById("p1")?.pdfUrl).toBeNull();

    // A successful empty lookup clears the local PDF.
    store.applyFavoritePdf({
      ok: true,
      cached: false,
      paperId: "p1",
      pdfUrl: "https://example.org/p1.pdf",
      oaUrl: null,
      message: "",
      downloadError: null,
      localPdf: null,
      attempts: 0,
      maxAttempts: 3,
      autoExhausted: false,
      lastError: null,
    });
    expect(store.localPdf("p1")).toBeNull();
  });
});
