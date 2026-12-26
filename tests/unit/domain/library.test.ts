import { describe, expect, it } from "vitest";
import {
  libraryAddedDate,
  libraryAvailableTags,
  libraryAuthorsText,
  libraryDoiText,
  libraryDoiUrl,
  libraryJournalText,
  normalizeDoi,
} from "../../../src/domain/library";
import { makeLibraryPaper } from "../helpers";

describe("libraryAuthorsText", () => {
  it("joins trimmed non-empty authors with commas", () => {
    expect(libraryAuthorsText(makeLibraryPaper({ authors: [" Alice ", "", "  ", "Bob"] }))).toBe("Alice, Bob");
  });

  it("returns an empty string for missing authors", () => {
    expect(libraryAuthorsText({ authors: [] })).toBe("");
    expect(libraryAuthorsText({ authors: null as unknown as string[] })).toBe("");
  });
});

describe("libraryJournalText", () => {
  it("trims and keeps real journal names", () => {
    expect(libraryJournalText(makeLibraryPaper({ journal: "  Nature Genetics " }))).toBe("Nature Genetics");
  });

  it("hides placeholder journal names", () => {
    expect(libraryJournalText(makeLibraryPaper({ journal: "Library" }))).toBe("");
    expect(libraryJournalText(makeLibraryPaper({ journal: "  library " }))).toBe("");
    expect(libraryJournalText(makeLibraryPaper({ journal: "   " }))).toBe("");
  });
});

describe("libraryDoiText", () => {
  it("returns real DOIs without surrounding whitespace", () => {
    expect(libraryDoiText(makeLibraryPaper({ doi: " 10.1000/abc " }))).toBe("10.1000/abc");
  });

  it("hides local placeholder DOIs", () => {
    expect(libraryDoiText(makeLibraryPaper({ doi: "local:123" }))).toBe("");
    expect(libraryDoiText(makeLibraryPaper({ doi: " LOCAL:abc " }))).toBe("");
    expect(libraryDoiText(makeLibraryPaper({ doi: "" }))).toBe("");
  });
});

describe("libraryDoiUrl", () => {
  it("keeps slashes and encodes each DOI path segment", () => {
    expect(libraryDoiUrl("10.1000/abc")).toBe("https://doi.org/10.1000/abc");
    expect(libraryDoiUrl("10.1000/a b/c?d#e")).toBe("https://doi.org/10.1000/a%20b/c%3Fd%23e");
  });
});

describe("libraryAddedDate", () => {
  it("prefers poolAddedAt and slices to a calendar date", () => {
    expect(libraryAddedDate(makeLibraryPaper({
      poolAddedAt: "2026-02-03T12:34:56Z",
      collectedDate: "2026-01-01T00:00:00Z",
    }))).toBe("2026-02-03");
  });

  it("falls back to collectedDate and then empty", () => {
    expect(libraryAddedDate(makeLibraryPaper({
      poolAddedAt: "",
      collectedDate: "2026-01-01T00:00:00Z",
    }))).toBe("2026-01-01");
    expect(libraryAddedDate(makeLibraryPaper({ poolAddedAt: "", collectedDate: "" }))).toBe("");
  });
});

describe("libraryAvailableTags", () => {
  it("excludes assigned tags case-insensitively and deduplicates suggestions", () => {
    const available = libraryAvailableTags(
      [
        { id: "t1", name: "Reading", paperCount: 2 },
        { id: "t2", name: " important ", paperCount: 1 },
        { id: "t3", name: "Important", paperCount: 1 },
        { id: "t4", name: "methods", paperCount: 3 },
      ],
      [{ id: "a1", name: "reading", paperCount: 1 }],
    );
    expect(available).toEqual([
      { id: "t2", name: "important", paperCount: 1 },
      { id: "t4", name: "methods", paperCount: 3 },
    ]);
  });
});

describe("normalizeDoi", () => {
  it("lowercases, trims and strips doi URL prefixes", () => {
    expect(normalizeDoi("  https://doi.org/10.1000/ABC  ")).toBe("10.1000/abc");
    expect(normalizeDoi("http://dx.doi.org/10.1000/AbC")).toBe("10.1000/abc");
    expect(normalizeDoi("HTTPS://DX.DOI.ORG/10.1/x".toLowerCase())).toBe("10.1/x");
    expect(normalizeDoi("DOI: 10.1000/XyZ")).toBe("10.1000/xyz");
  });

  it("strips trailing sentence punctuation", () => {
    expect(normalizeDoi("10.1000/abc.")).toBe("10.1000/abc");
    expect(normalizeDoi("10.1000/abc;")).toBe("10.1000/abc");
    expect(normalizeDoi("10.1000/abc,")).toBe("10.1000/abc");
    expect(normalizeDoi("10.1000/abc...")).toBe("10.1000/abc");
  });

  it("handles empty and nullish input", () => {
    expect(normalizeDoi("")).toBe("");
    expect(normalizeDoi(null)).toBe("");
    expect(normalizeDoi(undefined)).toBe("");
    expect(normalizeDoi("   ")).toBe("");
  });
});
