import { beforeEach, describe, expect, it, vi } from "vitest";

const hoisted = vi.hoisted(() => ({
  invoke: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: hoisted.invoke,
}));

import {
  createAnnotationApi,
  listAnnotationsApi,
} from "../../src/services/pdf";
import {
  createDesktopAnnotation,
  listDesktopAnnotations,
} from "../../src/services/desktop";

beforeEach(() => {
  hoisted.invoke.mockReset();
  hoisted.invoke.mockResolvedValue({ ok: true, paperId: "paper-1", annotations: [] });
});

describe("PDF annotation IPC wrappers", () => {
  it("forwards an optional attachment filter for listing annotations", async () => {
    await listAnnotationsApi("paper-1");
    expect(hoisted.invoke).toHaveBeenLastCalledWith("list_annotations", { paperId: "paper-1" });

    await listAnnotationsApi("paper-1", "att-1");
    expect(hoisted.invoke).toHaveBeenLastCalledWith("list_annotations", {
      paperId: "paper-1",
      attachmentId: "att-1",
    });

    await listDesktopAnnotations("paper-1", null);
    expect(hoisted.invoke).toHaveBeenLastCalledWith("list_annotations", { paperId: "paper-1" });
  });

  it("preserves attachmentId when creating annotations", async () => {
    hoisted.invoke.mockResolvedValueOnce({ ok: true, annotation: { id: "ann-1" } });
    const payload = {
      attachmentId: "att-1",
      pageIndex: 0,
      kind: "highlight" as const,
      color: "#ffd84d",
      pages: [{ pageIndex: 0, quads: [[1, 2, 3, 4, 5, 6, 7, 8]] }],
      quote: "Important result",
      note: "",
    };

    await createAnnotationApi("paper-1", payload);
    expect(hoisted.invoke).toHaveBeenLastCalledWith("create_annotation", {
      paperId: "paper-1",
      payload,
    });

    await createDesktopAnnotation("paper-1", { kind: "underline", color: "#7fd68a" });
    expect(hoisted.invoke).toHaveBeenLastCalledWith("create_annotation", {
      paperId: "paper-1",
      payload: { kind: "underline", color: "#7fd68a" },
    });
  });
});
