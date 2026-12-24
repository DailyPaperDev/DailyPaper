<script lang="ts">
import { localEngine } from "@embedpdf/engine";
import { interactionPlugin } from "@embedpdf/vue/interaction";
import { renderPlugin } from "@embedpdf/vue/render";
import { selectionPlugin } from "@embedpdf/vue/selection";
import { stagePlugin } from "@embedpdf/vue/stage";

// Shared across viewer opens; <Viewer> borrows the engine and its kernel is torn down on close.
const engine = localEngine();
const plugins = [
  stagePlugin({
    zoomAlign: { x: "start", y: "start" },
    responsive: [{
      name: "compact",
      when: { maxWidth: 600 },
      settings: { padding: { top: 12, right: 20, bottom: 12, left: 12 } },
    }],
  }),
  renderPlugin(),
  interactionPlugin(),
  selectionPlugin(),
];
</script>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from "vue";
import { useRoute } from "vue-router";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { DocumentGate, Viewer } from "@embedpdf/vue/runtime";
import type { Kernel, OpenInput } from "@embedpdf/vue/runtime";
import { RenderLayer, RenderToken, type RenderCapability } from "@embedpdf/vue/render";
import PdfPageInput from "./PdfPageInput.vue";
import PdfToolbarControls from "./PdfToolbarControls.vue";
import { SelectionHandles, SelectionLayer, SelectionMenu, SelectionToken } from "@embedpdf/vue/selection";
import type { SelectionCapability } from "@embedpdf/vue/selection";
import { Scrollbar, Stage, StageToken } from "@embedpdf/vue/stage";
import type { StageCapability } from "@embedpdf/vue/stage";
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
} from "../../domain/pdfAnnotations";
import { currentRouteTarget, useRouteWriter } from "../../composables/useUrlQuery";
import { usePdfMarkColor } from "../../composables/usePdfMarkColor";
import { usePdfNotes } from "../../composables/usePdfNotes";
import { errorMessage, formatBytes, iconSvg, readStorage, writeStorage } from "../../domain";
import {
  parsePdfAnchorX,
  parsePdfAnchorY,
  parsePdfAnnotationId,
  parsePdfFitWidth,
  parsePdfNotes,
  parsePdfPage,
  parsePdfPaperId,
  parsePdfZoomPercent,
} from "../../domain/urlState";
import {
  getPdfMetadataApi,
  openPdfWindowApi,
  readLocalPdfBytes,
  restorePdfWindowApi,
} from "../../services/pdf";
import { useContentStore } from "../../stores/content";
import { usePdfStore } from "../../stores/pdf";
import { useUiStore } from "../../stores/ui";
import { useI18n } from "vue-i18n";
import type { PdfPendingRestore } from "../../stores/ui";
import type {
  PdfAnnotation,
  PdfAnnotationKind,
  PdfAnnotationPage,
  PdfMetadataResponse,
  PdfWindowViewState,
} from "../../types/api";

type MarkAction = PdfAnnotationKind | "note";

interface SelectionPayload {
  pages: PdfAnnotationPage[];
  quote: string;
}

const MAX_QUOTE_LENGTH = 4000;
const SCROLLBAR_MIN_THUMB = 36;
const THUMBNAIL_STORAGE_KEY = "dailypaper.pdfThumbnailWidth";
const THUMBNAIL_DEFAULT_WIDTH = 180;
const THUMBNAIL_MIN_WIDTH = 96;
const THUMBNAIL_MAX_WIDTH = 360;
const THUMBNAIL_HIDE_THRESHOLD = THUMBNAIL_MIN_WIDTH;
const THUMBNAIL_WORKERS = 2;

const props = withDefaults(defineProps<{ standalone?: boolean; paperId?: string; active?: boolean }>(), {
  standalone: false,
  active: true,
});
const currentWindow = getCurrentWindow();

function isNarrowScreen(): boolean {
  return window.matchMedia("(max-width: 900px)").matches;
}

const route = useRoute();
const urlWriter = useRouteWriter();
const ui = useUiStore();
const content = useContentStore();
const pdf = usePdfStore();
const { t } = useI18n();

const paperId = computed(() => props.paperId ?? ui.pdfViewerId);
const activePaperId = ref<string | null>(null);
const attachmentId = computed<string | null>(() => (
  paperId.value ? ui.pdfAttachmentFor(paperId.value) : null
));
const overlayVisible = computed(() => props.standalone || props.active);
const rootRef = ref<HTMLElement | null>(null);
const paperAnnotations = computed(() => pdf.annotationsFor(activePaperId.value));
const paperAnnotationsLoading = computed(() => pdf.annotationsLoadingFor(activePaperId.value));
const paperAnnotationsError = computed(() => pdf.annotationsErrorFor(activePaperId.value));
const documentId = computed(() => (activePaperId.value
  ? `dailypaper-${activePaperId.value}-${attachmentId.value || "local"}`
  : "dailypaper"));

function domId(name: string): string | undefined {
  return overlayVisible.value ? name : undefined;
}
const paper = computed(() => paperId.value ? content.paperById(paperId.value) : null);
const title = computed(() => (
  paper.value?.shortTitle
  || paper.value?.title
  || (paperId.value ? content.paperTitle(paperId.value) : "")
  || t("pdfViewer.localPdf")
));
const desktopPdfBlobUrl = ref("");
const url = computed(() => (paperId.value ? desktopPdfBlobUrl.value : ""));

const {
  markColor,
  activeMarkColor,
  overlayStyle,
  colorPaletteOpen,
  colorPaletteBelow,
  colorPickerRef,
  colorTriggerRef,
  closeColorPalette,
  onColorTriggerClick,
  onColorPickerPointerEnter,
  onColorPickerPointerLeave,
  onColorPickerFocusOut,
  onColorPickerKeydown,
  chooseMarkColor,
} = usePdfMarkColor();
const notesOpen = ref(false);
const infoOpen = ref(false);
const pdfMetadata = ref<PdfMetadataResponse | null>(null);
const metadataLoading = ref(false);
const metadataError = ref("");
let metadataRequest = 0;
const selectedId = ref<string | null>(null);
const editingNoteId = ref<string | null>(null);
const creating = ref(false);
const deletingIds = reactive(new Set<string>());
const fullscreen = ref(false);
const fullscreenBusy = ref(false);
const immersiveToolbarVisible = ref(true);
const detaching = ref(false);
const restoring = ref(false);
const movingPdfWindow = computed(() => detaching.value || restoring.value);
let toolbarHideTimer: number | undefined;
let toolbarPointerInside = false;
let toolbarFocused = false;
let unlistenResized: (() => void) | undefined;
let unlistenCloseRequested: (() => void) | undefined;
const {
  draftNotes,
  savedNotice,
  syncDrafts,
  clearNoteState,
  flushNote,
  onNoteInput,
  flushAllNotes,
  flushAllNotesComplete,
  cancelPendingNote,
  removeNoteState,
  seedCreatedNote,
} = usePdfNotes({
  targetPaperId: () => activePaperId.value,
  annotations: () => paperAnnotations.value,
  updateAnnotation: (paperId, annotationId, patch) => pdf.updateAnnotation(paperId, annotationId, patch),
  onSaveError: (message) => ui.showToast(t("pdfViewer.saveNoteFailed", { error: message }), true),
});

const page = ref(0);
const zoom = ref<number | undefined>(undefined);
const toolbar = reactive({
  ready: false,
  pageCount: 0,
  zoomLevel: 1,
  zoomMode: "",
});

const shellRef = ref<HTMLElement | null>(null);
const thumbnailsListRef = ref<HTMLElement | null>(null);
const thumbnails = ref<Record<number, string>>({});
const thumbnailsHidden = ref(false);
const thumbnailWidth = ref(initialThumbnailWidth());
let thumbnailSession = 0;
let thumbnailRevokers: Array<() => void> = [];
let thumbnailResizeDragging = false;

function initialThumbnailWidth(): number {
  const stored = Number(readStorage(THUMBNAIL_STORAGE_KEY));
  if (Number.isFinite(stored) && stored > 0) {
    return Math.min(THUMBNAIL_MAX_WIDTH, Math.max(THUMBNAIL_MIN_WIDTH, Math.round(stored)));
  }
  return THUMBNAIL_DEFAULT_WIDTH;
}

function clearThumbnails(): void {
  thumbnailSession += 1;
  for (const revoke of thumbnailRevokers) {
    try {
      revoke();
    } catch {
      // Revoking an already released object URL is harmless.
    }
  }
  thumbnailRevokers = [];
  thumbnails.value = {};
}

async function generateThumbnails(): Promise<void> {
  clearThumbnails();
  const session = thumbnailSession;
  const kernel = kernelRef.value;
  if (!kernel || !activePaperId.value) return;
  let render: RenderCapability | null = null;
  try {
    render = kernel.tryCapability(RenderToken, documentId.value);
  } catch {
    return;
  }
  if (!render) return;
  const renderCap = render;
  const total = toolbar.pageCount;
  let cursor = 0;
  const worker = async (): Promise<void> => {
    while (session === thumbnailSession) {
      const index = cursor;
      cursor += 1;
      if (index >= total) return;
      try {
        const image = await renderCap.renderThumbnail(index);
        const object = await image.objectUrl();
        if (session !== thumbnailSession) {
          object.revoke();
          return;
        }
        thumbnailRevokers.push(() => object.revoke());
        thumbnails.value = { ...thumbnails.value, [index]: object.url };
      } catch {
        // Keep placeholders for pages that cannot be rendered.
      }
    }
  };
  await Promise.all(
    Array.from({ length: Math.min(THUMBNAIL_WORKERS, total) }, () => worker()),
  );
}

function startThumbnailResize(event: PointerEvent): void {
  if (event.button !== 0) return;
  event.preventDefault();
  thumbnailResizeDragging = true;
  document.documentElement.classList.add("pdf-thumbnail-resizing");
  window.addEventListener("pointermove", onThumbnailResizeMove);
  window.addEventListener("pointerup", stopThumbnailResize);
  window.addEventListener("pointercancel", stopThumbnailResize);
}

function onThumbnailResizeMove(event: PointerEvent): void {
  if (!thumbnailResizeDragging) return;
  const rect = shellRef.value?.getBoundingClientRect();
  if (!rect) return;
  const raw = event.clientX - rect.left;
  if (raw < THUMBNAIL_HIDE_THRESHOLD) {
    thumbnailsHidden.value = true;
    return;
  }
  thumbnailsHidden.value = false;
  thumbnailWidth.value = Math.min(
    THUMBNAIL_MAX_WIDTH,
    Math.max(THUMBNAIL_MIN_WIDTH, Math.round(raw)),
  );
}

function stopThumbnailResize(): void {
  if (!thumbnailResizeDragging) return;
  thumbnailResizeDragging = false;
  document.documentElement.classList.remove("pdf-thumbnail-resizing");
  window.removeEventListener("pointermove", onThumbnailResizeMove);
  window.removeEventListener("pointerup", stopThumbnailResize);
  window.removeEventListener("pointercancel", stopThumbnailResize);
  writeStorage(THUMBNAIL_STORAGE_KEY, String(thumbnailWidth.value));
}

function resetThumbnailWidth(): void {
  thumbnailsHidden.value = false;
  thumbnailWidth.value = THUMBNAIL_DEFAULT_WIDTH;
  writeStorage(THUMBNAIL_STORAGE_KEY, String(THUMBNAIL_DEFAULT_WIDTH));
}

function revealThumbnails(): void {
  thumbnailsHidden.value = false;
  writeStorage(THUMBNAIL_STORAGE_KEY, String(thumbnailWidth.value));
}

interface PdfRouteViewState {
  page: number | null;
  zoomPercent: number | null;
  fit: boolean;
  notes: boolean | null;
  annotationId: string | null;
  anchorX: number | null;
  anchorY: number | null;
}

function emptyPdfViewState(): PdfRouteViewState {
  return {
    page: null,
    zoomPercent: null,
    fit: false,
    notes: null,
    annotationId: null,
    anchorX: null,
    anchorY: null,
  };
}

function readRouteView(paperId: string | null): PdfRouteViewState {
  if (!paperId || parsePdfPaperId(route.query) !== paperId) return emptyPdfViewState();
  return {
    page: parsePdfPage(route.query),
    zoomPercent: parsePdfZoomPercent(route.query),
    fit: parsePdfFitWidth(route.query),
    notes: parsePdfNotes(route.query),
    annotationId: parsePdfAnnotationId(route.query),
    anchorX: parsePdfAnchorX(route.query),
    anchorY: parsePdfAnchorY(route.query),
  };
}

function restoredToViewState(restored: PdfPendingRestore): PdfRouteViewState {
  return {
    page: restored.page,
    zoomPercent: restored.zoomPercent,
    fit: restored.fitWidth,
    notes: restored.notesOpen,
    annotationId: restored.annotationId,
    anchorX: restored.anchorX,
    anchorY: restored.anchorY,
  };
}

let pendingView: PdfRouteViewState = emptyPdfViewState();
let pendingAnnotationId: string | null = null;
let viewRestored = false;

const kernelRef = ref<Kernel | null>(null);
let unsubscribeKernel: (() => void) | null = null;
const viewerSessionKey = ref(0);
const nativeFallback = ref(false);
const loadFailure = ref("");
let selectionStash: Promise<SelectionPayload | null> | null = null;

const zoomPercent = computed(() => Math.round((typeof zoom.value === "number" ? zoom.value : toolbar.zoomLevel) * 100));

interface MetadataRow {
  key: string;
  label: string;
  value: string;
}

const metadataRows = computed<MetadataRow[]>(() => {
  const info = pdfMetadata.value;
  if (!info) return [];
  const rows: MetadataRow[] = [];
  const add = (key: string, label: string, value: string | null | undefined): void => {
    const text = value?.trim();
    if (text) rows.push({ key, label, value: text });
  };
  add("title", t("pdfViewer.metadata.title"), info.title);
  add("author", t("pdfViewer.metadata.author"), info.author);
  add("subject", t("pdfViewer.metadata.subject"), info.subject);
  add("keywords", t("pdfViewer.metadata.keywords"), info.keywords);
  add("creator", t("pdfViewer.metadata.creator"), info.creator);
  add("producer", t("pdfViewer.metadata.producer"), info.producer);
  add("creationDate", t("pdfViewer.metadata.creationDate"), info.creationDate);
  add("modificationDate", t("pdfViewer.metadata.modificationDate"), info.modificationDate);
  rows.push({ key: "pageCount", label: t("pdfViewer.metadata.pageCount"), value: String(info.pageCount) });
  rows.push({ key: "fileSize", label: t("pdfViewer.metadata.fileSize"), value: formatBytes(info.fileSize) });
  add("fileName", t("pdfViewer.metadata.fileName"), info.fileName);
  return rows;
});
const metadataHasDocumentFields = computed(() => {
  const info = pdfMetadata.value;
  if (!info) return false;
  return [
    info.title,
    info.author,
    info.subject,
    info.keywords,
    info.creator,
    info.producer,
    info.creationDate,
    info.modificationDate,
  ].some((value) => Boolean(value?.trim()));
});

const initialDocuments = [{ source: loadPdfSource }];

function clearDesktopPdfBlobUrl(): void {
  if (desktopPdfBlobUrl.value) {
    URL.revokeObjectURL(desktopPdfBlobUrl.value);
    desktopPdfBlobUrl.value = "";
  }
}

function setDesktopPdfBlobUrl(bytes: Uint8Array): void {
  clearDesktopPdfBlobUrl();
  const buffer = bytes.buffer.slice(
    bytes.byteOffset,
    bytes.byteOffset + bytes.byteLength,
  ) as ArrayBuffer;
  desktopPdfBlobUrl.value = URL.createObjectURL(new Blob([buffer], { type: "application/pdf" }));
}

async function loadPdfSource(signal: AbortSignal): Promise<OpenInput> {
  loadFailure.value = "";
  const id = activePaperId.value;
  if (!id) throw new Error(t("pdfViewer.noPaperError"));
  try {
    const bytes = await readLocalPdfBytes(id, signal, attachmentId.value);
    if (signal.aborted) {
      const error = new Error("Aborted");
      error.name = "AbortError";
      throw error;
    }
    if (bytes.byteLength < 5 || String.fromCharCode(...bytes.slice(0, 5)) !== "%PDF-") {
      throw new Error(t("pdfViewer.invalidPdf"));
    }
    setDesktopPdfBlobUrl(bytes);
    return { kind: "bytes", id: documentId.value, bytes };
  } catch (error) {
    if (signal.aborted) throw error;
    loadFailure.value = errorMessage(error);
    throw error;
  }
}

function teardownViewerBinding(): void {
  if (unsubscribeKernel) {
    unsubscribeKernel();
    unsubscribeKernel = null;
  }
  kernelRef.value = null;
}

function noteDraftValue(annotation: PdfAnnotation): string {
  return draftNotes[annotation.id] ?? annotation.note;
}

function hasNote(annotation: PdfAnnotation): boolean {
  return Boolean(noteDraftValue(annotation).trim());
}

function showNoteInput(annotation: PdfAnnotation): boolean {
  return hasNote(annotation) || editingNoteId.value === annotation.id;
}

function scrollNoteCardIntoView(annotationId: string): void {
  const card = rootRef.value?.querySelector<HTMLElement>(
    `.pdf-notes-list .pdf-note-card[data-annotation-id="${annotationId}"]`,
  );
  card?.scrollIntoView({ block: "nearest", behavior: "smooth" });
}

function focusNoteEditor(annotationId: string): void {
  const editor = rootRef.value?.querySelector<HTMLTextAreaElement>(
    `[data-note-id="${annotationId}"]`,
  ) ?? null;
  editor?.focus();
  editor?.scrollIntoView({ block: "nearest" });
  const card = editor?.closest(".pdf-note-card") as HTMLElement | null;
  card?.scrollIntoView({ block: "nearest" });
}

function startNoteEdit(annotation: PdfAnnotation): void {
  editingNoteId.value = annotation.id;
  if (!(annotation.id in draftNotes)) draftNotes[annotation.id] = annotation.note;
  void nextTick(() => focusNoteEditor(annotation.id));
}

function onNoteBlur(annotation: PdfAnnotation): void {
  flushNote(annotation);
  if (!hasNote(annotation)) editingNoteId.value = null;
}

function focusAnnotation(annotation: PdfAnnotation, editNote = false, pageIndex?: number): void {
  selectedId.value = annotation.id;
  if (isNarrowScreen()) notesOpen.value = true;
  const stage = getStage();
  const targetPage = pageIndex ?? annotationPages(annotation)[0]?.pageIndex ?? annotation.pageIndex;
  const rect = annotationRevealRect(annotation, targetPage);
  if (stage) {
    if (rect) {
      stage.reveal(targetPage, { rect, align: { x: "center", y: "center" }, zoom: "keep", behavior: "smooth" });
    } else {
      stage.goToPage(targetPage);
    }
  }
  if (editNote) {
    notesOpen.value = true;
    if (!showNoteInput(annotation)) startNoteEdit(annotation);
    else void nextTick(() => focusNoteEditor(annotation.id));
  }
}

function openAnnotationNote(annotation: PdfAnnotation, pageIndex?: number): void {
  focusAnnotation(annotation, false, pageIndex);
  notesOpen.value = true;
  void nextTick(() => scrollNoteCardIntoView(annotation.id));
}

async function deleteAnnotation(annotation: PdfAnnotation): Promise<void> {
  const target = activePaperId.value;
  if (!target || deletingIds.has(annotation.id)) return;
  cancelPendingNote(annotation.id);
  deletingIds.add(annotation.id);
  try {
    await pdf.deleteAnnotation(target, annotation.id);
    removeNoteState(annotation.id);
    if (selectedId.value === annotation.id) selectedId.value = null;
    if (editingNoteId.value === annotation.id) editingNoteId.value = null;
    ui.showToast(t("pdfViewer.deleteAnnotationSuccess"));
  } catch (error) {
    ui.showToast(t("pdfViewer.deleteAnnotationFailed", { error: errorMessage(error) }), true);
  } finally {
    deletingIds.delete(annotation.id);
  }
}

function toggleNotes(): void {
  notesOpen.value = !notesOpen.value;
}

function resetMetadataState(): void {
  metadataRequest += 1;
  infoOpen.value = false;
  pdfMetadata.value = null;
  metadataLoading.value = false;
  metadataError.value = "";
}

async function loadMetadata(): Promise<void> {
  const target = activePaperId.value;
  if (!target) return;
  const targetAttachment = attachmentId.value;
  const request = ++metadataRequest;
  metadataLoading.value = true;
  metadataError.value = "";
  try {
    const result = await getPdfMetadataApi(target, targetAttachment);
    if (
      request !== metadataRequest
      || activePaperId.value !== target
      || attachmentId.value !== targetAttachment
    ) return;
    pdfMetadata.value = result;
  } catch (error) {
    if (
      request !== metadataRequest
      || activePaperId.value !== target
      || attachmentId.value !== targetAttachment
    ) return;
    metadataError.value = t("pdfViewer.metadata.failed", { error: errorMessage(error) });
  } finally {
    if (request === metadataRequest) metadataLoading.value = false;
  }
}

function toggleMetadata(): void {
  infoOpen.value = !infoOpen.value;
  if (infoOpen.value && !pdfMetadata.value && !metadataLoading.value) {
    void loadMetadata();
  }
}

function closeMetadata(): void {
  infoOpen.value = false;
}

function getStage(): StageCapability | null {
  const kernel = kernelRef.value;
  const docId = documentId.value;
  if (!kernel || !activePaperId.value) return null;
  return kernel.tryCapability(StageToken, docId);
}

function getSelection(): SelectionCapability | null {
  const kernel = kernelRef.value;
  if (!kernel || !activePaperId.value) return null;
  return kernel.tryCapability(SelectionToken, documentId.value);
}

function refreshDocState(): void {
  const kernel = kernelRef.value;
  if (!kernel) return;
  const doc = kernel.documents.getActive();
  if (!doc || doc.id !== documentId.value || doc.status !== "ready") {
    toolbar.ready = false;
    toolbar.pageCount = 0;
    return;
  }
  const stage = kernel.tryCapability(StageToken, documentId.value);
  toolbar.ready = true;
  toolbar.pageCount = doc.pageCount || (stage ? stage.getPageCount() : 0);
  if (stage) {
    toolbar.zoomLevel = stage.getZoomLevel();
    toolbar.zoomMode = stage.getZoomMode();
    const currentZoom = stage.getZoomLevel();
    if (typeof zoom.value === "number" && zoom.value !== currentZoom) zoom.value = currentZoom;
    const currentPage = stage.getCurrentPageIndex();
    if (page.value !== currentPage) page.value = currentPage;
  }
  applyPendingView();
}

function applyPendingView(): void {
  if (viewRestored || !toolbar.ready) return;
  const stage = getStage();
  if (!stage || !activePaperId.value) return;
  viewRestored = true;
  const wanted = pendingView;
  let targetPage: number | null = null;
  if (wanted.page !== null) {
    targetPage = Math.max(0, Math.min(Math.max(0, toolbar.pageCount - 1), wanted.page - 1));
  } else if (wanted.annotationId) {
    const annotation = paperAnnotations.value.find((item) => item.id === wanted.annotationId);
    if (annotation) targetPage = annotationPages(annotation)[0]?.pageIndex ?? annotation.pageIndex;
  }
  if (wanted.anchorX !== null && wanted.anchorY !== null && targetPage !== null) {
    const zoom = wanted.fit
      ? { mode: "fit-width" as const }
      : { level: (wanted.zoomPercent ?? 100) / 100 };
    stage.goToPage(targetPage, {
      behavior: "instant",
      viewpoint: {
        anchor: {
          pageIndex: targetPage,
          fractionX: wanted.anchorX,
          fractionY: wanted.anchorY,
        },
        zoom,
      },
    });
  } else {
    if (wanted.fit) stage.fitWidth();
    else if (wanted.zoomPercent !== null) stage.zoomTo(wanted.zoomPercent / 100);
    if (targetPage !== null) stage.goToPage(targetPage);
  }
  window.requestAnimationFrame(refreshDocState);
}

function onViewerReady(kernel: Kernel): void {
  teardownViewerBinding();
  kernelRef.value = kernel;
  unsubscribeKernel = kernel.subscribe(refreshDocState);
  refreshDocState();
}

function goToPage(index: number): void {
  const stage = getStage();
  if (!stage) return;
  const clamped = Math.max(0, Math.min(Math.max(0, toolbar.pageCount - 1), index));
  stage.goToPage(clamped);
  window.requestAnimationFrame(refreshDocState);
}

function zoomIn(): void {
  const stage = getStage();
  if (!stage) return;
  stage.zoomIn();
  window.requestAnimationFrame(refreshDocState);
}

function zoomOut(): void {
  const stage = getStage();
  if (!stage) return;
  stage.zoomOut();
  window.requestAnimationFrame(refreshDocState);
}

function resetZoom(): void {
  const stage = getStage();
  if (!stage) return;
  stage.zoomTo(1);
  window.requestAnimationFrame(refreshDocState);
}

function fitWidth(): void {
  const stage = getStage();
  if (!stage) return;
  stage.fitWidth();
  window.requestAnimationFrame(refreshDocState);
}

function scrollViewer(deltaY: number): void {
  const stage = getStage();
  if (!stage) return;
  stage.scrollBy({ top: deltaY, behavior: "smooth" });
  window.requestAnimationFrame(refreshDocState);
}

function retryViewer(): void {
  flushAllNotes();
  teardownViewerBinding();
  nativeFallback.value = false;
  loadFailure.value = "";
  toolbar.ready = false;
  toolbar.pageCount = 0;
  selectedId.value = null;
  editingNoteId.value = null;
  pendingView = readRouteView(activePaperId.value);
  pendingAnnotationId = pendingView.annotationId;
  viewRestored = false;
  clearThumbnails();
  viewerSessionKey.value += 1;
  if (activePaperId.value) void pdf.loadAnnotations(activePaperId.value);
}

function reloadAnnotations(): void {
  if (activePaperId.value) void pdf.loadAnnotations(activePaperId.value);
}

function syncImmersiveTitlebar(): void {
  document.documentElement.classList.toggle(
    "pdf-titlebar-visible",
    props.standalone && fullscreen.value && immersiveToolbarVisible.value,
  );
}

function clearToolbarHideTimer(): void {
  if (toolbarHideTimer !== undefined) {
    window.clearTimeout(toolbarHideTimer);
    toolbarHideTimer = undefined;
  }
}

function ensureToolbarHideScheduled(delay: number): void {
  if (toolbarHideTimer !== undefined) return;
  toolbarHideTimer = window.setTimeout(() => {
    toolbarHideTimer = undefined;
    if (!fullscreen.value || toolbarPointerInside || toolbarFocused) return;
    immersiveToolbarVisible.value = false;
    syncImmersiveTitlebar();
  }, delay);
}

function revealImmersiveToolbar(delay = 2600): void {
  clearToolbarHideTimer();
  immersiveToolbarVisible.value = true;
  syncImmersiveTitlebar();
  if (delay > 0) ensureToolbarHideScheduled(delay);
}

function applyFullscreenState(active: boolean, announce = false): void {
  const changed = fullscreen.value !== active;
  fullscreen.value = active;
  document.documentElement.classList.toggle("pdf-immersive", active);
  if (active) {
    if (changed || announce) revealImmersiveToolbar(2600);
  } else {
    clearToolbarHideTimer();
    immersiveToolbarVisible.value = true;
    toolbarPointerInside = false;
    toolbarFocused = false;
  }
  syncImmersiveTitlebar();
}

async function refreshFullscreenState(): Promise<void> {
  if (!overlayVisible.value) return;
  try {
    const active = await currentWindow.isFullscreen();
    if (active !== fullscreen.value) applyFullscreenState(active);
  } catch {
    // Fullscreen state queries are best-effort; the toggle button remains usable.
  }
}

async function setWindowFullscreen(active: boolean, announce = false): Promise<void> {
  if (fullscreenBusy.value) return;
  fullscreenBusy.value = true;
  try {
    await currentWindow.setFullscreen(active);
    applyFullscreenState(active, announce);
  } catch (error) {
    ui.showToast(t(active ? "pdfViewer.enterFullscreenFailed" : "pdfViewer.exitFullscreenFailed", { error: errorMessage(error) }), true);
  } finally {
    fullscreenBusy.value = false;
  }
}

async function toggleFullscreen(): Promise<void> {
  await setWindowFullscreen(!fullscreen.value, true);
}

async function exitFullscreenIfNeeded(): Promise<void> {
  if (!fullscreen.value && !document.documentElement.classList.contains("pdf-immersive")) return;
  clearToolbarHideTimer();
  try {
    await currentWindow.setFullscreen(false);
  } catch {
    // Continue restoring local immersive UI even if the platform rejects the change.
  }
  applyFullscreenState(false);
}

function onOverlayPointerMove(event: PointerEvent): void {
  if (!fullscreen.value) return;
  if (event.clientY <= 72) {
    clearToolbarHideTimer();
    immersiveToolbarVisible.value = true;
    syncImmersiveTitlebar();
    return;
  }
  if (immersiveToolbarVisible.value && !toolbarPointerInside && !toolbarFocused) {
    ensureToolbarHideScheduled(1200);
  }
}

function onToolbarPointerEnter(): void {
  if (!fullscreen.value) return;
  toolbarPointerInside = true;
  clearToolbarHideTimer();
  immersiveToolbarVisible.value = true;
  syncImmersiveTitlebar();
}

function onToolbarPointerLeave(): void {
  toolbarPointerInside = false;
  if (fullscreen.value) ensureToolbarHideScheduled(1000);
}

function onToolbarFocusIn(): void {
  if (!fullscreen.value) return;
  toolbarFocused = true;
  clearToolbarHideTimer();
  immersiveToolbarVisible.value = true;
  syncImmersiveTitlebar();
}

function onToolbarFocusOut(event: FocusEvent): void {
  const container = event.currentTarget;
  const next = event.relatedTarget;
  if (container instanceof HTMLElement && next instanceof Node && container.contains(next)) return;
  toolbarFocused = false;
  if (fullscreen.value) ensureToolbarHideScheduled(1000);
}

function onDocumentFocusIn(event: FocusEvent): void {
  if (!fullscreen.value || !props.standalone) return;
  const target = event.target;
  if (!(target instanceof Element) || !target.closest("#desktop-titlebar")) return;
  toolbarFocused = true;
  clearToolbarHideTimer();
  immersiveToolbarVisible.value = true;
  syncImmersiveTitlebar();
}

function onDocumentFocusOut(event: FocusEvent): void {
  if (!fullscreen.value || !props.standalone) return;
  const next = event.relatedTarget;
  if (next instanceof Element && next.closest("#desktop-titlebar")) return;
  toolbarFocused = false;
  ensureToolbarHideScheduled(1000);
}

function currentWindowViewState(): PdfWindowViewState {
  const stage = getStage();
  let pageNumber = page.value + 1;
  let anchorX: number | null = null;
  let anchorY: number | null = null;
  if (stage) {
    try {
      const anchor = stage.getViewpoint().anchor;
      pageNumber = anchor.pageIndex + 1;
      anchorX = anchor.fractionX;
      anchorY = anchor.fractionY;
    } catch {
      // Keep page/zoom state even if the viewpoint query is unavailable.
    }
  }
  return {
    page: pageNumber,
    zoomPercent: Math.round(toolbar.zoomLevel * 100),
    fitWidth: toolbar.zoomMode === "fit-width",
    notesOpen: notesOpen.value,
    annotationId: selectedId.value,
    anchorX,
    anchorY,
    attachmentId: attachmentId.value,
  };
}

async function detachToWindow(): Promise<void> {
  if (props.standalone || detaching.value) return;
  const target = activePaperId.value;
  if (!target) return;
  detaching.value = true;
  try {
    await flushAllNotesComplete();
    const view = currentWindowViewState();
    const windowTitle = paper.value?.title || paper.value?.shortTitle || title.value;
    await openPdfWindowApi(target, windowTitle, view);
    await exitFullscreenIfNeeded();
    ui.closePdfTab(target);
    ui.showToast(t("pdfViewer.detached"));
  } catch (error) {
    ui.showToast(t("pdfViewer.detachFailed", { error: errorMessage(error) }), true);
  } finally {
    detaching.value = false;
  }
}

async function restoreToMainWindow(): Promise<void> {
  if (!props.standalone || restoring.value) return;
  const target = activePaperId.value;
  if (!target) return;
  restoring.value = true;
  try {
    await flushAllNotesComplete();
    const view = currentWindowViewState();
    await exitFullscreenIfNeeded();
    await restorePdfWindowApi(target, view);
    await currentWindow.close();
  } catch (error) {
    ui.showToast(t("pdfViewer.restoreFailed", { error: errorMessage(error) }), true);
  } finally {
    restoring.value = false;
  }
}

async function togglePdfWindow(): Promise<void> {
  if (props.standalone) {
    await restoreToMainWindow();
    return;
  }
  await detachToWindow();
}

async function close(): Promise<void> {
  if (props.standalone) {
    await flushAllNotesComplete();
    try {
      await currentWindow.close();
    } catch (error) {
      ui.showToast(t("pdfViewer.closeFailed", { error: errorMessage(error) }), true);
    }
    return;
  }
  await exitFullscreenIfNeeded();
  flushAllNotes();
  ui.closePdfViewer();
}

async function captureSelectionPayload(): Promise<SelectionPayload | null> {
  const kernel = kernelRef.value;
  if (!kernel || !activePaperId.value) return null;
  const selection = getSelection();
  if (!selection || !selection.hasSelection()) return null;
  const snapshot = selection.getSnapshot();
  const pages: PdfAnnotationPage[] = [];
  const byPage = new Map<number, number[][]>();
  for (const entry of snapshot.pages) {
    if (!entry.segments.length) continue;
    const pageIndex = kernel.documents.getPageIndex(entry.page, documentId.value);
    if (pageIndex < 0) continue;
    const quads = entry.segments
      .map((segment) => quadNumbers(segment.quad))
      .filter((quad) => quad.length === 8);
    if (!quads.length) continue;
    const existing = byPage.get(pageIndex);
    if (existing) existing.push(...quads);
    else {
      const collected = [...quads];
      byPage.set(pageIndex, collected);
      pages.push({ pageIndex, quads: collected });
    }
  }
  pages.sort((left, right) => left.pageIndex - right.pageIndex);
  if (!pages.length) return null;
  let quote = "";
  try {
    quote = (await selection.readText()).trim();
  } catch {
    quote = "";
  }
  if (quote.length > MAX_QUOTE_LENGTH) quote = quote.slice(0, MAX_QUOTE_LENGTH);
  return { pages, quote };
}

function stashSelection(): void {
  if (creating.value) return;
  const selection = getSelection();
  if (!selection || !selection.hasSelection()) return;
  selectionStash = captureSelectionPayload();
}

async function markSelection(action: MarkAction): Promise<void> {
  if (creating.value) return;
  colorPaletteOpen.value = false;
  creating.value = true;
  const pending = selectionStash;
  selectionStash = null;
  try {
    const payload = await (pending ?? captureSelectionPayload());
    if (!payload) return;
    const target = activePaperId.value;
    if (!target) return;
    const kind: PdfAnnotationKind = action === "note" ? "highlight" : action;
    const created = await pdf.createAnnotation(target, {
      pages: payload.pages,
      kind,
      color: markColor.value,
      quote: payload.quote,
      note: "",
    });
    getSelection()?.clear();
    selectedId.value = created.id;
    seedCreatedNote(created);
    if (action === "note") {
      notesOpen.value = true;
      editingNoteId.value = created.id;
    }
    await nextTick();
    if (action === "note") {
      focusNoteEditor(created.id);
    } else {
      ui.showToast(t("pdfViewer.addedMark", { kind: pdfKindLabel(created.kind) }));
    }
  } catch (error) {
    ui.showToast(t("pdfViewer.addAnnotationFailed", { error: errorMessage(error) }), true);
  } finally {
    creating.value = false;
  }
}

const quadPolygon = annotationQuadPolygon;
const markLines = annotationMarkLines;
const noteBadgeTransform = annotationNoteBadgeTransform;

watch(
  () => [toolbar.ready, toolbar.pageCount, kernelRef.value, activePaperId.value] as const,
  () => {
    if (!toolbar.ready || !kernelRef.value || !activePaperId.value || toolbar.pageCount < 1) return;
    void generateThumbnails();
  },
);

watch(page, async (current) => {
  await nextTick();
  const list = thumbnailsListRef.value;
  const item = list?.querySelector<HTMLElement>(`[data-thumbnail-page="${current}"]`);
  if (item && list) {
    const top = item.offsetTop;
    const bottom = top + item.offsetHeight;
    if (top < list.scrollTop) list.scrollTop = top;
    else if (bottom > list.scrollTop + list.clientHeight) {
      list.scrollTop = bottom - list.clientHeight;
    }
  }
});

const activeSourceKey = computed(() => `${paperId.value || ""}::${attachmentId.value || ""}`);

watch(activeSourceKey, () => {
  const id = paperId.value;
  // Persist pending notes for the previous tab before switching active source.
  flushAllNotes();
  resetMetadataState();
  clearDesktopPdfBlobUrl();
  clearThumbnails();
  thumbnailsHidden.value = false;
  closeColorPalette();
  teardownViewerBinding();
  clearNoteState();
  selectedId.value = null;
  editingNoteId.value = null;
  nativeFallback.value = false;
  loadFailure.value = "";
  toolbar.ready = false;
  toolbar.pageCount = 0;
  toolbar.zoomLevel = 1;
  toolbar.zoomMode = "";
  page.value = 0;
  zoom.value = undefined;
  activePaperId.value = id;
  viewerSessionKey.value += 1;
  const restored = id ? ui.takePendingPdfRestore(id) : null;
  const initialView = restored ? restoredToViewState(restored) : readRouteView(id);
  pendingView = initialView;
  pendingAnnotationId = initialView.annotationId;
  viewRestored = false;
  if (id) {
    notesOpen.value = initialView.notes ?? false;
    void pdf.loadAnnotations(id);
  } else {
    notesOpen.value = false;
    pendingView = emptyPdfViewState();
    pendingAnnotationId = null;
    viewRestored = true;
    pdf.clearAnnotations();
  }
}, { immediate: true });

function applyRestoredView(restored: PdfPendingRestore): void {
  const next = restoredToViewState(restored);
  notesOpen.value = next.notes ?? notesOpen.value;
  selectedId.value = next.annotationId;
  pendingView = next;
  pendingAnnotationId = next.annotationId;
  viewRestored = false;
  if (toolbar.ready) applyPendingView();
}

watch(
  () => ui.pendingPdfRestore,
  (pending) => {
    if (!pending || pending.paperId !== activePaperId.value) return;
    const restored = ui.takePendingPdfRestore(pending.paperId);
    if (restored) applyRestoredView(restored);
  },
);

watch(
  () => [paperAnnotations.value, paperAnnotationsLoading.value] as const,
  () => {
    if (!pendingAnnotationId || paperAnnotationsLoading.value) return;
    const wanted = pendingAnnotationId;
    pendingAnnotationId = null;
    const found = paperAnnotations.value.find((item) => item.id === wanted);
    if (!found) {
      if (overlayVisible.value && parsePdfAnnotationId(route.query) === wanted) {
        void urlWriter.patch({ pdfAnnotation: null });
      }
      return;
    }
    selectedId.value = found.id;
    if (viewRestored && toolbar.ready && pendingView.page === null) {
      const stage = getStage();
      if (stage) {
        stage.goToPage(annotationPages(found)[0]?.pageIndex ?? found.pageIndex);
        window.requestAnimationFrame(refreshDocState);
      }
    }
  },
);

watch(
  () => [
    toolbar.ready,
    toolbar.zoomLevel,
    toolbar.zoomMode,
    page.value,
    notesOpen.value,
    selectedId.value,
    activePaperId.value,
    overlayVisible.value,
    route.query.pdf,
  ],
  () => {
    if (!overlayVisible.value || !toolbar.ready || !activePaperId.value) return;
    const targetId = activePaperId.value;
    if (ui.pdfViewerId !== targetId) return;
    const snapshot = {
      page: page.value + 1,
      fit: toolbar.zoomMode === "fit-width",
      zoomPercent: Math.round(toolbar.zoomLevel * 100),
      notes: notesOpen.value ? "1" : "0",
      annotation: selectedId.value,
    };
    void urlWriter.write((current) => {
      if (ui.pdfViewerId !== targetId || activePaperId.value !== targetId) return null;
      if (parsePdfPaperId(current.query) !== targetId) return null;
      const query = { ...current.query };
      if (snapshot.page > 1) query.pdfPage = String(snapshot.page);
      else delete query.pdfPage;
      if (snapshot.fit) {
        query.pdfFit = "1";
        delete query.pdfZoom;
      } else {
        delete query.pdfFit;
        if (snapshot.zoomPercent !== 100) query.pdfZoom = String(snapshot.zoomPercent);
        else delete query.pdfZoom;
      }
      query.pdfNotes = snapshot.notes;
      if (snapshot.annotation) query.pdfAnnotation = snapshot.annotation;
      else delete query.pdfAnnotation;
      return currentRouteTarget(current, query);
    });
  },
);

watch(paperAnnotations, syncDrafts, { immediate: true, deep: false });

function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (target.isContentEditable) return true;
  const tag = target.tagName;
  return tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT";
}

function onKey(event: KeyboardEvent): void {
  if (!props.standalone && !overlayVisible.value) return;
  if (event.key === "F11") {
    if (props.standalone || overlayVisible.value) {
      event.preventDefault();
      void toggleFullscreen();
    }
    return;
  }
  if (event.key === "Escape") {
    if (!props.standalone && !overlayVisible.value) return;
    if (infoOpen.value) {
      event.preventDefault();
      closeMetadata();
      return;
    }
    if (colorPaletteOpen.value) {
      event.preventDefault();
      closeColorPalette(true);
      return;
    }
    if (fullscreen.value) {
      event.preventDefault();
      void exitFullscreenIfNeeded();
      return;
    }
    if (props.standalone) return;
    event.preventDefault();
    void close();
    return;
  }
  if (!props.standalone && !overlayVisible.value) return;
  if (infoOpen.value) return;
  if (event.ctrlKey || event.metaKey || event.altKey) return;
  if (isEditableTarget(event.target) || isEditableTarget(document.activeElement)) return;
  switch (event.key) {
    case "PageUp":
    case "ArrowLeft":
      event.preventDefault();
      goToPage(page.value - 1);
      break;
    case "PageDown":
    case "ArrowRight":
      event.preventDefault();
      goToPage(page.value + 1);
      break;
    case "ArrowUp":
      event.preventDefault();
      scrollViewer(-120);
      break;
    case "ArrowDown":
      event.preventDefault();
      scrollViewer(120);
      break;
    case "+":
    case "=":
      event.preventDefault();
      zoomIn();
      break;
    case "-":
    case "_":
      event.preventDefault();
      zoomOut();
      break;
    case "0":
      event.preventDefault();
      fitWidth();
      break;
    default:
      break;
  }
}

watch(overlayVisible, (visible) => {
  if (visible) {
    void refreshFullscreenState();
    return;
  }
  flushAllNotes();
  colorPaletteOpen.value = false;
  infoOpen.value = false;
  if (!props.standalone && fullscreen.value) void exitFullscreenIfNeeded();
});

onMounted(async () => {
  document.addEventListener("keydown", onKey);
  document.addEventListener("focusin", onDocumentFocusIn);
  document.addEventListener("focusout", onDocumentFocusOut);
  window.addEventListener("pointermove", onOverlayPointerMove, { passive: true });
  try {
    unlistenResized = await currentWindow.onResized(() => {
      void refreshFullscreenState();
    });
  } catch {
    // Window resize events are best-effort; the fullscreen button still updates state.
  }
  await refreshFullscreenState();
  if (props.standalone) {
    try {
      unlistenCloseRequested = await currentWindow.onCloseRequested(async () => {
        await flushAllNotesComplete();
      });
    } catch {
      // Closing still works natively if the close-request hook is unavailable.
    }
  }
});
onBeforeUnmount(() => {
  metadataRequest += 1;
  document.removeEventListener("keydown", onKey);
  document.removeEventListener("focusin", onDocumentFocusIn);
  document.removeEventListener("focusout", onDocumentFocusOut);
  window.removeEventListener("pointermove", onOverlayPointerMove);
  clearToolbarHideTimer();
  unlistenResized?.();
  unlistenCloseRequested?.();
  if (!props.standalone && fullscreen.value) {
    void currentWindow.setFullscreen(false).catch(() => undefined);
  }
  if (props.standalone || fullscreen.value) {
    document.documentElement.classList.remove("pdf-immersive");
    document.documentElement.classList.remove("pdf-titlebar-visible");
  }
  if (thumbnailResizeDragging) stopThumbnailResize();
  clearThumbnails();
  flushAllNotes();
  teardownViewerBinding();
  clearNoteState();
  clearDesktopPdfBlobUrl();
  if (activePaperId.value) pdf.clearAnnotations(activePaperId.value);
});
</script>

<template>
  <div
    ref="rootRef"
    class="pdf-overlay"
    :class="{
      'is-hidden': !overlayVisible,
      'is-standalone': standalone,
      'is-immersive': fullscreen,
      'is-toolbar-hidden': fullscreen && !immersiveToolbarVisible,
    }"
    :id="domId('pdf-viewer')"
    :data-pdf-tab-id="paperId || undefined"
    role="dialog"
    aria-modal="true"
    :aria-hidden="overlayVisible ? undefined : 'true'"
    :inert="overlayVisible ? undefined : true"
    :aria-label="t('pdfViewer.viewerAria', { title })"
    :style="overlayStyle"
  >
    <div
      v-if="!standalone"
      class="pdf-overlay-bar"
      @pointerenter="onToolbarPointerEnter"
      @pointerleave="onToolbarPointerLeave"
      @focusin="onToolbarFocusIn"
      @focusout="onToolbarFocusOut"
    >
      <div class="pdf-overlay-heading">
        <button
          type="button"
          class="pdf-tool-btn pdf-icon-btn"
          :id="domId('pdf-close-btn')"
          :data-tooltip="t('pdfViewer.back')"
          :aria-label="t('pdfViewer.back')"
          @click="close"
        >
          <span class="icon-svg" aria-hidden="true" v-html="iconSvg('arrow-left')"></span>
        </button>
        <span class="pdf-overlay-name">{{ title }}</span>
        <PdfPageInput :active="overlayVisible" :page="page + 1" :page-count="toolbar.pageCount" :ready="toolbar.ready" @go="goToPage($event - 1)" />
      </div>
      <PdfToolbarControls
        :active="overlayVisible"
        :notes-open="notesOpen"
        :info-open="infoOpen"
        :moving-window="movingPdfWindow"
        :window-standalone="standalone"
        :can-toggle-window="Boolean(activePaperId)"
        @toggle-notes="toggleNotes"
        @toggle-info="toggleMetadata"
        @toggle-window="togglePdfWindow"
      />
    </div>
    <Teleport v-if="standalone" defer to="#desktop-titlebar-pdf-status">
      <PdfPageInput :active="true" :page="page + 1" :page-count="toolbar.pageCount" :ready="toolbar.ready" @go="goToPage($event - 1)" />
    </Teleport>
    <Teleport v-if="standalone" defer to="#desktop-titlebar-pdf-tools">
      <div
        class="pdf-titlebar-tools"
        @pointerenter="onToolbarPointerEnter"
        @pointerleave="onToolbarPointerLeave"
        @focusin="onToolbarFocusIn"
        @focusout="onToolbarFocusOut"
      >
        <PdfToolbarControls
          :active="true"
          :notes-open="notesOpen"
          :info-open="infoOpen"
          :moving-window="movingPdfWindow"
          :window-standalone="standalone"
          :can-toggle-window="Boolean(activePaperId)"
          @toggle-notes="toggleNotes"
          @toggle-info="toggleMetadata"
          @toggle-window="togglePdfWindow"
        />
      </div>
    </Teleport>
    <div class="pdf-overlay-body">
      <div ref="shellRef" class="pdf-reader-shell">
        <aside
          v-show="!thumbnailsHidden"
          class="pdf-thumbnails-panel"
          :id="domId('pdf-thumbnails-panel')"
          :style="{ width: `${thumbnailWidth}px` }"
          :aria-label="t('pdfViewer.thumbnailsAria')"
        >
          <div class="pdf-thumbnails-head">
            <span>{{ t("pdfViewer.pages") }}</span>
            <span class="pdf-thumbnails-count">{{ toolbar.pageCount || "…" }}</span>
          </div>
          <div ref="thumbnailsListRef" class="pdf-thumbnails-list" role="list">
            <button
              v-for="index in toolbar.pageCount"
              :key="index"
              type="button"
              class="pdf-thumbnail-item"
              :class="{ 'is-active': page === index - 1 }"
              role="listitem"
              :data-thumbnail-page="index - 1"
              :aria-label="t('pdfViewer.pageJumpAria', { page: index })"
              :aria-current="page === index - 1 ? 'page' : undefined"
              @click="goToPage(index - 1)"
            >
              <span class="pdf-thumbnail-frame">
                <img
                  v-if="thumbnails[index - 1]"
                  :src="thumbnails[index - 1]"
                  alt=""
                  draggable="false"
                >
                <span v-else class="pdf-thumbnail-placeholder">{{ index }}</span>
              </span>
              <span class="pdf-thumbnail-number">{{ index }}</span>
            </button>
          </div>
        </aside>
        <div
          v-show="!thumbnailsHidden"
          class="pdf-thumbnails-resizer"
          :id="domId('pdf-thumbnails-resizer')"
          role="separator"
          aria-orientation="vertical"
          :aria-label="t('pdfViewer.thumbnailResizeAria')"
          @pointerdown="startThumbnailResize"
          @dblclick="resetThumbnailWidth"
        ></div>
        <button
          v-if="thumbnailsHidden"
          type="button"
          class="pdf-thumbnails-reveal"
          :id="domId('pdf-thumbnails-reveal')"
          :aria-label="t('pdfViewer.thumbnailRevealAria')"
          :data-tooltip="t('pdfViewer.thumbnailRevealTooltip')"
          @pointerdown="startThumbnailResize"
          @dblclick="revealThumbnails"
        >
          <span class="pdf-thumbnails-reveal-grip" aria-hidden="true"></span>
        </button>
        <div class="pdf-reader-stage" :id="domId('pdf-reader-stage')">
          <Viewer
            :key="viewerSessionKey"
            :engine="engine"
            :plugins="plugins"
            :initial-documents="initialDocuments"
            @ready="onViewerReady"
          >
            <template #fallback>
              <div class="pdf-overlay-hint" :id="domId('pdf-engine-loading')">{{ t("pdfViewer.engineLoading") }}</div>
            </template>
            <template #error="{ error }">
              <div class="pdf-native-fallback" :id="domId('pdf-engine-error')">
                <div class="pdf-overlay-hint is-error" role="alert">
                  {{ t("pdfViewer.engineFailed", { error: errorMessage(error) }) }}
                  <button type="button" class="text-btn" @click="retryViewer">{{ t("pdfViewer.retryEngine") }}</button>
                </div>
                <iframe :src="url || undefined" class="pdf-frame" :title="t('pdfViewer.pdfTitle', { title })"></iframe>
              </div>
            </template>
            <DocumentGate>
              <template #fallback>
                <div class="pdf-overlay-hint" :id="domId('pdf-loading')">{{ t("pdfViewer.loadingPdf") }}</div>
              </template>
              <template #locked>
                <div v-if="nativeFallback" class="pdf-native-fallback">
                  <div class="pdf-overlay-hint is-error" role="alert">
                    {{ t("pdfViewer.encryptedFallback") }}
                    <button type="button" class="text-btn" @click="retryViewer">{{ t("common.retry") }}</button>
                  </div>
                  <iframe :src="url || undefined" class="pdf-frame" :title="t('pdfViewer.pdfTitle', { title })"></iframe>
                </div>
                <div v-else class="pdf-overlay-hint is-error" :id="domId('pdf-locked')" role="alert">
                  {{ t("pdfViewer.encryptedNeedPassword") }}
                  <button type="button" class="text-btn" :id="domId('pdf-native-fallback')" @click="nativeFallback = true">{{ t("pdfViewer.useCompat") }}</button>
                </div>
              </template>
              <template #error="{ document: failedDoc }">
                <div v-if="nativeFallback" class="pdf-native-fallback">
                  <div class="pdf-overlay-hint is-error" role="alert">
                    {{ t("pdfViewer.openFailedFallback", { error: loadFailure || failedDoc.error?.message || t("common.unknownError") }) }}
                    <button type="button" class="text-btn" @click="retryViewer">{{ t("common.retry") }}</button>
                  </div>
                  <iframe :src="url || undefined" class="pdf-frame" :title="t('pdfViewer.pdfTitle', { title })"></iframe>
                </div>
                <div v-else class="pdf-overlay-hint is-error" :id="domId('pdf-error')" role="alert">
                  {{ loadFailure || failedDoc.error?.message || t("pdfViewer.localLoadFailed") }}
                  <span class="pdf-error-actions">
                    <button type="button" class="text-btn" :id="domId('pdf-retry-btn')" @click="retryViewer">{{ t("common.retry") }}</button>
                    <button type="button" class="text-btn" :id="domId('pdf-native-fallback')" @click="nativeFallback = true">{{ t("pdfViewer.compatMode") }}</button>
                  </span>
                </div>
              </template>
              <Stage v-model:page="page" v-model:zoom="zoom" class="pdf-stage">
                <template #page="{ page: pageContext }">
                  <RenderLayer />
                  <SelectionLayer />
                  <svg
                    class="pdf-mark-layer"
                    :viewBox="`0 0 ${pageContext.transform.contentWidth} ${pageContext.transform.contentHeight}`"
                    preserveAspectRatio="none"
                    role="group"
                    :aria-label="t('pdfViewer.marksAria')"
                  >
                    <g
                      v-for="mark in annotationsForPage(paperAnnotations, pageContext.pageIndex)"
                      :key="`${mark.annotation.id}-${pageContext.pageIndex}`"
                      class="pdf-mark"
                      :class="{ 'is-selected': selectedId === mark.annotation.id }"
                      :data-annotation-id="mark.annotation.id"
                      @click.stop="openAnnotationNote(mark.annotation, pageContext.pageIndex)"
                    >
                      <template v-if="mark.annotation.kind === 'highlight'">
                        <polygon
                          v-for="(quad, quadIndex) in mark.quads"
                          :key="quadIndex"
                          class="pdf-mark-highlight"
                          :points="quadPolygon(quad, pageContext)"
                          :fill="mark.annotation.color"
                        />
                      </template>
                      <template v-else>
                        <line
                          v-for="(line, lineIndex) in markLines(mark.annotation, mark.quads, pageContext)"
                          :key="lineIndex"
                          class="pdf-mark-line"
                          :x1="line.x1"
                          :y1="line.y1"
                          :x2="line.x2"
                          :y2="line.y2"
                          :stroke="mark.annotation.color"
                        />
                        <line
                          v-for="(line, lineIndex) in markLines(mark.annotation, mark.quads, pageContext)"
                          :key="`hit-${lineIndex}`"
                          class="pdf-mark-hit"
                          :x1="line.x1"
                          :y1="line.y1"
                          :x2="line.x2"
                          :y2="line.y2"
                        />
                      </template>
                      <g
                        v-if="mark.showNoteBadge"
                        class="pdf-mark-note-badge"
                        :transform="noteBadgeTransform(mark.quads, pageContext)"
                        role="button"
                        tabindex="0"
                        :aria-label="t('pdfViewer.viewNoteAria', { page: annotationPageLabel(mark.annotation) })"
                        @pointerdown.stop
                        @click.stop="focusAnnotation(mark.annotation, true, pageContext.pageIndex)"
                        @keydown.enter.prevent="focusAnnotation(mark.annotation, true, pageContext.pageIndex)"
                      >
                        <title>{{ t("pdfViewer.viewNote") }}</title>
                        <circle r="7.5" />
                        <text text-anchor="middle" dominant-baseline="central" y="0.5">{{ t("pdfViewer.noteBadge") }}</text>
                      </g>
                    </g>
                  </svg>
                </template>
                <template #overlay>
                  <SelectionMenu :gap="8">
                    <div
                      class="pdf-selection-menu"
                      :id="domId('pdf-selection-menu')"
                      role="toolbar"
                      :aria-label="t('pdfViewer.selectionMenuAria')"
                      @pointerdown="stashSelection"
                    >
                      <div
                        ref="colorPickerRef"
                        class="pdf-color-picker"
                        @pointerenter="onColorPickerPointerEnter"
                        @pointerleave="onColorPickerPointerLeave"
                        @focusout="onColorPickerFocusOut"
                        @keydown="onColorPickerKeydown"
                      >
                        <button
                          ref="colorTriggerRef"
                          type="button"
                          class="pdf-color-trigger"
                          :id="domId('pdf-mark-color-trigger')"
                          aria-haspopup="true"
                          :aria-controls="domId('pdf-color-palette')"
                          :aria-expanded="colorPaletteOpen"
                          :aria-label="t('pdfViewer.colorAria', { name: markColorName(activeMarkColor.value) })"
                          :data-active-color="markColor"
                          @click.stop="onColorTriggerClick"
                        >
                          <span class="pdf-color-dot" :style="{ background: markColor }" aria-hidden="true"></span>
                        </button>
                        <div v-if="colorPaletteOpen" class="pdf-color-popover" :class="{ 'is-below': colorPaletteBelow }">
                          <div class="pdf-color-swatches" :id="domId('pdf-color-palette')" role="group" :aria-label="t('pdfViewer.colorGroupAria')">
                            <button
                              v-for="color in PDF_MARK_COLORS"
                              :key="color.value"
                              type="button"
                              class="pdf-color-swatch"
                              :class="{ 'is-active': markColor === color.value }"
                              :style="{ background: color.value }"
                              :data-tooltip="t('pdfViewer.colorAria', { name: markColorName(color.value) })"
                              :aria-label="t('pdfViewer.colorAria', { name: markColorName(color.value) })"
                              :aria-pressed="markColor === color.value"
                              :data-mark-color="color.value"
                              @click.stop="chooseMarkColor(color.value)"
                            ></button>
                          </div>
                        </div>
                      </div>
                      <span class="pdf-selection-divider" aria-hidden="true"></span>
                      <button type="button" class="pdf-selection-btn" data-mark-action="highlight" :data-tooltip="pdfKindLabel('highlight')" :aria-label="pdfKindLabel('highlight')" :disabled="creating" @click="markSelection('highlight')">
                        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('highlighter')"></span>
                      </button>
                      <button type="button" class="pdf-selection-btn" data-mark-action="underline" :data-tooltip="pdfKindLabel('underline')" :aria-label="pdfKindLabel('underline')" :disabled="creating" @click="markSelection('underline')">
                        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('underline')"></span>
                      </button>
                      <button type="button" class="pdf-selection-btn" data-mark-action="strikeout" :data-tooltip="pdfKindLabel('strikeout')" :aria-label="pdfKindLabel('strikeout')" :disabled="creating" @click="markSelection('strikeout')">
                        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('strikethrough')"></span>
                      </button>
                      <button type="button" class="pdf-selection-btn is-note" data-mark-action="note" :data-tooltip="t('pdfViewer.addNote')" :aria-label="t('pdfViewer.addNote')" :disabled="creating" @click="markSelection('note')">
                        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('message-square')"></span>
                      </button>
                    </div>
                  </SelectionMenu>
                  <SelectionHandles />
                  <Scrollbar axis="y" :auto-hide="false" :min-thumb-size="SCROLLBAR_MIN_THUMB" />
                  <Scrollbar axis="x" :auto-hide="false" :min-thumb-size="SCROLLBAR_MIN_THUMB" />
                </template>
              </Stage>
            </DocumentGate>
          </Viewer>
          <div class="pdf-zoom-dock" role="group" :aria-label="t('pdfToolbar.zoomAria')">
            <button
              type="button"
              class="pdf-zoom-dock-btn"
              :id="domId('pdf-zoom-out')"
              :disabled="!toolbar.ready"
              :data-tooltip="t('pdfToolbar.zoomOutTip')"
              :aria-label="t('pdfToolbar.zoomOut')"
              @click.stop="zoomOut"
            >
              <span class="icon-svg" aria-hidden="true" v-html="iconSvg('minus')"></span>
            </button>
            <button
              type="button"
              class="pdf-zoom-dock-level"
              :id="domId('pdf-zoom-level')"
              :disabled="!toolbar.ready"
              :data-tooltip="t('pdfToolbar.zoomResetTip')"
              :aria-label="t('pdfToolbar.zoomReset')"
              @click.stop="resetZoom"
            >{{ zoomPercent }}%</button>
            <button
              type="button"
              class="pdf-zoom-dock-btn"
              :id="domId('pdf-zoom-in')"
              :disabled="!toolbar.ready"
              :data-tooltip="t('pdfToolbar.zoomInTip')"
              :aria-label="t('pdfToolbar.zoomIn')"
              @click.stop="zoomIn"
            >
              <span class="icon-svg" aria-hidden="true" v-html="iconSvg('plus')"></span>
            </button>
          </div>
        </div>
        <aside class="pdf-notes-panel" :class="{ 'is-open': notesOpen }" :id="domId('pdf-notes-panel')" :aria-label="t('pdfViewer.notesPanelAria')">
          <div class="pdf-notes-head">
            <strong>{{ t("pdfViewer.notesTitle") }} <span class="pdf-notes-count">{{ paperAnnotations.length }}</span></strong>
            <button type="button" class="pdf-icon-btn pdf-notes-close" :id="domId('pdf-notes-close')" :data-tooltip="t('pdfViewer.notesHideTooltip')" :aria-label="t('pdfViewer.notesHideAria')" @click="notesOpen = false">
              <span class="icon-svg" aria-hidden="true" v-html="iconSvg('x')"></span>
            </button>
          </div>
          <div class="pdf-notes-body">
            <div v-if="paperAnnotationsLoading" class="pdf-overlay-hint" :id="domId('pdf-notes-loading')">{{ t("pdfViewer.notesLoading") }}</div>
            <div v-else-if="paperAnnotationsError" class="pdf-overlay-hint is-error" :id="domId('pdf-notes-error')" role="alert">
              {{ paperAnnotationsError }}
              <button type="button" class="text-btn" @click="reloadAnnotations">{{ t("common.retry") }}</button>
            </div>
            <div v-else-if="!paperAnnotations.length" class="pdf-notes-empty" :id="domId('pdf-notes-empty')">
              {{ t("pdfViewer.notesEmpty") }}
            </div>
            <ul v-else class="pdf-notes-list">
              <li
                v-for="annotation in paperAnnotations"
                :key="annotation.id"
                class="pdf-note-card"
                :class="{ 'is-selected': selectedId === annotation.id }"
                :data-annotation-id="annotation.id"
              >
                <button type="button" class="pdf-note-card-head" @click="focusAnnotation(annotation)">
                  <span class="pdf-note-page">{{ annotationPageLabel(annotation) }}</span>
                  <span class="pdf-note-kind">{{ pdfKindLabel(annotation.kind) }}</span>
                </button>
                <p class="pdf-note-quote">{{ annotationQuoteLabel(annotation) }}</p>
                <textarea
                  v-if="showNoteInput(annotation)"
                  :id="domId(`pdf-note-${annotation.id}`)"
                  :data-note-id="annotation.id"
                  class="pdf-note-input"
                  :value="draftNotes[annotation.id] ?? annotation.note"
                  :placeholder="t('pdfViewer.notePlaceholder')"
                  rows="3"
                  :aria-label="t('pdfViewer.noteTextareaAria', { page: annotationPageLabel(annotation) })"
                  @input="onNoteInput(annotation, $event)"
                  @blur="onNoteBlur(annotation)"
                ></textarea>
                <div class="pdf-note-foot">
                  <span class="pdf-note-status" :class="{ 'is-error': savedNotice[annotation.id] === 'error' }">{{ savedNotice[annotation.id] ? t(`annotations.noteStatus.${savedNotice[annotation.id]}`) : "" }}</span>
                  <div class="pdf-note-actions">
                    <button
                      v-if="!showNoteInput(annotation)"
                      type="button"
                      class="pdf-note-edit pdf-icon-btn"
                      :data-tooltip="t('pdfViewer.addNote')"
                      :aria-label="t('pdfViewer.addNote')"
                      @click.stop="startNoteEdit(annotation)"
                    >
                      <span class="icon-svg" aria-hidden="true" v-html="iconSvg('pencil')"></span>
                    </button>
                    <button
                      type="button"
                      class="pdf-note-delete pdf-icon-btn"
                      :data-tooltip="t('pdfViewer.deleteAnnotation')"
                      :aria-label="t('pdfViewer.deleteAnnotation')"
                      :disabled="deletingIds.has(annotation.id)"
                      @click="deleteAnnotation(annotation)"
                    >
                      <span class="icon-svg" aria-hidden="true" v-html="iconSvg('trash-2')"></span>
                    </button>
                  </div>
                </div>
              </li>
            </ul>
          </div>
        </aside>
      </div>
    </div>
    <div
      v-if="infoOpen"
      class="pdf-metadata-backdrop"
      @click="closeMetadata"
    ></div>
    <section
      v-if="infoOpen"
      class="pdf-metadata-dialog"
      :id="domId('pdf-metadata-panel')"
      role="dialog"
      aria-modal="true"
      :aria-label="t('pdfViewer.metadata.panelTitle')"
    >
      <header class="pdf-metadata-head">
        <strong>{{ t("pdfViewer.metadata.panelTitle") }}</strong>
        <button
          type="button"
          class="pdf-icon-btn pdf-metadata-close"
          :id="domId('pdf-metadata-close')"
          :data-tooltip="t('common.close')"
          :aria-label="t('common.close')"
          @click="closeMetadata"
        >
          <span class="icon-svg" aria-hidden="true" v-html="iconSvg('x')"></span>
        </button>
      </header>
      <div class="pdf-metadata-body">
        <div v-if="metadataLoading" class="pdf-overlay-hint" role="status">{{ t("pdfViewer.metadata.loading") }}</div>
        <div v-else-if="metadataError" class="pdf-overlay-hint is-error" role="alert">
          {{ metadataError }}
          <button type="button" class="text-btn" @click="loadMetadata">{{ t("common.retry") }}</button>
        </div>
        <template v-else-if="pdfMetadata">
          <p v-if="!metadataHasDocumentFields" class="pdf-metadata-empty">{{ t("pdfViewer.metadata.empty") }}</p>
          <dl class="pdf-metadata-list">
            <div v-for="row in metadataRows" :key="row.key" class="pdf-metadata-row" :data-metadata-key="row.key">
              <dt>{{ row.label }}</dt>
              <dd>{{ row.value }}</dd>
            </div>
          </dl>
        </template>
      </div>
    </section>
  </div>
</template>
