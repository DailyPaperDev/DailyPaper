import { describe, expect, it } from "vitest";
import {
  dedupeLibraryPdfSources,
  libraryAddedDate,
  libraryAvailableTags,
  libraryAuthorsText,
  libraryDoiText,
  libraryDoiUrl,
  libraryJournalText,
  libraryPdfSourceKey,
  normalizeDoi,
} from "../../../src/domain/library";
import type { LibraryPdfSource } from "../../../src/types/api";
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

function pdfSource(url: string, overrides: Partial<LibraryPdfSource> = {}): LibraryPdfSource {
  return {
    url,
    label: "",
    kind: "other",
    isPreprint: false,
    ...overrides,
  };
}

describe("libraryPdfSourceKey", () => {
  it("collapses protocol, www, fragment and tracking parameter variants", () => {
    expect(libraryPdfSourceKey(pdfSource(
      "https://www.nature.com/articles/s41586-026-0001-1.pdf?utm_source=openalex#page=2",
    ))).toBe("nature.com/articles/s41586-026-0001-1");
    expect(libraryPdfSourceKey(pdfSource(
      "http://nature.com/articles/s41586-026-0001-1.pdf",
    ))).toBe("nature.com/articles/s41586-026-0001-1");
  });

  it("collapses repository versions, PMC and PubMed identifiers", () => {
    expect(libraryPdfSourceKey(pdfSource(
      "https://www.biorxiv.org/content/10.1101/2026.01.01.1v2.full.pdf?download=true",
    ))).toBe("biorxiv.org/content/10.1101/2026.01.01.1");
    expect(libraryPdfSourceKey(pdfSource(
      "https://arxiv.org/pdf/2601.12345v2.pdf",
    ))).toBe("arxiv.org/abs/2601.12345");
    expect(libraryPdfSourceKey(pdfSource(
      "https://europepmc.org/articles/PMC1234567?pdf=render",
    ))).toBe("pmc1234567");
    expect(libraryPdfSourceKey(pdfSource(
      "https://europepmc.org/article/MED/12345678",
    ))).toBe("pmid:12345678");
  });

  it("collapses publisher PDF links with their article landing pages", () => {
    expect(libraryPdfSourceKey(pdfSource(
      "https://link.springer.com/content/pdf/10.1007%2Fs12345-026-0001-2.pdf",
    ))).toBe(libraryPdfSourceKey(pdfSource(
      "https://link.springer.com/article/10.1007/s12345-026-0001-2",
    )));
    expect(libraryPdfSourceKey(pdfSource(
      "https://onlinelibrary.wiley.com/doi/pdfdirect/10.1002/advs.202600001",
    ))).toBe(libraryPdfSourceKey(pdfSource(
      "https://onlinelibrary.wiley.com/doi/10.1002/advs.202600001",
    )));
    expect(libraryPdfSourceKey(pdfSource(
      "https://www.sciencedirect.com/science/article/pii/S1234567890/pdfft?download=true",
    ))).toBe(libraryPdfSourceKey(pdfSource(
      "https://www.sciencedirect.com/science/article/pii/S1234567890",
    )));
    expect(libraryPdfSourceKey(pdfSource(
      "https://ieeexplore.ieee.org/stampPDF/getPDF.jsp?tp=&arnumber=1234567",
    ))).toBe("ieee:1234567");
  });

  it("normalizes DOI landing URLs case-insensitively", () => {
    expect(libraryPdfSourceKey(pdfSource("http://dx.doi.org/10.1000/ABC#x")))
      .toBe("doi:10.1000/abc");
  });
});

describe("dedupeLibraryPdfSources", () => {
  it("keeps one source per canonical key and drops redundant landing pages", () => {
    const naturePdf = pdfSource(
      "https://www.nature.com/articles/s41586-026-0001-1.pdf?utm_source=openalex",
      { label: "Nature", kind: "publisher" },
    );
    const preprint = pdfSource(
      "https://www.biorxiv.org/content/10.1101/2026.01.01.1.full.pdf",
      { label: "bioRxiv", kind: "preprint", isPreprint: true },
    );
    const result = dedupeLibraryPdfSources([
      naturePdf,
      pdfSource("http://nature.com/articles/s41586-026-0001-1.pdf", {
        label: "Nature",
        kind: "publisher",
      }),
      pdfSource("https://www.nature.com/articles/s41586-026-0001-1", {
        label: "Nature",
        kind: "landing",
      }),
      preprint,
      pdfSource("https://www.biorxiv.org/content/10.1101/2026.01.01.1v2.full.pdf", {
        label: "bioRxiv",
        kind: "preprint",
        isPreprint: true,
      }),
    ]);
    expect(result).toEqual([naturePdf, preprint]);
  });

  it("removes doi.org landing pages when a non-DOI landing page exists", () => {
    const result = dedupeLibraryPdfSources([
      pdfSource("https://doi.org/10.1000/abc", { label: "doi.org", kind: "landing" }),
      pdfSource("https://example.org/article", { label: "Example", kind: "landing" }),
    ]);
    expect(result.map((source) => source.url)).toEqual(["https://example.org/article"]);
  });
});
