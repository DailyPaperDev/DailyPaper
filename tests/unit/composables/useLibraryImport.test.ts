import { flushPromises, mount } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import { defineComponent, h, nextTick } from "vue";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const hoisted = vi.hoisted(() => ({
  route: null as any,
  webview: { onDragDropEvent: null as any },
  pickPdfFile: null as any,
  library: null as any,
  dragHandler: null as ((event: any) => void) | null,
  unlisten: null as any,
}));

vi.mock("vue-router", async () => {
  const { reactive } = await import("vue");
  const route = reactive({ name: "library" });
  hoisted.route = route;
  return { useRoute: () => route };
});

vi.mock("@tauri-apps/api/webviewWindow", () => ({
  getCurrentWebviewWindow: () => hoisted.webview,
}));

vi.mock("../../../src/services/system", () => ({
  pickPdfFile: (...args: unknown[]) => hoisted.pickPdfFile(...args),
}));

vi.mock("../../../src/stores/library", async () => {
  const { reactive } = await import("vue");
  const library = reactive({
    importing: false,
    visibleItems: [] as any[],
    collectionId: null as string | null,
    importPdf: null as any,
  });
  hoisted.library = library;
  return { useLibraryStore: () => library };
});

import { useLibraryImport } from "../../../src/composables/useLibraryImport";
import { i18n, translate as t } from "../../../src/i18n";
import { useUiStore } from "../../../src/stores/ui";
import { deferred, makeLibraryPaper, makeLibraryPdfImport } from "../helpers";

const mounted: Array<ReturnType<typeof mount>> = [];

function mountImport() {
  const selectPaperId = vi.fn();
  const locatePaper = vi.fn(async () => undefined);
  let api!: ReturnType<typeof useLibraryImport>;
  const Wrapper = defineComponent({
    setup() {
      api = useLibraryImport({ selectPaperId, locatePaper });
      return () => h("div");
    },
  });
  const wrapper = mount(Wrapper, { global: { plugins: [i18n] } });
  mounted.push(wrapper);
  return { wrapper, api, selectPaperId, locatePaper };
}

function dropEvent(type: string, paths: string[]): any {
  return { payload: { type, paths } };
}

const duplicatePaper = makeLibraryPaper({ id: "dup1", title: "Duplicate Paper" });

function duplicateInspection() {
  return makeLibraryPdfImport({
    paperId: "new1",
    needsConfirmation: true,
    metadataMatched: true,
    metadata: {
      doi: "10.1000/dup",
      title: "Duplicate Paper",
      authors: ["Alice"],
      journal: "Nature",
      published: "2026-01-01",
      keywords: ["genome"],
    },
    duplicateCandidates: [{ paper: duplicatePaper, matchReasons: ["doi"] }],
  });
}

beforeEach(() => {
  window.localStorage.clear();
  setActivePinia(createPinia());
  hoisted.route.name = "library";
  hoisted.library.importing = false;
  hoisted.library.visibleItems = [];
  hoisted.library.collectionId = null;
  hoisted.library.importPdf = vi.fn();
  hoisted.pickPdfFile = vi.fn();
  hoisted.unlisten = vi.fn();
  hoisted.dragHandler = null;
  hoisted.webview.onDragDropEvent = vi.fn(async (handler: (event: any) => void) => {
    hoisted.dragHandler = handler;
    return hoisted.unlisten;
  });
});

afterEach(() => {
  for (const wrapper of mounted.splice(0)) wrapper.unmount();
  vi.restoreAllMocks();
});

describe("useLibraryImport drag-and-drop listener", () => {
  it("subscribes on mount and unsubscribes on unmount", async () => {
    const { wrapper } = mountImport();
    await flushPromises();
    expect(hoisted.webview.onDragDropEvent).toHaveBeenCalledTimes(1);
    expect(hoisted.dragHandler).toBeTypeOf("function");
    wrapper.unmount();
    expect(hoisted.unlisten).toHaveBeenCalledTimes(1);
  });

  it("updates drag state for enter and leave events and rejects non-PDF drops", async () => {
    const { api } = mountImport();
    await flushPromises();
    const ui = useUiStore();

    hoisted.dragHandler?.(dropEvent("enter", ["/tmp/a.pdf", "/tmp/b.txt"]));
    expect(api.dragActive.value).toBe(true);

    hoisted.dragHandler?.(dropEvent("enter", ["/tmp/b.txt"]));
    expect(api.dragActive.value).toBe(false);

    hoisted.dragHandler?.(dropEvent("enter", ["/tmp/a.pdf"]));
    hoisted.dragHandler?.(dropEvent("leave", []));
    expect(api.dragActive.value).toBe(false);

    hoisted.dragHandler?.(dropEvent("drop", ["/tmp/b.txt"]));
    await flushPromises();
    expect(hoisted.library.importPdf).not.toHaveBeenCalled();
    expect(ui.toast).toMatchObject({ visible: true, isError: true, message: t("library.dropOnlyPdf") });
  });

  it("deduplicates dropped PDF paths and imports them in order", async () => {
    hoisted.library.visibleItems = [makeLibraryPaper({ id: "p1" })];
    hoisted.library.importPdf.mockResolvedValueOnce(makeLibraryPdfImport({ paperId: "p1" }));
    hoisted.library.importPdf.mockResolvedValueOnce(makeLibraryPdfImport({ paperId: "p1" }));
    const { api, selectPaperId } = mountImport();
    await flushPromises();
    const ui = useUiStore();

    hoisted.dragHandler?.(dropEvent("drop", ["/tmp/a.pdf", " /tmp/a.pdf ", "/tmp/b.PDF", "/tmp/c.txt"]));
    await flushPromises();
    await flushPromises();

    expect(hoisted.library.importPdf).toHaveBeenCalledTimes(2);
    expect(hoisted.library.importPdf).toHaveBeenNthCalledWith(1, "/tmp/a.pdf", null, null);
    expect(hoisted.library.importPdf).toHaveBeenNthCalledWith(2, "/tmp/b.PDF", null, null);
    expect(api.dropQueue.value).toBeNull();
    expect(selectPaperId).toHaveBeenCalledWith("p1");
    expect(ui.toast).toMatchObject({ isError: false, message: t("library.droppedImported", { count: 2 }) });
  });

  it("ignores drops outside the library route or while the PDF viewer is open", async () => {
    mountImport();
    await flushPromises();
    const ui = useUiStore();

    hoisted.route.name = "favorites";
    hoisted.dragHandler?.(dropEvent("drop", ["/tmp/a.pdf"]));
    await flushPromises();
    expect(hoisted.library.importPdf).not.toHaveBeenCalled();

    hoisted.route.name = "library";
    ui.openPdfViewer("p1");
    hoisted.dragHandler?.(dropEvent("drop", ["/tmp/a.pdf"]));
    await flushPromises();
    expect(hoisted.library.importPdf).not.toHaveBeenCalled();
    expect(ui.toast.visible).toBe(false);
  });

  it("resets drag state and ignores drops after leaving the library route", async () => {
    const { api } = mountImport();
    await flushPromises();
    hoisted.dragHandler?.(dropEvent("enter", ["/tmp/a.pdf"]));
    expect(api.dragActive.value).toBe(true);

    hoisted.route.name = "favorites";
    await nextTick();
    expect(api.dragActive.value).toBe(false);

    hoisted.dragHandler?.(dropEvent("enter", ["/tmp/a.pdf"]));
    expect(api.dragActive.value).toBe(false);
  });

  it("shows a busy toast when a drop arrives during an import", async () => {
    hoisted.library.importing = true;
    mountImport();
    await flushPromises();
    const ui = useUiStore();

    hoisted.dragHandler?.(dropEvent("drop", ["/tmp/a.pdf"]));
    await flushPromises();
    expect(hoisted.library.importPdf).not.toHaveBeenCalled();
    expect(ui.toast).toMatchObject({ isError: true, message: t("library.dropBusy") });
  });

  it("reports partial failures when some dropped files fail", async () => {
    hoisted.library.importPdf
      .mockRejectedValueOnce(new Error("corrupt pdf"))
      .mockResolvedValueOnce(makeLibraryPdfImport({ paperId: "ok1" }));
    mountImport();
    await flushPromises();
    const ui = useUiStore();

    hoisted.dragHandler?.(dropEvent("drop", ["/tmp/bad.pdf", "/tmp/good.pdf"]));
    await flushPromises();
    await flushPromises();
    await flushPromises();

    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("library.droppedPartial", { added: 1, failed: 1, error: "corrupt pdf" }),
    });
  });

  it("shows a canceled summary when a dropped duplicate prompt is dismissed", async () => {
    hoisted.library.importPdf.mockResolvedValueOnce(duplicateInspection());
    const { api } = mountImport();
    await flushPromises();
    const ui = useUiStore();

    hoisted.dragHandler?.(dropEvent("drop", ["/tmp/dup.pdf"]));
    await flushPromises();
    expect(api.duplicatePrompt.value).not.toBeNull();
    api.cancelDuplicateDecision();
    await flushPromises();
    await flushPromises();

    expect(ui.toast).toMatchObject({
      isError: false,
      message: t("library.droppedCanceled", { added: 0, skipped: 1 }),
    });
  });
});

describe("useLibraryImport addPdfToLibrary", () => {
  it("does nothing when the picker is canceled or the importer is busy", async () => {
    const { api, selectPaperId } = mountImport();
    await flushPromises();

    hoisted.pickPdfFile.mockResolvedValueOnce(null);
    await api.addPdfToLibrary();
    expect(hoisted.library.importPdf).not.toHaveBeenCalled();
    expect(selectPaperId).not.toHaveBeenCalled();

    hoisted.library.importing = true;
    await api.addPdfToLibrary();
    expect(hoisted.pickPdfFile).toHaveBeenCalledTimes(1);
  });

  it("imports a new PDF, selects it when visible and shows the matched toast", async () => {
    hoisted.library.collectionId = "col-1";
    hoisted.library.visibleItems = [makeLibraryPaper({ id: "new1" })];
    hoisted.library.importPdf.mockResolvedValueOnce(makeLibraryPdfImport({
      paperId: "new1",
      metadataMatched: true,
    }));
    hoisted.pickPdfFile.mockResolvedValueOnce("/tmp/new.pdf");
    const { api, selectPaperId } = mountImport();
    await flushPromises();
    const ui = useUiStore();

    await api.addPdfToLibrary();
    expect(hoisted.library.importPdf).toHaveBeenCalledWith("/tmp/new.pdf", null, "col-1");
    expect(selectPaperId).toHaveBeenCalledWith("new1");
    expect(ui.toast).toMatchObject({ isError: false, message: t("library.pdfImportedMatched") });
  });

  it("does not select a paper that is not visible and uses the extracted toast", async () => {
    hoisted.library.importPdf.mockResolvedValueOnce(makeLibraryPdfImport({
      paperId: "hidden",
      metadataMatched: false,
    }));
    hoisted.pickPdfFile.mockResolvedValueOnce("/tmp/new.pdf");
    const { api, selectPaperId } = mountImport();
    await flushPromises();
    const ui = useUiStore();

    await api.addPdfToLibrary();
    expect(selectPaperId).not.toHaveBeenCalled();
    expect(ui.toast).toMatchObject({ isError: false, message: t("library.pdfImportedExtracted") });
  });

  it("shows an error toast when the picker or import fails", async () => {
    hoisted.pickPdfFile.mockRejectedValueOnce(new Error("dialog failed"));
    const first = mountImport();
    await flushPromises();
    const ui = useUiStore();
    await first.api.addPdfToLibrary();
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("library.pdfImportFailed", { error: "dialog failed" }),
    });

    hoisted.pickPdfFile.mockResolvedValueOnce("/tmp/bad.pdf");
    hoisted.library.importPdf.mockRejectedValueOnce(new Error("bad pdf"));
    await first.api.addPdfToLibrary();
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("library.pdfImportFailed", { error: "bad pdf" }),
    });
  });

  it("asks for a duplicate decision and commits the chosen action", async () => {
    hoisted.library.visibleItems = [];
    const inspection = duplicateInspection();
    const committed = makeLibraryPdfImport({ paperId: "dup1", metadataMatched: true });
    hoisted.library.importPdf
      .mockResolvedValueOnce(inspection)
      .mockResolvedValueOnce(committed);
    hoisted.pickPdfFile.mockResolvedValueOnce("/tmp/dup.pdf");
    const { api, selectPaperId, locatePaper } = mountImport();
    await flushPromises();
    const ui = useUiStore();

    const addPromise = api.addPdfToLibrary();
    await flushPromises();
    expect(api.duplicatePrompt.value).not.toBeNull();
    expect(api.duplicatePrompt.value?.metadata).toEqual(inspection.metadata);
    expect(api.duplicatePrompt.value?.candidates).toEqual(inspection.duplicateCandidates);

    api.confirmDuplicateDecision({ action: "addToPaper", paperId: "dup1" });
    await addPromise;
    await flushPromises();

    expect(hoisted.library.importPdf).toHaveBeenCalledTimes(2);
    expect(hoisted.library.importPdf).toHaveBeenLastCalledWith(
      "/tmp/dup.pdf",
      null,
      null,
      {
        decision: { action: "addToPaper", paperId: "dup1" },
        metadata: inspection.metadata,
        metadataMatched: true,
      },
    );
    expect(selectPaperId).toHaveBeenCalledWith("dup1");
    expect(locatePaper).toHaveBeenCalledWith(duplicatePaper);
    expect(api.duplicateBusy.value).toBe(false);
    expect(ui.toast).toMatchObject({ isError: false, message: t("library.pdfAddedToExisting") });
  });

  it("reports the replaced attachment toast for replacement decisions", async () => {
    hoisted.library.visibleItems = [makeLibraryPaper({ id: "dup1" })];
    hoisted.library.importPdf
      .mockResolvedValueOnce(duplicateInspection())
      .mockResolvedValueOnce(makeLibraryPdfImport({ paperId: "dup1" }));
    hoisted.pickPdfFile.mockResolvedValueOnce("/tmp/dup.pdf");
    const { api, locatePaper } = mountImport();
    await flushPromises();
    const ui = useUiStore();

    const addPromise = api.addPdfToLibrary();
    await flushPromises();
    api.confirmDuplicateDecision({ action: "replaceAttachment", paperId: "dup1" });
    await addPromise;

    expect(locatePaper).not.toHaveBeenCalled();
    expect(ui.toast).toMatchObject({
      isError: false,
      message: t("library.pdfReplacedExisting"),
    });
  });

  it("cancels the import when the duplicate prompt is dismissed", async () => {
    hoisted.library.importPdf.mockResolvedValueOnce(duplicateInspection());
    hoisted.pickPdfFile.mockResolvedValueOnce("/tmp/dup.pdf");
    const { api, selectPaperId } = mountImport();
    await flushPromises();
    const ui = useUiStore();

    const addPromise = api.addPdfToLibrary();
    await flushPromises();
    api.cancelDuplicateDecision();
    await addPromise;

    expect(hoisted.library.importPdf).toHaveBeenCalledTimes(1);
    expect(selectPaperId).not.toHaveBeenCalled();
    expect(ui.toast.visible).toBe(false);
  });

  it("tracks duplicateBusy and ignores decisions while a commit is in flight", async () => {
    const commit = deferred<ReturnType<typeof makeLibraryPdfImport>>();
    hoisted.library.importPdf
      .mockResolvedValueOnce(duplicateInspection())
      .mockReturnValueOnce(commit.promise);
    hoisted.pickPdfFile.mockResolvedValueOnce("/tmp/dup.pdf");
    const { api, selectPaperId, locatePaper } = mountImport();
    await flushPromises();

    const addPromise = api.addPdfToLibrary();
    await flushPromises();
    api.confirmDuplicateDecision({ action: "addToPaper", paperId: "dup1" });
    await flushPromises();

    expect(api.duplicateBusy.value).toBe(true);
    await api.jumpFromDuplicate(duplicatePaper);
    expect(selectPaperId).not.toHaveBeenCalled();
    expect(locatePaper).not.toHaveBeenCalled();

    commit.resolve(makeLibraryPdfImport({ paperId: "dup1" }));
    await addPromise;
    expect(api.duplicateBusy.value).toBe(false);
  });

  it("jumps to a duplicate paper and reports locate failures", async () => {
    const { api, selectPaperId, locatePaper } = mountImport();
    await flushPromises();
    const ui = useUiStore();

    await api.jumpFromDuplicate(duplicatePaper);
    expect(selectPaperId).toHaveBeenCalledWith("dup1");
    expect(locatePaper).toHaveBeenCalledWith(duplicatePaper);

    locatePaper.mockRejectedValueOnce(new Error("load failed"));
    await api.jumpFromDuplicate(duplicatePaper);
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("library.loadFailed", { error: "load failed" }),
    });
  });
});

describe("useLibraryImport addPdfToPaper", () => {
  it("imports a PDF directly into the chosen paper", async () => {
    hoisted.library.collectionId = "col-9";
    hoisted.library.importPdf.mockResolvedValueOnce(makeLibraryPdfImport({ paperId: "p1" }));
    hoisted.pickPdfFile.mockResolvedValueOnce("/tmp/paper.pdf");
    const { api } = mountImport();
    await flushPromises();
    const ui = useUiStore();
    const paper = makeLibraryPaper({ id: "p1", title: "Target Paper" });

    await api.addPdfToPaper(paper);
    expect(hoisted.pickPdfFile).toHaveBeenCalledWith(t("library.addPdfToPaperTitle", { title: "Target Paper" }));
    expect(hoisted.library.importPdf).toHaveBeenCalledWith("/tmp/paper.pdf", "p1", "col-9");
    expect(ui.toast).toMatchObject({
      isError: false,
      message: t("library.pdfAddedToPaper", { title: "Target Paper" }),
    });
  });

  it("skips when canceled or already importing and reports failures", async () => {
    const { api } = mountImport();
    await flushPromises();
    const ui = useUiStore();
    const paper = makeLibraryPaper({ id: "p1", title: "Target Paper" });

    hoisted.pickPdfFile.mockResolvedValueOnce(null);
    await api.addPdfToPaper(paper);
    expect(hoisted.library.importPdf).not.toHaveBeenCalled();

    hoisted.library.importing = true;
    await api.addPdfToPaper(paper);
    expect(hoisted.pickPdfFile).toHaveBeenCalledTimes(1);
    hoisted.library.importing = false;

    hoisted.pickPdfFile.mockResolvedValueOnce("/tmp/paper.pdf");
    hoisted.library.importPdf.mockRejectedValueOnce(new Error("disk full"));
    await api.addPdfToPaper(paper);
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("library.pdfImportFailed", { error: "disk full" }),
    });
  });
});
