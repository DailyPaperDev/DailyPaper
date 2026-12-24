import { onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useRoute } from "vue-router";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { errorMessage } from "../domain";
import { pickPdfFile } from "../services/system";
import { useLibraryStore } from "../stores/library";
import { useUiStore } from "../stores/ui";
import type {
  LibraryDuplicateCandidate,
  LibraryPaperItem,
  LibraryPaperMetadata,
  LibraryPdfImportDecision,
  LibraryPdfImportResponse,
} from "../types/api";

interface PendingDuplicatePrompt {
  metadata: LibraryPaperMetadata;
  metadataMatched: boolean;
  candidates: LibraryDuplicateCandidate[];
  resolve: (decision: LibraryPdfImportDecision | null) => void;
}

interface PdfImportOutcome {
  canceled: boolean;
  result: LibraryPdfImportResponse | null;
  action: "new" | "addToPaper" | "replaceAttachment";
}

interface LibraryImportOptions {
  selectPaperId: (paperId: string) => void;
  locatePaper: (paper: LibraryPaperItem) => Promise<void>;
}

function isPdfPath(path: string): boolean {
  const trimmed = path.trim();
  return trimmed.length > 0 && trimmed.toLowerCase().endsWith(".pdf");
}

function pdfPathsFromDrop(paths: readonly string[]): string[] {
  const seen = new Set<string>();
  const result: string[] = [];
  for (const raw of paths) {
    const path = typeof raw === "string" ? raw.trim() : "";
    if (!path || !isPdfPath(path) || seen.has(path)) continue;
    seen.add(path);
    result.push(path);
  }
  return result;
}

export function useLibraryImport(options: LibraryImportOptions) {
  const { t } = useI18n();
  const route = useRoute();
  const ui = useUiStore();
  const library = useLibraryStore();
  const duplicatePrompt = ref<PendingDuplicatePrompt | null>(null);
  const duplicateBusy = ref(false);
  const dragActive = ref(false);
  const dropQueue = ref<{ current: number; total: number } | null>(null);
  let unlistenDragDrop: (() => void) | undefined;

  function requestDuplicateDecision(
    result: LibraryPdfImportResponse,
  ): Promise<LibraryPdfImportDecision | null> {
    return new Promise((resolve) => {
      duplicatePrompt.value = {
        metadata: result.metadata ?? {
          doi: "",
          title: "",
          authors: [],
          journal: "",
          published: "",
          keywords: [],
        },
        metadataMatched: result.metadataMatched,
        candidates: result.duplicateCandidates,
        resolve,
      };
    });
  }

  function settleDuplicatePrompt(decision: LibraryPdfImportDecision | null): void {
    const prompt = duplicatePrompt.value;
    if (!prompt) return;
    duplicatePrompt.value = null;
    prompt.resolve(decision);
  }

  function confirmDuplicateDecision(decision: LibraryPdfImportDecision): void {
    if (duplicateBusy.value) return;
    settleDuplicatePrompt(decision);
  }

  function cancelDuplicateDecision(): void {
    if (duplicateBusy.value) return;
    settleDuplicatePrompt(null);
  }

  async function jumpFromDuplicate(paper: LibraryPaperItem): Promise<void> {
    if (duplicateBusy.value) return;
    settleDuplicatePrompt(null);
    options.selectPaperId(paper.id);
    try {
      await options.locatePaper(paper);
    } catch (error) {
      ui.showToast(t("library.loadFailed", { error: errorMessage(error) }), true);
    }
  }

  async function runPdfImport(
    filePath: string,
    targetPaperId: string | null,
    collectionId: string | null,
  ): Promise<PdfImportOutcome> {
    const inspection = await library.importPdf(filePath, targetPaperId, collectionId);
    if (!inspection.needsConfirmation) {
      if (inspection.paperId && library.visibleItems.some((item) => item.id === inspection.paperId)) {
        options.selectPaperId(inspection.paperId);
      }
      return { canceled: false, result: inspection, action: "new" };
    }
    const candidates = inspection.duplicateCandidates;
    const decision = await requestDuplicateDecision(inspection);
    if (!decision) return { canceled: true, result: null, action: "new" };
    duplicateBusy.value = true;
    try {
      const committed = await library.importPdf(filePath, null, collectionId, {
        decision,
        metadata: inspection.metadata,
        metadataMatched: inspection.metadataMatched,
      });
      const target = decision.paperId
        ? candidates.find((candidate) => candidate.paper.id === decision.paperId)?.paper
        : null;
      if (target) {
        options.selectPaperId(target.id);
        if (!library.visibleItems.some((item) => item.id === target.id)) {
          await options.locatePaper(target);
        }
      } else if (
        committed.paperId
        && library.visibleItems.some((item) => item.id === committed.paperId)
      ) {
        options.selectPaperId(committed.paperId);
      }
      return { canceled: false, result: committed, action: decision.action };
    } finally {
      duplicateBusy.value = false;
    }
  }

  function showImportSuccessToast(outcome: PdfImportOutcome): void {
    if (!outcome.result) return;
    if (outcome.action === "replaceAttachment") {
      ui.showToast(t("library.pdfReplacedExisting"));
    } else if (outcome.action === "addToPaper") {
      ui.showToast(t("library.pdfAddedToExisting"));
    } else {
      ui.showToast(t(outcome.result.metadataMatched
        ? "library.pdfImportedMatched"
        : "library.pdfImportedExtracted"));
    }
  }

  function canAcceptDrop(): boolean {
    return route.name === "library" && !ui.pdfViewerVisible;
  }

  async function importDroppedPdfs(paths: string[]): Promise<void> {
    if (library.importing || duplicatePrompt.value || dropQueue.value) {
      ui.showToast(t("library.dropBusy"), true);
      return;
    }
    const total = paths.length;
    let added = 0;
    let matched = 0;
    let skipped = 0;
    let failed = 0;
    let lastError = "";
    let lastOutcome: PdfImportOutcome | null = null;
    dropQueue.value = { current: 1, total };
    try {
      for (let index = 0; index < total; index += 1) {
        dropQueue.value = { current: index + 1, total };
        try {
          const outcome = await runPdfImport(paths[index], null, library.collectionId);
          if (outcome.canceled || !outcome.result) {
            skipped += 1;
            continue;
          }
          added += 1;
          lastOutcome = outcome;
          if (outcome.result.metadataMatched) matched += 1;
        } catch (error) {
          failed += 1;
          lastError = errorMessage(error);
        }
      }
    } finally {
      dropQueue.value = null;
    }
    if (failed === total) {
      ui.showToast(t("library.pdfImportFailed", { error: lastError }), true);
    } else if (failed > 0) {
      ui.showToast(t("library.droppedPartial", { added, failed, error: lastError }), true);
    } else if (skipped > 0) {
      ui.showToast(t("library.droppedCanceled", { added, skipped }));
    } else if (total === 1 && lastOutcome) {
      showImportSuccessToast(lastOutcome);
    } else if (total === 1) {
      ui.showToast(t(matched ? "library.pdfImportedMatched" : "library.pdfImportedExtracted"));
    } else {
      ui.showToast(t("library.droppedImported", { count: added }));
    }
  }

  async function attachDragDropListener(): Promise<void> {
    if (unlistenDragDrop) return;
    try {
      unlistenDragDrop = await getCurrentWebviewWindow().onDragDropEvent((event) => {
        if (!canAcceptDrop()) {
          dragActive.value = false;
          return;
        }
        const payload = event.payload;
        if (payload.type === "enter") {
          dragActive.value = payload.paths.some(isPdfPath);
        } else if (payload.type === "drop") {
          dragActive.value = false;
          const pdfPaths = pdfPathsFromDrop(payload.paths);
          if (!pdfPaths.length) {
            ui.showToast(t("library.dropOnlyPdf"), true);
            return;
          }
          void importDroppedPdfs(pdfPaths);
        } else if (payload.type === "leave") {
          dragActive.value = false;
        }
      });
    } catch {
      // Native drag-and-drop is best-effort if the window event bridge is unavailable.
    }
  }

  async function addPdfToLibrary(): Promise<void> {
    if (library.importing || duplicatePrompt.value) return;
    try {
      const path = await pickPdfFile(t("library.addPdfTitle"));
      if (!path) return;
      const outcome = await runPdfImport(path, null, library.collectionId);
      if (outcome.canceled) return;
      showImportSuccessToast(outcome);
    } catch (error) {
      ui.showToast(t("library.pdfImportFailed", { error: errorMessage(error) }), true);
    }
  }

  async function addPdfToPaper(paper: LibraryPaperItem): Promise<void> {
    if (library.importing) return;
    try {
      const path = await pickPdfFile(t("library.addPdfToPaperTitle", { title: paper.title }));
      if (!path) return;
      await library.importPdf(path, paper.id, library.collectionId);
      ui.showToast(t("library.pdfAddedToPaper", { title: paper.title }));
    } catch (error) {
      ui.showToast(t("library.pdfImportFailed", { error: errorMessage(error) }), true);
    }
  }

  watch(() => route.name, (name) => {
    if (name !== "library") dragActive.value = false;
  });

  onMounted(() => {
    void attachDragDropListener();
  });

  onBeforeUnmount(() => {
    unlistenDragDrop?.();
    unlistenDragDrop = undefined;
  });

  return {
    duplicatePrompt,
    duplicateBusy,
    dragActive,
    dropQueue,
    confirmDuplicateDecision,
    cancelDuplicateDecision,
    jumpFromDuplicate,
    addPdfToLibrary,
    addPdfToPaper,
  };
}
