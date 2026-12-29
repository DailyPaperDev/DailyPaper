import { describe, expect, it } from "vitest";
import {
  PDF_QUERY_KEYS,
  parseLibraryRouteState,
  parseListRouteState,
  parseOnboardingCollectionStarted,
  parseOnboardingStep,
  parseOpenFields,
  parsePdfAnchorX,
  parsePdfAnchorY,
  parsePdfAnnotationId,
  parsePdfAttachmentId,
  parsePdfFitWidth,
  parsePdfNotes,
  parsePdfPage,
  parsePdfPaperId,
  parsePdfZoomPercent,
  parsePoolRouteState,
  parseRecommendRouteState,
  parseRecommendView,
  parseSettingsRouteState,
  parseZhPaperIds,
  queryFlag,
  queryValue,
} from "../../../src/domain/urlState";

describe("queryValue / queryFlag", () => {
  it("returns the first string value in arrays and empty string otherwise", () => {
    expect(queryValue({ a: "first" }, "a")).toBe("first");
    expect(queryValue({ a: [null, "second", "third"] }, "a")).toBe("second");
    expect(queryValue({ a: [null, undefined] }, "a")).toBe("");
    expect(queryValue({}, "missing")).toBe("");
  });

  it("only treats a trimmed '1' as a flag", () => {
    expect(queryFlag({ x: "1" }, "x")).toBe(true);
    expect(queryFlag({ x: " 1 " }, "x")).toBe(true);
    expect(queryFlag({ x: "true" }, "x")).toBe(false);
    expect(queryFlag({ x: "0" }, "x")).toBe(false);
    expect(queryFlag({}, "x")).toBe(false);
  });
});

describe("parsePoolRouteState", () => {
  it("parses valid values", () => {
    const state = parsePoolRouteState(
      "2026-02-01",
      {
        q: "genome sequencing",
        keyword: "  assembly ",
        journal: "Nature",
        published: "2026-01-10",
        sort: "curated",
        page: "3",
        pageSize: "20",
      },
    );
    expect(state).toEqual({
      date: "2026-02-01",
      query: "genome sequencing",
      keyword: "assembly",
      keywords: ["assembly"],
      journal: "Nature",
      published: "2026-01-10",
      sort: "curated",
      page: 3,
      pageSize: 20,
    });
  });

  it("parses repeated custom keywords with normalization, dedupe and a cap", () => {
    const state = parsePoolRouteState(null, {
      keywords: ["  Long   Read ", "基因组组装", "LONG READ", "x", "y", "z", "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o"],
    });
    expect(state.keywords).toHaveLength(20);
    expect(state.keywords.slice(0, 3)).toEqual(["Long Read", "基因组组装", "x"]);
    expect(state.keyword).toBe("Long Read");
    expect(parsePoolRouteState(null, { keyword: "legacy", keywords: ["preferred"] }).keywords).toEqual(["preferred"]);
    expect(parsePoolRouteState(null, { keyword: "  legacy  " }).keywords).toEqual(["legacy"]);
  });

  it("falls back for invalid dates, sorts, pages and page sizes", () => {
    const state = parsePoolRouteState("2026-02-30", {
      journal: "all",
      sort: "bogus",
      page: "0",
      pageSize: "37",
    });
    expect(state.date).toBeNull();
    expect(state.sort).toBe("published");
    expect(state.page).toBe(1);
    expect(state.pageSize).toBeNull();
    expect(state.journal).toBe("all");
  });

  it("treats an empty journal filter as all", () => {
    expect(parsePoolRouteState(null, { journal: "  " }).journal).toBe("all");
  });

  it("clamps overly large page numbers and supports custom page size options", () => {
    expect(parsePoolRouteState(null, { page: "9999999" }).page).toBe(100000);
    expect(parsePoolRouteState(null, { pageSize: "25" }, [25, 50]).pageSize).toBe(25);
    expect(parsePoolRouteState(null, { pageSize: "25" }).pageSize).toBeNull();
  });

  it("truncates long query, keyword, journal and date strings", () => {
    const state = parsePoolRouteState("2026-01-01".padEnd(60, "x"), {
      q: "a".repeat(600),
      keyword: "b".repeat(300),
      journal: "c".repeat(300),
      published: "d".repeat(60),
    });
    expect(state.date).toBeNull();
    expect(state.query).toHaveLength(500);
    expect(state.keyword).toHaveLength(200);
    expect(state.journal).toHaveLength(200);
    expect(state.published).toHaveLength(32);
  });

  it("rejects non-string date params and negative or non-numeric pages", () => {
    expect(parsePoolRouteState(123, {}).date).toBeNull();
    expect(parsePoolRouteState(null, { page: "-2" }).page).toBe(1);
    expect(parsePoolRouteState(null, { page: "abc" }).page).toBe(1);
    expect(parsePoolRouteState(null, { page: "1.5" }).page).toBe(1);
  });
});

describe("parseListRouteState / recommend view", () => {
  it("parses page number and page size", () => {
    expect(parseListRouteState({ page: "2", pageSize: "50" })).toEqual({ page: 2, pageSize: 50 });
    expect(parseListRouteState({ page: "x", pageSize: "15" })).toEqual({ page: 1, pageSize: null });
  });

  it("recognizes only the pool view", () => {
    expect(parseRecommendView({ view: "pool" })).toBe("pool");
    expect(parseRecommendView({ view: " pool " })).toBe("pool");
    expect(parseRecommendView({ view: "other" })).toBe("recommend");
    expect(parseRecommendView({})).toBe("recommend");
  });

  it("parses recommend route state", () => {
    expect(parseRecommendRouteState({ date: "2026-01-31", view: "pool", page: "4", pageSize: "20" })).toEqual({
      date: "2026-01-31",
      view: "pool",
      page: 4,
      pageSize: 20,
    });
    expect(parseRecommendRouteState({ date: "not-a-date" })).toEqual({
      date: null,
      view: "recommend",
      page: 1,
      pageSize: null,
    });
  });
});

describe("parseLibraryRouteState", () => {
  it("parses a valid library query", () => {
    expect(parseLibraryRouteState({
      q: "cancer",
      collection: "col_1",
      tag: "tag-2",
      sort: "title_desc",
      page: "2",
      pageSize: "50",
    })).toEqual({
      query: "cancer",
      collectionId: "col_1",
      tagId: "tag-2",
      sort: "title_desc",
      page: 2,
      pageSize: 50,
    });
  });

  it("rejects ids with unsafe characters and unknown sorts", () => {
    const state = parseLibraryRouteState({
      collection: "../escape",
      tag: "a b",
      sort: "unknown",
    });
    expect(state.collectionId).toBeNull();
    expect(state.tagId).toBeNull();
    expect(state.sort).toBe("added");
  });

  it("accepts every documented library sort and caps query length", () => {
    for (const sort of [
      "added",
      "published",
      "title",
      "rating",
      "authors",
      "journal",
      "added_asc",
      "published_asc",
      "title_desc",
      "rating_asc",
      "authors_desc",
      "journal_desc",
    ]) {
      expect(parseLibraryRouteState({ sort }).sort).toBe(sort);
    }
    expect(parseLibraryRouteState({ q: "x".repeat(700) }).query).toHaveLength(500);
  });
});

describe("open / zh tokens", () => {
  it("parses unique valid open field tokens", () => {
    expect(parseOpenFields({
      open: "p1.abstract, p2.method,p1.abstract,p1.bogus,bad,p3.contribution",
    })).toEqual([
      { paperId: "p1", field: "abstract" },
      { paperId: "p2", field: "method" },
      { paperId: "p3", field: "contribution" },
    ]);
  });

  it("supports dots and underscores in paper ids and limits token count", () => {
    expect(parseOpenFields({ open: "paper_1.v2.abstract" })).toEqual([
      { paperId: "paper_1.v2", field: "abstract" },
    ]);
    const many = Array.from({ length: 130 }, (_, index) => `p${index}.abstract`).join(",");
    expect(parseOpenFields({ open: many })).toHaveLength(100);
  });

  it("rejects missing or empty open entries", () => {
    expect(parseOpenFields({})).toEqual([]);
    expect(parseOpenFields({ open: " .abstract, ,p1." })).toEqual([]);
    expect(parseOpenFields({ open: "p1.abstract", other: "x" })).toHaveLength(1);
  });

  it("parses deduplicated zh ids and rejects invalid ones", () => {
    expect(parseZhPaperIds({ zh: "p1,p2,p1, bad id, p3" })).toEqual(["p1", "p2", "p3"]);
    expect(parseZhPaperIds({})).toEqual([]);
    const many = Array.from({ length: 130 }, (_, index) => `p${index}`).join(",");
    expect(parseZhPaperIds({ zh: many })).toHaveLength(100);
  });
});

describe("pdf route params", () => {
  it("validates the pdf paper id", () => {
    expect(parsePdfPaperId({ pdf: "paper-1" })).toBe("paper-1");
    expect(parsePdfPaperId({ pdf: " paper_1 " })).toBe("paper_1");
    expect(parsePdfPaperId({ pdf: "bad/id" })).toBeNull();
    expect(parsePdfPaperId({ pdf: "x".repeat(121) })).toBeNull();
    expect(parsePdfPaperId({})).toBeNull();
  });

  it("validates pdf page bounds", () => {
    expect(parsePdfPage({ pdfPage: "1" })).toBe(1);
    expect(parsePdfPage({ pdfPage: "100000" })).toBe(100000);
    expect(parsePdfPage({ pdfPage: "100001" })).toBeNull();
    expect(parsePdfPage({ pdfPage: "0" })).toBeNull();
    expect(parsePdfPage({ pdfPage: "-1" })).toBeNull();
    expect(parsePdfPage({ pdfPage: "1.5" })).toBeNull();
    expect(parsePdfPage({ pdfPage: "12345678" })).toBeNull();
  });

  it("validates zoom percentages between 25 and 800", () => {
    expect(parsePdfZoomPercent({ pdfZoom: "25" })).toBe(25);
    expect(parsePdfZoomPercent({ pdfZoom: "800" })).toBe(800);
    expect(parsePdfZoomPercent({ pdfZoom: "24" })).toBeNull();
    expect(parsePdfZoomPercent({ pdfZoom: "801" })).toBeNull();
    expect(parsePdfZoomPercent({ pdfZoom: "abc" })).toBeNull();
  });

  it("parses fit width, notes tri-state and annotation/attachment ids", () => {
    expect(parsePdfFitWidth({ pdfFit: "1" })).toBe(true);
    expect(parsePdfFitWidth({ pdfFit: "0" })).toBe(false);
    expect(parsePdfNotes({ pdfNotes: "1" })).toBe(true);
    expect(parsePdfNotes({ pdfNotes: "0" })).toBe(false);
    expect(parsePdfNotes({ pdfNotes: "yes" })).toBeNull();
    expect(parsePdfNotes({})).toBeNull();
    expect(parsePdfAnnotationId({ pdfAnnotation: "ann_1" })).toBe("ann_1");
    expect(parsePdfAnnotationId({ pdfAnnotation: "a b" })).toBeNull();
    expect(parsePdfAttachmentId({ pdfAttachment: "att-2" })).toBe("att-2");
    expect(parsePdfAttachmentId({ pdfAttachment: "att/2" })).toBeNull();
  });

  it("validates anchor fractions", () => {
    expect(parsePdfAnchorX({ pdfAnchorX: "0" })).toBe(0);
    expect(parsePdfAnchorX({ pdfAnchorX: "1" })).toBe(1);
    expect(parsePdfAnchorX({ pdfAnchorX: "0.25" })).toBe(0.25);
    expect(parsePdfAnchorY({ pdfAnchorY: "1.000000" })).toBe(1);
    expect(parsePdfAnchorY({ pdfAnchorY: "1.0000001" })).toBeNull();
    expect(parsePdfAnchorY({ pdfAnchorY: "1.5" })).toBeNull();
    expect(parsePdfAnchorY({ pdfAnchorY: "-0.1" })).toBeNull();
    expect(parsePdfAnchorY({ pdfAnchorY: ".5" })).toBeNull();
    expect(parsePdfAnchorY({ pdfAnchorY: "0.1234567" })).toBeNull();
    expect(parsePdfAnchorY({})).toBeNull();
  });

  it("exports the complete set of PDF query keys", () => {
    expect([...PDF_QUERY_KEYS]).toEqual([
      "pdf",
      "pdfPage",
      "pdfZoom",
      "pdfFit",
      "pdfNotes",
      "pdfAnnotation",
      "pdfAnchorX",
      "pdfAnchorY",
      "pdfAttachment",
    ]);
  });
});

describe("onboarding and settings route parsing", () => {
  it("parses onboarding step 1-5 and collect flag", () => {
    expect(parseOnboardingStep({ onboarding: "1" })).toBe(1);
    expect(parseOnboardingStep({ onboarding: "4" })).toBe(4);
    expect(parseOnboardingStep({ onboarding: "5" })).toBe(5);
    expect(parseOnboardingStep({ onboarding: "0" })).toBeNull();
    expect(parseOnboardingStep({ onboarding: "6" })).toBeNull();
    expect(parseOnboardingStep({ onboarding: "2.5" })).toBeNull();
    expect(parseOnboardingStep({})).toBeNull();
    expect(parseOnboardingCollectionStarted({ collect: "1" })).toBe(true);
    expect(parseOnboardingCollectionStarted({ collect: "0" })).toBe(false);
  });

  it("uses explicit settings section first", () => {
    expect(parseSettingsRouteState({ section: "collector", paths: "1" }).section).toBe("collector");
    expect(parseSettingsRouteState({ section: "appearance" }).section).toBe("appearance");
  });

  it("infers settings sections from legacy flags", () => {
    expect(parseSettingsRouteState({}).section).toBe("app");
    expect(parseSettingsRouteState({ section: "bogus" }).section).toBe("app");
    expect(parseSettingsRouteState({ paths: "1" }).section).toBe("data");
    expect(parseSettingsRouteState({ tech: "1" }).section).toBe("data");
    expect(parseSettingsRouteState({ provider: "p1" }).section).toBe("ai");
    expect(parseSettingsRouteState({ advanced: "1" }).section).toBe("ai");
    expect(parseSettingsRouteState({ journals: "1" }).section).toBe("collector");
    expect(parseSettingsRouteState({ schedule: "1" }).section).toBe("collector");
  });

  it("validates provider ids and keeps legacy flags", () => {
    expect(parseSettingsRouteState({ provider: "new" }).provider).toBe("new");
    expect(parseSettingsRouteState({ provider: "prov_1" }).provider).toBe("prov_1");
    expect(parseSettingsRouteState({ provider: "bad id" }).provider).toBeNull();
    const state = parseSettingsRouteState({ journals: "1", schedule: "1", tech: "1", advanced: "1" });
    expect(state).toMatchObject({
      journals: true,
      schedule: true,
      paths: false,
      tech: true,
      advanced: true,
    });
  });
});
