import { beforeEach, describe, expect, it, vi } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import type { PdfAnnotation } from "../../src/types/api";

const hoisted = vi.hoisted(() => ({
  createAnnotation: vi.fn(),
  deleteAnnotation: vi.fn(),
  downloadPaperPdf: vi.fn(),
  getPdfSettings: vi.fn(),
  listAnnotations: vi.fn(),
  savePdfSettings: vi.fn(),
  updateAnnotation: vi.fn(),
}));

vi.mock("../../src/services/pdf", () => ({
  createAnnotationApi: (...args: unknown[]) => hoisted.createAnnotation(...args),
  deleteAnnotationApi: (...args: unknown[]) => hoisted.deleteAnnotation(...args),
  downloadPaperPdfApi: (...args: unknown[]) => hoisted.downloadPaperPdf(...args),
  getPdfSettingsApi: (...args: unknown[]) => hoisted.getPdfSettings(...args),
  listAnnotationsApi: (...args: unknown[]) => hoisted.listAnnotations(...args),
  savePdfSettingsApi: (...args: unknown[]) => hoisted.savePdfSettings(...args),
  updateAnnotationApi: (...args: unknown[]) => hoisted.updateAnnotation(...args),
}));

import { usePdfStore } from "../../src/stores/pdf";

function annotation(
  id: string,
  attachmentId?: string | null,
  overrides: Partial<PdfAnnotation> = {},
): PdfAnnotation {
  return {
    id,
    paperId: "paper-1",
    attachmentId,
    pageIndex: 0,
    kind: "highlight",
    color: "#ffd84d",
    quads: [[0, 0, 10, 0, 10, 10, 0, 10]],
    pages: [{ pageIndex: 0, quads: [[0, 0, 10, 0, 10, 10, 0, 10]] }],
    quote: id,
    note: "",
    createdAt: "2026-01-01T00:00:00Z",
    ...overrides,
  };
}

beforeEach(() => {
  setActivePinia(createPinia());
  for (const mock of Object.values(hoisted)) mock.mockReset();
  hoisted.listAnnotations.mockResolvedValue({ ok: true, paperId: "paper-1", annotations: [] });
  hoisted.deleteAnnotation.mockResolvedValue({ ok: true, annotationId: "ann-1" });
});

describe("PDF annotation store attachment filtering", () => {
  it("loads paper-wide annotations and filters current attachment plus legacy entries", async () => {
    const attachedOne = annotation("att-1", "att-1");
    const attachedTwo = annotation("att-2", "att-2");
    const legacyNull = annotation("legacy-null", null);
    const legacyMissing = annotation("legacy-missing", undefined);
    hoisted.listAnnotations.mockResolvedValueOnce({
      ok: true,
      paperId: "paper-1",
      annotations: [attachedOne, attachedTwo, legacyNull, legacyMissing],
    });
    const store = usePdfStore();

    await store.loadAnnotations("paper-1");

    expect(hoisted.listAnnotations).toHaveBeenCalledWith("paper-1");
    expect(store.annotationsFor("paper-1").map((item) => item.id)).toEqual([
      "att-1",
      "att-2",
      "legacy-missing",
      "legacy-null",
    ]);
    expect(store.annotationsFor("paper-1", "att-1").map((item) => item.id)).toEqual([
      "att-1",
      "legacy-missing",
      "legacy-null",
    ]);
    expect(store.annotationsFor("paper-1", null).map((item) => item.id)).toEqual([
      "legacy-missing",
      "legacy-null",
    ]);
    expect(store.annotationsFor("paper-1", "att-3").map((item) => item.id)).toEqual([
      "legacy-missing",
      "legacy-null",
    ]);
  });

  it("merges created, updated and deleted annotations into the cache", async () => {
    hoisted.listAnnotations.mockResolvedValueOnce({
      ok: true,
      paperId: "paper-1",
      annotations: [annotation("existing", "att-1")],
    });
    hoisted.createAnnotation.mockResolvedValueOnce({
      ok: true,
      annotation: annotation("created", "att-2"),
    });
    hoisted.updateAnnotation.mockResolvedValueOnce({
      ok: true,
      annotation: annotation("created", "att-2", { note: "Updated note" }),
    });
    const store = usePdfStore();

    await store.loadAnnotations("paper-1");
    await store.createAnnotation("paper-1", {
      attachmentId: "att-2",
      kind: "highlight",
      color: "#ffd84d",
    });
    expect(store.annotationsFor("paper-1", "att-2").map((item) => item.id)).toEqual(["created"]);

    await store.updateAnnotation("paper-1", "created", { note: "Updated note" });
    expect(store.annotationsFor("paper-1", "att-2")[0]?.note).toBe("Updated note");

    await store.deleteAnnotation("paper-1", "created");
    expect(store.annotationsFor("paper-1", "att-2")).toEqual([]);
    expect(hoisted.deleteAnnotation).toHaveBeenCalledWith("paper-1", "created");
  });
});
