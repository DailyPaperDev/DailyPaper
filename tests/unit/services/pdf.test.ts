import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const hoisted = vi.hoisted(() => ({
  invoke: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: hoisted.invoke,
}));

import { readLocalPdfBytes } from "../../../src/services/pdf";

function pdfBytes(): Uint8Array {
  return new TextEncoder().encode("%PDF-1.4\nfixture\n%%EOF\n");
}

function arrayBufferOf(bytes: Uint8Array): ArrayBuffer {
  return bytes.buffer.slice(
    bytes.byteOffset,
    bytes.byteOffset + bytes.byteLength,
  ) as ArrayBuffer;
}

function successfulResponse(bytes: Uint8Array): Response {
  return {
    ok: true,
    status: 200,
    arrayBuffer: async () => arrayBufferOf(bytes),
    text: async () => "",
  } as unknown as Response;
}

let fetchMock: ReturnType<typeof vi.fn>;

beforeEach(() => {
  hoisted.invoke.mockReset();
  fetchMock = vi.fn();
  vi.stubGlobal("fetch", fetchMock);
});

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("PDF loopback source loading", () => {
  it("fetches attachment bytes through a loopback URL and forwards the abort signal", async () => {
    const bytes = pdfBytes();
    const controller = new AbortController();
    const url = "http://127.0.0.1:43123/pdf/abcdef";
    hoisted.invoke.mockResolvedValueOnce({ ok: true, url });
    fetchMock.mockResolvedValueOnce(successfulResponse(bytes));

    const result = await readLocalPdfBytes("paper-1", controller.signal, "att-1");

    expect(hoisted.invoke).toHaveBeenCalledWith("resolve_pdf_source_url", {
      paperId: "paper-1",
      attachmentId: "att-1",
    });
    expect(fetchMock).toHaveBeenCalledWith(url, {
      method: "GET",
      cache: "no-store",
      signal: controller.signal,
    });
    expect(result).toEqual(bytes);
  });

  it("falls back to the paper source when no attachment is selected", async () => {
    const bytes = pdfBytes();
    const url = "http://127.0.0.1:43123/pdf/fedcba";
    hoisted.invoke.mockResolvedValueOnce({ ok: true, url });
    fetchMock.mockResolvedValueOnce(successfulResponse(bytes));

    await expect(readLocalPdfBytes("paper-1", undefined, null)).resolves.toEqual(bytes);

    expect(hoisted.invoke).toHaveBeenCalledWith("resolve_pdf_source_url", {
      paperId: "paper-1",
      attachmentId: null,
    });
  });

  it("surfaces the loopback error detail for non-success responses", async () => {
    hoisted.invoke.mockResolvedValueOnce({
      ok: true,
      url: "http://127.0.0.1:43123/pdf/missing",
    });
    fetchMock.mockResolvedValueOnce({
      ok: false,
      status: 404,
      text: async () => "PDF 附件文件不存在",
    } as unknown as Response);

    await expect(readLocalPdfBytes("paper-1", undefined, "att-1")).rejects.toThrow(
      "PDF 附件文件不存在",
    );
  });

  it("does not start a fetch when aborted while resolving the source URL", async () => {
    const controller = new AbortController();
    controller.abort();
    hoisted.invoke.mockResolvedValueOnce({
      ok: true,
      url: "http://127.0.0.1:43123/pdf/aborted",
    });

    await expect(
      readLocalPdfBytes("paper-1", controller.signal, "att-1"),
    ).rejects.toMatchObject({ name: "AbortError" });
    expect(fetchMock).not.toHaveBeenCalled();
  });
});
