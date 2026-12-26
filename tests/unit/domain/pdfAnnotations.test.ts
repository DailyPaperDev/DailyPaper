import { describe, expect, it } from "vitest";
import {
  PDF_MARK_COLORS,
  annotationMarkLines,
  annotationNoteBadgeTransform,
  annotationPageLabel,
  annotationPages,
  annotationQuadPolygon,
  annotationQuoteLabel,
  annotationRevealRect,
  annotationsForPage,
  markColorName,
  pdfKindLabel,
  quadNumbers,
  sortAnnotations,
  withAlpha,
} from "../../../src/domain/pdfAnnotations";
import { translate as t } from "../../../src/i18n";
import type { PdfAnnotation } from "../../../src/types/api";

function annotation(overrides: Partial<PdfAnnotation> = {}): PdfAnnotation {
  return {
    id: "a1",
    paperId: "p1",
    pageIndex: 0,
    kind: "highlight",
    color: "#ffd84d",
    quads: [[0, 0, 10, 0, 10, 5, 0, 5]],
    pages: [],
    quote: "",
    note: "",
    createdAt: "2026-01-01T00:00:00Z",
    ...overrides,
  };
}

function pagesFixture() {
  return [
    { pageIndex: 0, quads: [[0, 0, 10, 0, 10, 5, 0, 5]] },
    { pageIndex: 2, quads: [[20, 20, 30, 20, 30, 25, 20, 25]] },
    { pageIndex: 4, quads: [[40, 40, 50, 40, 50, 45, 40, 45]] },
  ];
}

const transform = {
  toPixels(point: { x: number; y: number }) {
    return { x: point.x * 2, y: point.y * 2 + 1 };
  },
};

describe("mark colors and kind labels", () => {
  it("exposes the four supported colors", () => {
    expect(PDF_MARK_COLORS.map((item) => item.value)).toEqual(["#ffd84d", "#7fd68a", "#71b7ff", "#ff8fb3"]);
  });

  it("resolves color names and falls back to yellow for unknown colors", () => {
    expect(markColorName("#7fd68a")).toBe(t("annotations.colors.green"));
    expect(markColorName("#ff8fb3")).toBe(t("annotations.colors.pink"));
    expect(markColorName("#000000")).toBe(t("annotations.colors.yellow"));
  });

  it("labels annotation kinds", () => {
    expect(pdfKindLabel("highlight")).toBe(t("annotations.kind.highlight"));
    expect(pdfKindLabel("underline")).toBe(t("annotations.kind.underline"));
    expect(pdfKindLabel("strikeout")).toBe(t("annotations.kind.strikeout"));
  });
});

describe("quadNumbers", () => {
  it("orders points as UL, UR, LR, LL and rounds to four decimals", () => {
    expect(quadNumbers({
      upperLeft: { x: 1.23456, y: 2.00004 },
      upperRight: { x: 10.56789, y: 0.00004 },
      lowerRight: { x: 9.99995, y: 4.44444 },
      lowerLeft: { x: 0, y: 5 },
    })).toEqual([1.2346, 2, 10.5679, 0, 10, 4.4444, 0, 5]);
  });

  it("clamps floating-point edge noise to non-negative finite coordinates", () => {
    expect(quadNumbers({
      upperLeft: { x: -0.00006, y: Number.NaN },
      upperRight: { x: 10, y: Number.POSITIVE_INFINITY },
      lowerRight: { x: 10, y: 5 },
      lowerLeft: { x: -2, y: 5 },
    })).toEqual([0, 0, 10, 0, 10, 5, 0, 5]);
  });
});

describe("annotationPages", () => {
  it("filters empty pages and sorts by page index", () => {
    const pages = annotationPages(annotation({
      pages: [
        { pageIndex: 3, quads: [[1, 2, 3, 4, 5, 6, 7, 8]] },
        { pageIndex: 1, quads: [] },
        { pageIndex: 0, quads: [[0, 0, 1, 0, 1, 1, 0, 1]] },
      ],
    }));
    expect(pages.map((page) => page.pageIndex)).toEqual([0, 3]);
  });

  it("falls back to the legacy pageIndex and quads when no page list exists", () => {
    const legacy = annotation({
      pageIndex: 2,
      quads: [[1, 2, 3, 4, 5, 6, 7, 8]],
      pages: undefined as unknown as PdfAnnotation["pages"],
    });
    expect(annotationPages(legacy)).toEqual([
      { pageIndex: 2, quads: [[1, 2, 3, 4, 5, 6, 7, 8]] },
    ]);
  });

  it("falls back to an empty quad list when nothing is stored", () => {
    expect(annotationPages(annotation({ pageIndex: 1, quads: [], pages: [{ pageIndex: 0, quads: [] }] }))).toEqual([
      { pageIndex: 1, quads: [] },
    ]);
  });
});

describe("annotationPageLabel", () => {
  it("labels a single page", () => {
    expect(annotationPageLabel(annotation({ pageIndex: 2 }))).toBe(t("annotations.page", { page: 3 }));
    expect(annotationPageLabel(annotation({ pages: pagesFixture().slice(0, 1) }))).toBe(
      t("annotations.page", { page: 1 }),
    );
  });

  it("collapses contiguous page ranges", () => {
    const contiguous = annotation({
      pages: [
        { pageIndex: 1, quads: [[0, 0, 1, 0, 1, 1, 0, 1]] },
        { pageIndex: 2, quads: [[0, 0, 1, 0, 1, 1, 0, 1]] },
        { pageIndex: 3, quads: [[0, 0, 1, 0, 1, 1, 0, 1]] },
      ],
    });
    expect(annotationPageLabel(contiguous)).toBe(t("annotations.pageRange", { start: 2, end: 4 }));
  });

  it("lists non-contiguous pages", () => {
    const nonContiguous = annotation({ pages: pagesFixture() });
    expect(annotationPageLabel(nonContiguous)).toBe(t("annotations.pageList", { pages: "1、3、5" }));
  });
});

describe("sortAnnotations", () => {
  it("sorts by first page, creation time and id without mutating the input", () => {
    const items = [
      annotation({ id: "b", pages: [{ pageIndex: 2, quads: [[0, 0, 1, 0, 1, 1, 0, 1]] }], createdAt: "2026-01-01T00:00:00Z" }),
      annotation({ id: "a2", pageIndex: 0, createdAt: "2026-01-02T00:00:00Z" }),
      annotation({ id: "a1", pageIndex: 0, createdAt: "2026-01-02T00:00:00Z" }),
      annotation({ id: "c", pageIndex: 0, createdAt: "2026-01-01T00:00:00Z" }),
    ];
    const sorted = sortAnnotations(items);
    expect(sorted.map((item) => item.id)).toEqual(["c", "a1", "a2", "b"]);
    expect(items.map((item) => item.id)).toEqual(["b", "a2", "a1", "c"]);
  });
});

describe("annotationsForPage", () => {
  it("returns quads for the requested page and only shows note badges on the last page", () => {
    const multi = annotation({
      id: "multi",
      pages: pagesFixture(),
      note: "has note",
    });
    const lastOnlyNoteOnFirst = annotation({
      id: "early-note",
      pages: pagesFixture().slice(0, 2),
      note: "note",
    });
    const blankNote = annotation({ id: "blank", pages: pagesFixture(), note: "   " });
    const marks = annotationsForPage([multi, lastOnlyNoteOnFirst, blankNote], 0);
    expect(marks.map((mark) => mark.annotation.id)).toEqual(["multi", "early-note", "blank"]);
    expect(marks.map((mark) => mark.showNoteBadge)).toEqual([false, false, false]);

    const lastMarks = annotationsForPage([multi, lastOnlyNoteOnFirst, blankNote], 4);
    expect(lastMarks.map((mark) => mark.annotation.id)).toEqual(["multi", "blank"]);
    expect(lastMarks.map((mark) => mark.showNoteBadge)).toEqual([true, false]);

    const page2Marks = annotationsForPage([earlyNote()], 2);
    expect(page2Marks[0].showNoteBadge).toBe(true);
  });

  function earlyNote() {
    return annotation({
      id: "early",
      pages: [
        { pageIndex: 0, quads: [[0, 0, 1, 0, 1, 1, 0, 1]] },
        { pageIndex: 2, quads: [[2, 2, 3, 2, 3, 3, 2, 3]] },
      ],
      note: "note",
    });
  }

  it("skips annotations whose pages have no quads", () => {
    const marks = annotationsForPage([
      annotation({ id: "empty", quads: [], pages: [] }),
      annotation({ id: "other", pageIndex: 1 }),
      annotation({ id: "shown" }),
    ], 0);
    expect(marks.map((mark) => mark.annotation.id)).toEqual(["shown"]);
    expect(marks[0].quads).toEqual([[0, 0, 10, 0, 10, 5, 0, 5]]);
  });
});

describe("annotationQuoteLabel", () => {
  it("formats whitespace-normalized quotes and truncates long quotes at 120 chars", () => {
    expect(annotationQuoteLabel(annotation({ quote: "  a \n  b  " }))).toBe("a b");
    const long = "x".repeat(130);
    expect(annotationQuoteLabel(annotation({ quote: long }))).toBe(`${"x".repeat(117)}…`);
  });

  it("falls back to the selection label for empty quotes", () => {
    expect(annotationQuoteLabel(annotation({ quote: "   ", pageIndex: 1 }))).toBe(
      t("annotations.selection", { page: t("annotations.page", { page: 2 }) }),
    );
  });
});

describe("withAlpha", () => {
  it("converts six-digit hex colors with or without a hash", () => {
    expect(withAlpha("#ffd84d", 0.32)).toBe("rgb(255 216 77 / 0.32)");
    expect(withAlpha("00ff10", 0.5)).toBe("rgb(0 255 16 / 0.5)");
  });

  it("falls back to the default yellow for malformed colors", () => {
    expect(withAlpha("#fff", 0.2)).toBe("rgb(255 216 77 / 0.2)");
    expect(withAlpha("not-a-color", 0.4)).toBe("rgb(255 216 77 / 0.4)");
  });
});

describe("geometry helpers", () => {
  it("computes a reveal rectangle from all quad corners on the target page", () => {
    const multi = annotation({
      pages: [
        { pageIndex: 0, quads: [[0, 0, 10, 0, 10, 5, 0, 5]] },
        { pageIndex: 1, quads: [
          [20, 10, 30, 10, 30, 16, 20, 16],
          [5, 2, 12, 2, 12, 8, 5, 8],
        ] },
      ],
    });
    expect(annotationRevealRect(multi, 1)).toEqual({ x: 5, y: 2, width: 25, height: 14 });
  });

  it("falls back to the first page when the requested page is absent", () => {
    expect(annotationRevealRect(annotation({ pages: pagesFixture() }), 99)).toEqual({
      x: 0,
      y: 0,
      width: 10,
      height: 5,
    });
  });

  it("ignores malformed and non-finite quads", () => {
    const malformed = annotation({
      pages: [{
        pageIndex: 0,
        quads: [
          [1, 2, 3],
          [Number.NaN, 0, 10, 0, 10, 5, 0, 5],
          [0, 0, 10, 0, 10, 5, 0, 5],
        ],
      }],
    });
    expect(annotationRevealRect(malformed, 0)).toEqual({ x: 0, y: 0, width: 10, height: 5 });
    expect(annotationRevealRect(annotation({ quads: [], pages: [] }), 0)).toBeNull();
  });

  it("maps quad corners to pixel polygons", () => {
    expect(annotationQuadPolygon([0, 0, 10, 0, 10, 5, 0, 5], { transform })).toBe(
      "0.00,1.00 20.00,1.00 20.00,11.00 0.00,11.00",
    );
    expect(annotationQuadPolygon([0, 0, 1], { transform })).toBe("");
  });

  it("builds underline lines along the bottom edge and strikeout lines through the middle", () => {
    const quad = [0, 0, 10, 0, 10, 5, 0, 5];
    expect(annotationMarkLines(annotation({ kind: "underline" }), [quad], { transform })).toEqual([
      { x1: 0, y1: 11, x2: 20, y2: 11 },
    ]);
    expect(annotationMarkLines(annotation({ kind: "strikeout" }), [quad], { transform })).toEqual([
      { x1: 0, y1: 6, x2: 20, y2: 6 },
    ]);
    expect(annotationMarkLines(annotation({ kind: "highlight" }), [quad], { transform })).toEqual([
      { x1: 0, y1: 11, x2: 20, y2: 11 },
    ]);
  });

  it("skips invalid quads when building mark lines", () => {
    const quad = [0, 0, 10, 0, 10, 5, 0, 5];
    expect(annotationMarkLines(annotation(), [[1, 2, 3], quad], { transform })).toHaveLength(1);
  });

  it("positions note badges relative to the upper-right corner of the last quad", () => {
    const quad = [0, 0, 10, 0, 10, 5, 0, 5];
    expect(annotationNoteBadgeTransform([quad], { transform })).toBe("translate(25.00 -1.00)");
    expect(annotationNoteBadgeTransform([], { transform })).toBe("translate(0 0)");
    expect(annotationNoteBadgeTransform([[1, 2]], { transform })).toBe("translate(0 0)");
  });
});
