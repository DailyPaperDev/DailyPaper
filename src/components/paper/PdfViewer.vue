<script lang="ts">
import { localEngine } from "@embedpdf/engine";
import { interactionPlugin } from "@embedpdf/vue/interaction";
import { renderPlugin } from "@embedpdf/vue/render";
import { searchPlugin } from "@embedpdf/vue/search";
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
  searchPlugin(),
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
import { SearchToken, type SearchCapability } from "@embedpdf/vue/search";
import PdfPageInput from "./PdfPageInput.vue";
import PdfToolbarControls from "./PdfToolbarControls.vue";
import PdfMetadataDialog from "./PdfMetadataDialog.vue";
import AgentPanel from "../agent/AgentPanel.vue";
import AppIcon from "../ui/AppIcon.vue";
import type { AgentSnapshotRect } from "@dailypaper/agent-ui-core";
import type {
  AgentTauriSnapshotCapture,
  AgentTauriSnapshotRequestChunk,
} from "@dailypaper/agent-ui-tauri";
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
import { errorMessage, readStorage, writeStorage } from "../../domain";
import type { IconName } from "../../domain";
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

interface AgentPanelSelection {
  quote?: string;
  pageIndex?: number;
  rect?: AgentSnapshotRect;
}

interface AgentFocusTarget {
  pageIndex: number;
  rect?: AgentSnapshotRect;
  quote?: string;
  kind?: string;
  figure?: string | number;
}

interface AgentFocusPdfPayload extends AgentFocusTarget {
  zoom?: number;
  targets?: AgentFocusTarget[];
}

interface AgentFocusHighlight {
  token: number;
  pageIndex: number;
  rect: AgentSnapshotRect | null;
  kind?: string;
  targetIndex: number;
}

const MAX_QUOTE_LENGTH = 4000;
const SCROLLBAR_MIN_THUMB = 36;
const THUMBNAIL_STORAGE_KEY = "dailypaper.pdfThumbnailWidth";
const THUMBNAIL_DEFAULT_WIDTH = 180;
const THUMBNAIL_MIN_WIDTH = 96;
const THUMBNAIL_MAX_WIDTH = 360;
const THUMBNAIL_WORKERS = 2;
const AGENT_STORAGE_KEY = "dailypaper.pdfAgentWidth";
const AGENT_DEFAULT_WIDTH = 380;
const AGENT_MIN_WIDTH = 300;
const AGENT_MAX_WIDTH_RATIO = 0.7;
const AGENT_SNAPSHOT_MAX_EDGE = 2048;
const AGENT_SNAPSHOT_CROP_SCALE = 2;
const AGENT_SNAPSHOT_PAGE_SCALE = 1.5;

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
const paperAnnotations = computed(() => pdf.annotationsFor(activePaperId.value, attachmentId.value));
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
let shellResizeObserver: ResizeObserver | null = null;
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
const readerStageRef = ref<HTMLElement | null>(null);
const thumbnailsListRef = ref<HTMLElement | null>(null);
const agentPanelRef = ref<HTMLElement | null>(null);
const thumbnails = ref<Record<number, string>>({});
const thumbnailsHidden = ref(false);
const thumbnailWidth = ref(initialThumbnailWidth());
let thumbnailSession = 0;
let thumbnailRevokers: Array<() => void> = [];
let thumbnailResizeDragging = false;

function clampThumbnailWidth(value: number): number {
  return Math.min(THUMBNAIL_MAX_WIDTH, Math.max(THUMBNAIL_MIN_WIDTH, Math.round(value)));
}

function persistThumbnailWidth(): void {
  writeStorage(THUMBNAIL_STORAGE_KEY, String(thumbnailWidth.value));
}

function initialThumbnailWidth(): number {
  const stored = Number(readStorage(THUMBNAIL_STORAGE_KEY));
  if (Number.isFinite(stored) && stored > 0) return clampThumbnailWidth(stored);
  return THUMBNAIL_DEFAULT_WIDTH;
}

function clearThumbnails(): void {
  thumbnailSession += 1;
  for (const revoke of thumbnailRevokers) revoke();
  thumbnailRevokers = [];
  thumbnails.value = {};
}

async function generateThumbnails(): Promise<void> {
  clearThumbnails();
  const session = thumbnailSession;
  const kernel = kernelRef.value;
  if (!kernel || !activePaperId.value) return;
  let renderCap: RenderCapability | null = null;
  try {
    renderCap = kernel.tryCapability(RenderToken, documentId.value);
  } catch {
    return;
  }
  if (!renderCap) return;
  const total = toolbar.pageCount;
  let cursor = 0;
  const worker = async (): Promise<void> => {
    while (session === thumbnailSession && cursor < total) {
      const index = cursor++;
      try {
        const object = await (await renderCap.renderThumbnail(index)).objectUrl();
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
  await Promise.all(Array.from({ length: Math.min(THUMBNAIL_WORKERS, total) }, () => worker()));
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
  if (raw < THUMBNAIL_MIN_WIDTH) {
    thumbnailsHidden.value = true;
    return;
  }
  thumbnailsHidden.value = false;
  thumbnailWidth.value = clampThumbnailWidth(raw);
}

function stopThumbnailResize(): void {
  if (!thumbnailResizeDragging) return;
  thumbnailResizeDragging = false;
  document.documentElement.classList.remove("pdf-thumbnail-resizing");
  window.removeEventListener("pointermove", onThumbnailResizeMove);
  window.removeEventListener("pointerup", stopThumbnailResize);
  window.removeEventListener("pointercancel", stopThumbnailResize);
  persistThumbnailWidth();
}

function resetThumbnailWidth(): void {
  thumbnailsHidden.value = false;
  thumbnailWidth.value = THUMBNAIL_DEFAULT_WIDTH;
  persistThumbnailWidth();
}

function revealThumbnails(): void {
  thumbnailsHidden.value = false;
  persistThumbnailWidth();
}

const agentOpen = ref(false);
const agentFullscreen = ref(false);
const agentShellWidth = ref(0);
const agentWidth = ref(initialAgentWidth());
let agentResizeDragging = false;
let agentResizeRight = 0;
let agentResizeWidth = AGENT_DEFAULT_WIDTH;
let agentResizeMoved = false;
let agentResizeStageFrozen = false;
let agentResizeFrame: number | null = null;

function measuredAgentShellWidth(): number {
  const rect = shellRef.value?.getBoundingClientRect();
  const width = rect?.width || shellRef.value?.clientWidth || 0;
  if (Number.isFinite(width) && width > 0) return width;
  if (typeof window !== "undefined" && Number.isFinite(window.innerWidth) && window.innerWidth > 0) {
    return window.innerWidth;
  }
  return 0;
}

function clampAgentWidth(
  value: number,
  containerWidth = agentShellWidth.value || measuredAgentShellWidth(),
): number {
  const max = containerWidth > 0
    ? Math.max(1, Math.floor(containerWidth * AGENT_MAX_WIDTH_RATIO))
    : Number.POSITIVE_INFINITY;
  const min = Math.min(AGENT_MIN_WIDTH, max);
  if (!Number.isFinite(value)) return Math.round(Math.min(max, Math.max(min, AGENT_DEFAULT_WIDTH)));
  return Math.round(Math.min(max, Math.max(min, value)));
}

const displayedAgentWidth = computed(() => clampAgentWidth(agentWidth.value));

function syncAgentShellWidth(): void {
  const width = measuredAgentShellWidth();
  if (width > 0) agentShellWidth.value = width;
}

function persistAgentWidth(): void {
  writeStorage(AGENT_STORAGE_KEY, String(agentWidth.value));
}

function initialAgentWidth(): number {
  const stored = Number(readStorage(AGENT_STORAGE_KEY));
  if (Number.isFinite(stored) && stored > 0) return clampAgentWidth(stored);
  return clampAgentWidth(AGENT_DEFAULT_WIDTH);
}

function applyAgentWidthToDom(width: number): void {
  agentPanelRef.value?.style.setProperty("--pdf-agent-width", `${width}px`);
}

function cancelAgentResizeFrame(): void {
  if (agentResizeFrame === null) return;
  if (typeof window.cancelAnimationFrame === "function") {
    window.cancelAnimationFrame(agentResizeFrame);
  }
  agentResizeFrame = null;
}

function scheduleAgentWidthPreview(width: number): void {
  if (typeof window.requestAnimationFrame !== "function") {
    applyAgentWidthToDom(width);
    return;
  }
  if (agentResizeFrame !== null) return;
  agentResizeFrame = window.requestAnimationFrame(() => {
    agentResizeFrame = null;
    if (agentResizeDragging) applyAgentWidthToDom(agentResizeWidth);
  });
}

function startAgentResize(event: PointerEvent): void {
  if (event.button !== 0 || !agentOpen.value || agentFullscreen.value) return;
  event.preventDefault();
  syncAgentShellWidth();
  const rect = shellRef.value?.getBoundingClientRect();
  if (!rect) return;
  const panel = agentPanelRef.value;
  const stage = readerStageRef.value;
  if (panel && stage && window.getComputedStyle(panel).position !== "absolute") {
    const stageRect = stage.getBoundingClientRect();
    if (stageRect.width > 0) {
      agentResizeStageFrozen = true;
      stage.style.flex = "0 0 auto";
      stage.style.width = `${stageRect.width}px`;
      panel.classList.add("is-resizing");
    }
  }
  agentResizeRight = rect.right;
  agentResizeWidth = displayedAgentWidth.value;
  agentResizeMoved = false;
  agentResizeDragging = true;
  document.documentElement.classList.add("pdf-agent-resizing");
  window.addEventListener("pointermove", onAgentResizeMove);
  window.addEventListener("pointerup", stopAgentResize);
  window.addEventListener("pointercancel", stopAgentResize);
  window.addEventListener("blur", stopAgentResize);
}

function onAgentResizeMove(event: PointerEvent): void {
  if (!agentResizeDragging) return;
  const next = clampAgentWidth(agentResizeRight - event.clientX, agentShellWidth.value);
  if (next === agentResizeWidth && agentResizeMoved) return;
  agentResizeWidth = next;
  agentResizeMoved = true;
  scheduleAgentWidthPreview(next);
}

function stopAgentResize(): void {
  if (!agentResizeDragging) return;
  agentResizeDragging = false;
  cancelAgentResizeFrame();
  if (agentResizeStageFrozen) {
    agentResizeStageFrozen = false;
    agentPanelRef.value?.classList.remove("is-resizing");
    const stage = readerStageRef.value;
    if (stage) {
      stage.style.removeProperty("flex");
      stage.style.removeProperty("width");
    }
  }
  document.documentElement.classList.remove("pdf-agent-resizing");
  window.removeEventListener("pointermove", onAgentResizeMove);
  window.removeEventListener("pointerup", stopAgentResize);
  window.removeEventListener("pointercancel", stopAgentResize);
  window.removeEventListener("blur", stopAgentResize);
  if (agentResizeMoved) {
    applyAgentWidthToDom(agentResizeWidth);
    agentWidth.value = agentResizeWidth;
  }
  persistAgentWidth();
}

function resetAgentWidth(): void {
  syncAgentShellWidth();
  const next = clampAgentWidth(AGENT_DEFAULT_WIDTH);
  agentWidth.value = next;
  applyAgentWidthToDom(next);
  persistAgentWidth();
}

function closeAgent(): void {
  if (agentResizeDragging) stopAgentResize();
  agentOpen.value = false;
  agentFullscreen.value = false;
  document.documentElement.classList.remove("pdf-agent-fullscreen");
}

function toggleAgent(): void {
  if (agentOpen.value) {
    closeAgent();
    return;
  }
  syncAgentShellWidth();
  agentOpen.value = true;
  void nextTick(() => {
    syncAgentShellWidth();
    if (agentOpen.value) applyAgentWidthToDom(displayedAgentWidth.value);
  });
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
const viewerContextTick = ref(0);
const agentSelection = ref<AgentPanelSelection | null>(null);
const agentFocusHighlights = ref<AgentFocusHighlight[]>([]);
const agentFocusActiveIndex = ref(0);
let agentSelectionSeq = 0;
let agentFocusHighlightToken = 0;
let agentFocusHighlightTimer: number | null = null;
let agentFocusRequestSeq = 0;
let agentFocusSearchController: AbortController | null = null;
let boundStage: StageCapability | null = null;
let boundSelection: SelectionCapability | null = null;
let stageUnsubscribers: Array<() => void> = [];
let selectionUnsubscribers: Array<() => void> = [];
let agentContextFrame: number | null = null;
const agentSnapshotControllers = new Set<AbortController>();

type RenderedPageImage = Awaited<ReturnType<RenderCapability["renderPage"]>>;
type PdfPageContext = Parameters<typeof annotationQuadPolygon>[1];

const agentPaperId = computed(() => activePaperId.value || paperId.value || "");

const agentPageInfo = computed(() => {
  viewerContextTick.value;
  const kernel = kernelRef.value;
  if (!kernel || !activePaperId.value || !toolbar.ready) return null;
  try {
    return kernel.documents.getPage(page.value, documentId.value);
  } catch {
    return null;
  }
});

const agentPageSize = computed<{ width: number; height: number } | null>(() => {
  const info = agentPageInfo.value;
  if (!info || !Number.isFinite(info.size.width) || !Number.isFinite(info.size.height)) return null;
  if (info.size.width <= 0 || info.size.height <= 0) return null;
  return { width: info.size.width, height: info.size.height };
});

function normalizeRotation(value: number): 0 | 90 | 180 | 270 {
  const quarter = Math.round(value / 90) * 90;
  return (((quarter % 360) + 360) % 360) as 0 | 90 | 180 | 270;
}

const agentRotation = computed(() => {
  viewerContextTick.value;
  const info = agentPageInfo.value;
  const pageRotation = info?.rotation ?? 0;
  let viewRotation = 0;
  try {
    viewRotation = getStage()?.getViewRotation() ?? 0;
  } catch {
    viewRotation = 0;
  }
  return normalizeRotation(pageRotation + viewRotation);
});

const agentViewport = computed<AgentSnapshotRect | null>(() => {
  viewerContextTick.value;
  const stage = getStage();
  if (!stage) return null;
  try {
    const visible = stage.listVisiblePages().find((entry) => entry.pageIndex === page.value)
      ?? stage.listVisiblePages().find((entry) => entry.visibleRect.width > 0 && entry.visibleRect.height > 0);
    if (!visible || visible.visibleRect.width <= 0 || visible.visibleRect.height <= 0) return null;
    return { ...visible.visibleRect };
  } catch {
    return null;
  }
});

const selectedAnnotation = computed(() => {
  if (!selectedId.value) return null;
  return paperAnnotations.value.find((annotation) => annotation.id === selectedId.value) ?? null;
});

const agentFocus = computed<unknown>(() => {
  const annotation = selectedAnnotation.value;
  if (!annotation) return undefined;
  const pageIndex = annotationPages(annotation)[0]?.pageIndex ?? annotation.pageIndex;
  const rect = annotationRevealRect(annotation, pageIndex);
  if (!rect) {
    return { annotationId: annotation.id, pageIndex, quote: annotation.quote };
  }
  return {
    annotationId: annotation.id,
    pageIndex,
    quote: annotation.quote,
    x: rect.x,
    y: rect.y,
    width: rect.width,
    height: rect.height,
    rect,
  };
});

function clearAgentSelection(): void {
  agentSelectionSeq += 1;
  agentSelection.value = null;
}

function selectionViewportRange(snapshot: ReturnType<SelectionCapability["getSnapshot"]>): AgentPanelSelection | null {
  const kernel = kernelRef.value;
  if (!kernel) return null;
  for (const entry of snapshot.pages) {
    if (!entry.segments.length) continue;
    const pageIndex = kernel.documents.getPageIndex(entry.page, documentId.value);
    if (pageIndex < 0) continue;
    let minX = Infinity;
    let minY = Infinity;
    let maxX = -Infinity;
    let maxY = -Infinity;
    for (const segment of entry.segments) {
      const rect = segment.rect;
      if (![rect.x, rect.y, rect.width, rect.height].every(Number.isFinite)) continue;
      minX = Math.min(minX, rect.x);
      minY = Math.min(minY, rect.y);
      maxX = Math.max(maxX, rect.x + rect.width);
      maxY = Math.max(maxY, rect.y + rect.height);
    }
    if (!Number.isFinite(minX) || !Number.isFinite(minY) || maxX <= minX || maxY <= minY) continue;
    return {
      pageIndex,
      rect: { x: minX, y: minY, width: maxX - minX, height: maxY - minY },
    };
  }
  return null;
}

async function refreshAgentSelection(): Promise<void> {
  const selection = getSelection();
  if (!selection || !selection.hasSelection()) {
    clearAgentSelection();
    return;
  }
  let range: AgentPanelSelection | null = null;
  try {
    range = selectionViewportRange(selection.getSnapshot());
  } catch {
    range = null;
  }
  if (!range) {
    clearAgentSelection();
    return;
  }
  const sequence = ++agentSelectionSeq;
  let quote = "";
  try {
    quote = (await selection.readText()).trim();
  } catch {
    quote = "";
  }
  if (sequence !== agentSelectionSeq || !selection.hasSelection()) return;
  agentSelection.value = {
    ...range,
    ...(quote ? { quote } : {}),
  };
}

function scheduleAgentContextSync(): void {
  if (agentContextFrame !== null) return;
  agentContextFrame = window.requestAnimationFrame(() => {
    agentContextFrame = null;
    viewerContextTick.value += 1;
  });
}

function syncAgentContextAndPage(): void {
  refreshDocState();
  scheduleAgentContextSync();
}

function unbindStageListeners(): void {
  for (const unsubscribe of stageUnsubscribers) unsubscribe();
  stageUnsubscribers = [];
  boundStage = null;
}

function unbindSelectionListeners(): void {
  for (const unsubscribe of selectionUnsubscribers) unsubscribe();
  selectionUnsubscribers = [];
  boundSelection = null;
}

function unbindViewerCapabilities(): void {
  unbindStageListeners();
  unbindSelectionListeners();
}

function ensureViewerCapabilities(): void {
  const kernel = kernelRef.value;
  if (!kernel || !activePaperId.value) return;
  let stage: StageCapability | null = null;
  let selection: SelectionCapability | null = null;
  try {
    stage = kernel.tryCapability(StageToken, documentId.value);
  } catch {
    stage = null;
  }
  if (stage && stage !== boundStage) {
    unbindStageListeners();
    boundStage = stage;
    stageUnsubscribers = [
      stage.onPageChanged(syncAgentContextAndPage),
      stage.onZoomChanged(syncAgentContextAndPage),
      stage.onCameraChanged(scheduleAgentContextSync),
      stage.onViewportChanged(scheduleAgentContextSync),
      stage.onSettingsChanged(scheduleAgentContextSync),
    ];
  }
  try {
    selection = kernel.tryCapability(SelectionToken, documentId.value);
  } catch {
    selection = null;
  }
  if (selection && selection !== boundSelection) {
    unbindSelectionListeners();
    boundSelection = selection;
    selectionUnsubscribers = [
      selection.onChanged(() => { void refreshAgentSelection(); }),
      selection.onCleared(clearAgentSelection),
    ];
    void refreshAgentSelection();
  }
}

function abortAgentSnapshots(): void {
  for (const controller of agentSnapshotControllers) controller.abort();
  agentSnapshotControllers.clear();
}

function snapshotScale(width: number, height: number, preferred: number): number {
  const longest = Math.max(width, height);
  if (!Number.isFinite(longest) || longest <= 0) return preferred;
  return Math.max(0.05, Math.min(preferred, AGENT_SNAPSHOT_MAX_EDGE / longest));
}

function clampSnapshotRect(rect: AgentSnapshotRect, pageWidth: number, pageHeight: number): AgentSnapshotRect {
  if (![rect.x, rect.y, rect.width, rect.height].every(Number.isFinite) || rect.width <= 0 || rect.height <= 0) {
    throw new Error("Invalid snapshot rectangle");
  }
  const left = Math.max(0, Math.min(pageWidth, rect.x));
  const top = Math.max(0, Math.min(pageHeight, rect.y));
  const right = Math.max(0, Math.min(pageWidth, rect.x + rect.width));
  const bottom = Math.max(0, Math.min(pageHeight, rect.y + rect.height));
  if (right <= left || bottom <= top) {
    throw new Error("Snapshot rectangle is outside the page");
  }
  return { x: left, y: top, width: right - left, height: bottom - top };
}

function bytesToBase64(bytes: Uint8Array): string {
  const chunks: string[] = [];
  const chunkSize = 0x4000;
  for (let offset = 0; offset < bytes.length; offset += chunkSize) {
    chunks.push(String.fromCharCode(...bytes.subarray(offset, offset + chunkSize)));
  }
  return btoa(chunks.join(""));
}

async function renderedImageBytes(image: RenderedPageImage): Promise<Uint8Array> {
  if (image.source.kind === "bytes") return image.source.bytes;
  const blob = await image.blob();
  return new Uint8Array(await blob.arrayBuffer());
}

async function captureAgentSnapshot(
  request: AgentTauriSnapshotRequestChunk,
): Promise<AgentTauriSnapshotCapture | null> {
  if (!overlayVisible.value || !agentOpen.value || !toolbar.ready) return null;
  const kernel = kernelRef.value;
  if (!kernel || !activePaperId.value) return null;
  const pageIndex = Number.isFinite(request.pageIndex) ? Math.floor(request.pageIndex) : -1;
  if (pageIndex < 0 || pageIndex >= toolbar.pageCount) {
    throw new Error("Snapshot page index is out of range");
  }
  const pageInfo = kernel.documents.getPage(pageIndex, documentId.value);
  if (!pageInfo) throw new Error("Snapshot page is unavailable");
  let renderCap: RenderCapability | null = null;
  try {
    renderCap = kernel.tryCapability(RenderToken, documentId.value);
  } catch {
    renderCap = null;
  }
  if (!renderCap) throw new Error("PDF renderer is unavailable");

  const controller = new AbortController();
  agentSnapshotControllers.add(controller);
  try {
    let cropRect: AgentSnapshotRect | undefined;
    let image: RenderedPageImage;
    let rotation = normalizeRotation(pageInfo.rotation);
    try {
      rotation = normalizeRotation(pageInfo.rotation + (getStage()?.getViewRotation() ?? 0));
    } catch {
      rotation = normalizeRotation(pageInfo.rotation);
    }
    if (request.rect) {
      cropRect = clampSnapshotRect(request.rect, pageInfo.size.width, pageInfo.size.height);
      image = await renderCap.renderPage(pageIndex, {
        rect: cropRect,
        rotation,
        scale: snapshotScale(cropRect.width, cropRect.height, AGENT_SNAPSHOT_CROP_SCALE),
        format: "png",
        signal: controller.signal,
      });
    } else {
      try {
        if (renderCap.canRender()) {
          image = await renderCap.renderPage(pageIndex, {
            rotation,
            scale: snapshotScale(pageInfo.size.width, pageInfo.size.height, AGENT_SNAPSHOT_PAGE_SCALE),
            format: "png",
            signal: controller.signal,
          });
        } else {
          image = await renderCap.renderThumbnail(pageIndex, {
            format: "png",
            signal: controller.signal,
          });
        }
      } catch (error) {
        if (controller.signal.aborted) return null;
        if (!renderCap.canRenderThumbnail()) throw error;
        image = await renderCap.renderThumbnail(pageIndex, {
          format: "png",
          signal: controller.signal,
        });
      }
    }
    if (controller.signal.aborted) return null;
    const bytes = await renderedImageBytes(image);
    if (controller.signal.aborted) return null;
    const capture: AgentTauriSnapshotCapture = {
      data: bytesToBase64(bytes),
      mediaType: image.mimeType || "image/png",
      width: image.width,
      height: image.height,
    };
    if (cropRect) capture.rect = cropRect;
    if (request.reason) capture.reason = request.reason;
    return capture;
  } catch (error) {
    if (controller.signal.aborted) return null;
    throw error;
  } finally {
    agentSnapshotControllers.delete(controller);
  }
}

function validAgentFocusRect(rect: AgentSnapshotRect | undefined): AgentSnapshotRect | null {
  if (!rect) return null;
  if (![rect.x, rect.y, rect.width, rect.height].every(Number.isFinite)) return null;
  if (rect.width < 0 || rect.height < 0) return null;
  return { x: rect.x, y: rect.y, width: rect.width, height: rect.height };
}

function clearAgentFocusHighlight(): void {
  if (agentFocusHighlightTimer !== null) {
    window.clearTimeout(agentFocusHighlightTimer);
    agentFocusHighlightTimer = null;
  }
  agentFocusHighlights.value = [];
  agentFocusActiveIndex.value = 0;
}

function showAgentFocusHighlights(
  highlights: Array<{ pageIndex: number; rect: AgentSnapshotRect | null; kind?: string }>,
  autoClear: boolean,
): void {
  clearAgentFocusHighlight();
  if (!highlights.length) return;
  const token = ++agentFocusHighlightToken;
  agentFocusHighlights.value = highlights.map((highlight, targetIndex) => ({
    token,
    targetIndex,
    pageIndex: highlight.pageIndex,
    rect: highlight.rect ? { ...highlight.rect } : null,
    ...(highlight.kind ? { kind: highlight.kind } : {}),
  }));
  if (autoClear && highlights.length === 1) {
    agentFocusHighlightTimer = window.setTimeout(() => {
      agentFocusHighlightTimer = null;
      if (agentFocusHighlights.value[0]?.token === token) {
        agentFocusHighlights.value = [];
        agentFocusActiveIndex.value = 0;
      }
    }, 2200);
  }
}

function agentFocusPolygon(rect: AgentSnapshotRect, pageContext: PdfPageContext): string {
  return [
    { x: rect.x, y: rect.y },
    { x: rect.x + rect.width, y: rect.y },
    { x: rect.x + rect.width, y: rect.y + rect.height },
    { x: rect.x, y: rect.y + rect.height },
  ].map((corner) => {
    const point = pageContext.transform.toPixels(corner);
    return `${point.x.toFixed(2)},${point.y.toFixed(2)}`;
  }).join(" ");
}

function agentFocusHighlightsForPage(pageIndex: number): AgentFocusHighlight[] {
  return agentFocusHighlights.value.filter((highlight) => highlight.pageIndex === pageIndex);
}

function agentFocusPolygonForHighlight(
  highlight: AgentFocusHighlight,
  pageContext: PdfPageContext,
): string {
  return highlight.rect ? agentFocusPolygon(highlight.rect, pageContext) : "";
}

function cancelAgentFocusSearch(): void {
  if (!agentFocusSearchController) return;
  agentFocusSearchController.abort();
  agentFocusSearchController = null;
}

function getSearch(): SearchCapability | null {
  const kernel = kernelRef.value;
  if (!kernel || !activePaperId.value) return null;
  return kernel.tryCapability(SearchToken, documentId.value);
}

function rectFromSearchBounds(bounds: {
  x: number;
  y: number;
  width: number;
  height: number;
}): AgentSnapshotRect | null {
  if (![bounds.x, bounds.y, bounds.width, bounds.height].every(Number.isFinite)) return null;
  if (bounds.width < 0 || bounds.height < 0) return null;
  return { x: bounds.x, y: bounds.y, width: bounds.width, height: bounds.height };
}

function figureSearchQueries(figure: string | number): string[] {
  const raw = String(figure).trim();
  const match = /(?:figure|fig\.?|图)\s*([0-9]+[a-z]?(?:[.-][0-9a-z]+)*)/i.exec(raw);
  const value = match?.[1] ?? raw;
  if (!value) return [];
  return [
    `Figure ${value}`,
    `Fig. ${value}`,
    `Fig ${value}`,
    `图 ${value}`,
    `图${value}`,
  ];
}

async function searchAgentTextRect(
  search: SearchCapability,
  pageIndex: number,
  text: string,
  signal: AbortSignal,
): Promise<AgentSnapshotRect | null> {
  const query = text.replace(/\s+/g, " ").trim();
  if (!query) return null;
  const attempts = [query];
  const sentence = query.split(/(?<=[.!?。！？])\s+/)[0]?.trim();
  if (sentence && sentence.length >= 8 && sentence.length < query.length) attempts.push(sentence);
  if (query.length > 120) attempts.push(query.slice(0, 120).trim());
  const words = query.split(/\s+/);
  if (words.length > 12) attempts.push(words.slice(0, 12).join(" "));
  const seen = new Set<string>();
  for (const attempt of attempts) {
    if (signal.aborted) return null;
    const key = attempt.toLowerCase();
    if (!attempt || seen.has(key)) continue;
    seen.add(key);
    try {
      const hits = await search.findAll({ text: attempt }, { signal, snippets: false });
      const hit = hits.find((item) => item.pageIndex === pageIndex && item.bounds);
      if (hit?.bounds) {
        const rect = rectFromSearchBounds(hit.bounds);
        if (rect) return rect;
      }
    } catch {
      if (signal.aborted) return null;
    }
  }
  return null;
}

async function locateAgentFocusRect(
  pageIndex: number,
  payload: Pick<AgentFocusTarget, "quote" | "kind" | "figure">,
  signal: AbortSignal,
): Promise<AgentSnapshotRect | null> {
  const search = getSearch();
  if (!search) return null;
  const quote = payload.quote?.trim();
  if (quote) {
    const found = await searchAgentTextRect(search, pageIndex, quote, signal);
    if (found) return found;
  }
  if (payload.kind === "figure" && payload.figure !== undefined) {
    for (const query of figureSearchQueries(payload.figure)) {
      if (signal.aborted) return null;
      const found = await searchAgentTextRect(search, pageIndex, query, signal);
      if (found) return found;
    }
  }
  return null;
}

function normalizeAgentFocusTarget(
  payload: AgentFocusTarget,
  maxPage: number,
): AgentFocusTarget | null {
  if (!Number.isFinite(payload.pageIndex)) return null;
  const target: AgentFocusTarget = {
    pageIndex: Math.max(0, Math.min(maxPage, Math.floor(payload.pageIndex))),
  };
  const rect = validAgentFocusRect(payload.rect);
  if (rect) target.rect = rect;
  const quote = payload.quote?.trim();
  if (quote) target.quote = quote;
  if (payload.kind) target.kind = payload.kind;
  if (payload.figure !== undefined) target.figure = payload.figure;
  return target;
}

function agentFocusHighlightKey(
  pageIndex: number,
  rect: AgentSnapshotRect | null,
  target: AgentFocusTarget,
): string {
  if (rect) {
    return `rect:${pageIndex}:${rect.x}:${rect.y}:${rect.width}:${rect.height}`;
  }
  return [
    "page",
    pageIndex,
    target.kind ?? "",
    target.figure ?? "",
    target.quote?.replace(/\s+/g, " ").trim().toLowerCase() ?? "",
  ].join(":");
}

function revealAgentFocusTarget(index: number, zoom?: number): void {
  const highlight = agentFocusHighlights.value[index];
  const stage = getStage();
  if (!highlight || !stage) return;
  if (highlight.rect || zoom !== undefined) {
    stage.reveal(highlight.pageIndex, {
      ...(highlight.rect ? { rect: highlight.rect } : {}),
      align: { x: "center", y: "center" },
      zoom: zoom !== undefined ? { level: zoom } : "keep",
      behavior: "smooth",
    });
  } else {
    stage.goToPage(highlight.pageIndex, { behavior: "smooth" });
  }
  scheduleAgentContextSync();
}

function activateAgentFocusTarget(index: number, zoom?: number): void {
  const count = agentFocusHighlights.value.length;
  if (!count) return;
  const normalized = ((index % count) + count) % count;
  agentFocusActiveIndex.value = normalized;
  revealAgentFocusTarget(normalized, zoom);
}

function advanceAgentFocusTarget(): void {
  if (agentFocusHighlights.value.length < 2) return;
  activateAgentFocusTarget(agentFocusActiveIndex.value + 1);
}

async function handleAgentFocusPdf(payload: AgentFocusPdfPayload): Promise<void> {
  if (!Number.isFinite(payload.pageIndex)) return;
  const requestSeq = ++agentFocusRequestSeq;
  cancelAgentFocusSearch();
  if (!getStage()) return;
  const maxPage = Math.max(0, toolbar.pageCount - 1);
  const rawTargets = payload.targets?.length ? payload.targets : [payload];
  const normalized = rawTargets
    .map((target) => normalizeAgentFocusTarget(target, maxPage))
    .filter((target): target is AgentFocusTarget => target !== null);
  if (!normalized.length) return;
  const zoom = typeof payload.zoom === "number" && Number.isFinite(payload.zoom) && payload.zoom > 0
    ? Math.min(4, Math.max(0.25, payload.zoom))
    : undefined;
  clearAgentFocusHighlight();
  const needsSearch = normalized.some((target) => !target.rect && (
    Boolean(target.quote) || (target.kind === "figure" && target.figure !== undefined)
  ));
  const controller = needsSearch ? new AbortController() : null;
  if (controller) agentFocusSearchController = controller;
  const resolved: Array<{ pageIndex: number; rect: AgentSnapshotRect | null; kind?: string }> = [];
  const seen = new Set<string>();
  try {
    for (const target of normalized) {
      if (requestSeq !== agentFocusRequestSeq || controller?.signal.aborted) return;
      let rect = target.rect ?? null;
      if (!rect && controller && (
        target.quote || (target.kind === "figure" && target.figure !== undefined)
      )) {
        rect = await locateAgentFocusRect(target.pageIndex, target, controller.signal);
        if (requestSeq !== agentFocusRequestSeq || controller.signal.aborted) return;
      }
      const key = agentFocusHighlightKey(target.pageIndex, rect, target);
      if (seen.has(key)) continue;
      seen.add(key);
      resolved.push({
        pageIndex: target.pageIndex,
        rect,
        ...(target.kind ? { kind: target.kind } : {}),
      });
    }
  } finally {
    if (controller && agentFocusSearchController === controller) {
      agentFocusSearchController = null;
    }
  }
  if (requestSeq !== agentFocusRequestSeq || controller?.signal.aborted) return;
  if (!resolved.length) return;
  showAgentFocusHighlights(resolved, resolved.length === 1);
  activateAgentFocusTarget(0, zoom);
}

const zoomPercent = computed(() => Math.round((typeof zoom.value === "number" ? zoom.value : toolbar.zoomLevel) * 100));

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
  unbindViewerCapabilities();
  agentFocusRequestSeq += 1;
  cancelAgentFocusSearch();
  abortAgentSnapshots();
  clearAgentSelection();
  if (agentContextFrame !== null) {
    window.cancelAnimationFrame(agentContextFrame);
    agentContextFrame = null;
  }
  if (unsubscribeKernel) {
    unsubscribeKernel();
    unsubscribeKernel = null;
  }
  kernelRef.value = null;
  viewerContextTick.value += 1;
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

function isCurrentMetadataRequest(request: number, target: string, targetAttachment: string | null): boolean {
  return request === metadataRequest
    && activePaperId.value === target
    && attachmentId.value === targetAttachment;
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
    if (!isCurrentMetadataRequest(request, target, targetAttachment)) return;
    pdfMetadata.value = result;
  } catch (error) {
    if (!isCurrentMetadataRequest(request, target, targetAttachment)) return;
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

function withStage(action: (stage: StageCapability) => void): void {
  const stage = getStage();
  if (!stage) return;
  action(stage);
  window.requestAnimationFrame(refreshDocState);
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
    const currentZoom = stage.getZoomLevel();
    toolbar.zoomLevel = currentZoom;
    toolbar.zoomMode = stage.getZoomMode();
    if (typeof zoom.value === "number" && zoom.value !== currentZoom) zoom.value = currentZoom;
    const currentPage = stage.getCurrentPageIndex();
    if (page.value !== currentPage) page.value = currentPage;
  }
  ensureViewerCapabilities();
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
  const clamped = Math.max(0, Math.min(Math.max(0, toolbar.pageCount - 1), index));
  withStage((stage) => stage.goToPage(clamped));
}

function zoomIn(): void {
  withStage((stage) => stage.zoomIn());
}

function zoomOut(): void {
  withStage((stage) => stage.zoomOut());
}

function resetZoom(): void {
  withStage((stage) => stage.zoomTo(1));
}

function fitWidth(): void {
  withStage((stage) => stage.fitWidth());
}

function scrollViewer(deltaY: number): void {
  withStage((stage) => stage.scrollBy({ top: deltaY, behavior: "smooth" }));
}

function retryViewer(): void {
  flushAllNotes();
  teardownViewerBinding();
  nativeFallback.value = false;
  loadFailure.value = "";
  toolbar.ready = false;
  toolbar.pageCount = 0;
  selectedId.value = null;
  clearAgentFocusHighlight();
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

function showImmersiveToolbar(): void {
  clearToolbarHideTimer();
  immersiveToolbarVisible.value = true;
  syncImmersiveTitlebar();
}

function revealImmersiveToolbar(delay = 2600): void {
  showImmersiveToolbar();
  if (delay > 0) ensureToolbarHideScheduled(delay);
}

function focusToolbar(): void {
  if (!fullscreen.value) return;
  toolbarFocused = true;
  showImmersiveToolbar();
}

function blurToolbar(): void {
  toolbarFocused = false;
  if (fullscreen.value) ensureToolbarHideScheduled(1000);
}

function applyFullscreenState(active: boolean, announce = false): void {
  const changed = fullscreen.value !== active;
  fullscreen.value = active;
  document.documentElement.classList.toggle("pdf-immersive", active);
  if (active) {
    if (changed || announce) revealImmersiveToolbar(2600);
  } else {
    toolbarPointerInside = false;
    toolbarFocused = false;
    showImmersiveToolbar();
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

async function toggleFullscreen(): Promise<void> {
  if (fullscreenBusy.value) return;
  const next = !fullscreen.value;
  fullscreenBusy.value = true;
  try {
    await currentWindow.setFullscreen(next);
    applyFullscreenState(next, true);
  } catch (error) {
    ui.showToast(t(`pdfViewer.${next ? "enter" : "exit"}FullscreenFailed`, { error: errorMessage(error) }), true);
  } finally {
    fullscreenBusy.value = false;
  }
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
    showImmersiveToolbar();
    return;
  }
  if (immersiveToolbarVisible.value && !toolbarPointerInside && !toolbarFocused) {
    ensureToolbarHideScheduled(1200);
  }
}

function onToolbarPointerEnter(): void {
  if (!fullscreen.value) return;
  toolbarPointerInside = true;
  showImmersiveToolbar();
}

function onToolbarPointerLeave(): void {
  toolbarPointerInside = false;
  if (fullscreen.value) ensureToolbarHideScheduled(1000);
}

function onToolbarFocusIn(): void {
  focusToolbar();
}

function onToolbarFocusOut(event: FocusEvent): void {
  const container = event.currentTarget;
  const next = event.relatedTarget;
  if (container instanceof HTMLElement && next instanceof Node && container.contains(next)) return;
  blurToolbar();
}

function onDocumentFocusIn(event: FocusEvent): void {
  if (!fullscreen.value || !props.standalone) return;
  const target = event.target;
  if (!(target instanceof Element) || !target.closest("#desktop-titlebar")) return;
  focusToolbar();
}

function onDocumentFocusOut(event: FocusEvent): void {
  if (!fullscreen.value || !props.standalone) return;
  const next = event.relatedTarget;
  if (next instanceof Element && next.closest("#desktop-titlebar")) return;
  blurToolbar();
}

function currentWindowViewState(): PdfWindowViewState {
  let pageNumber = page.value + 1;
  let anchorX: number | null = null;
  let anchorY: number | null = null;
  try {
    const anchor = getStage()?.getViewpoint().anchor;
    if (anchor) {
      pageNumber = anchor.pageIndex + 1;
      anchorX = anchor.fractionX;
      anchorY = anchor.fractionY;
    }
  } catch {
    // Keep page/zoom state even if the viewpoint query is unavailable.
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

async function movePdfWindow(
  busy: { value: boolean },
  guard: boolean,
  failKey: string,
  move: (target: string, view: PdfWindowViewState, windowTitle: string) => Promise<void>,
): Promise<void> {
  const target = activePaperId.value;
  if (guard || busy.value || !target) return;
  busy.value = true;
  try {
    await flushAllNotesComplete();
    const view = currentWindowViewState();
    const windowTitle = paper.value?.title || paper.value?.shortTitle || title.value;
    await move(target, view, windowTitle);
  } catch (error) {
    ui.showToast(t(failKey, { error: errorMessage(error) }), true);
  } finally {
    busy.value = false;
  }
}

function detachToWindow(): Promise<void> {
  return movePdfWindow(detaching, props.standalone, "pdfViewer.detachFailed", async (target, view, windowTitle) => {
    await openPdfWindowApi(target, windowTitle, view);
    await exitFullscreenIfNeeded();
    ui.closePdfTab(target);
    ui.showToast(t("pdfViewer.detached"));
  });
}

function restoreToMainWindow(): Promise<void> {
  return movePdfWindow(restoring, !props.standalone, "pdfViewer.restoreFailed", async (target, view) => {
    await exitFullscreenIfNeeded();
    await restorePdfWindowApi(target, view);
    await currentWindow.close();
  });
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
    else byPage.set(pageIndex, [...quads]);
  }
  if (!byPage.size) return null;
  const pages: PdfAnnotationPage[] = [...byPage.entries()]
    .sort(([left], [right]) => left - right)
    .map(([pageIndex, quads]) => ({ pageIndex, quads }));
  let quote = "";
  try {
    quote = (await selection.readText()).trim();
  } catch {
    quote = "";
  }
  return { pages, quote: quote.slice(0, MAX_QUOTE_LENGTH) };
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
    const payload = (pending ? await pending : null) ?? await captureSelectionPayload();
    if (!payload) return;
    const target = activePaperId.value;
    if (!target) return;
    const kind: PdfAnnotationKind = action === "note" ? "highlight" : action;
    const created = await pdf.createAnnotation(target, {
      ...(attachmentId.value ? { attachmentId: attachmentId.value } : {}),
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

const markActions = computed<Array<{ action: MarkAction; icon: IconName; label: string }>>(() => [
  { action: "highlight", icon: "highlighter", label: pdfKindLabel("highlight") },
  { action: "underline", icon: "underline", label: pdfKindLabel("underline") },
  { action: "strikeout", icon: "strikethrough", label: pdfKindLabel("strikeout") },
  { action: "note", icon: "message-square", label: t("pdfViewer.addNote") },
]);

const pageInputBindings = computed(() => ({
  active: overlayVisible.value,
  page: page.value + 1,
  pageCount: toolbar.pageCount,
  ready: toolbar.ready,
  onGo: (target: number) => goToPage(target - 1),
}));

const toolbarControlBindings = computed(() => ({
  active: overlayVisible.value,
  notesOpen: notesOpen.value,
  infoOpen: infoOpen.value,
  agentOpen: agentOpen.value,
  agentEnabled: true,
  movingWindow: movingPdfWindow.value,
  windowStandalone: props.standalone,
  canToggleWindow: Boolean(activePaperId.value),
  onToggleNotes: toggleNotes,
  onToggleInfo: toggleMetadata,
  onToggleWindow: togglePdfWindow,
  onToggleAgent: toggleAgent,
}));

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
  clearAgentFocusHighlight();
  viewRestored = !id;
  notesOpen.value = id ? (initialView.notes ?? false) : false;
  if (id) void pdf.loadAnnotations(id);
  else pdf.clearAnnotations();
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

watch(() => ui.pendingPdfRestore, (pending) => {
  if (!pending || pending.paperId !== activePaperId.value) return;
  const restored = ui.takePendingPdfRestore(pending.paperId);
  if (restored) applyRestoredView(restored);
});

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
      const pageIndex = annotationPages(found)[0]?.pageIndex ?? found.pageIndex;
      withStage((stage) => stage.goToPage(pageIndex));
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
  return target instanceof HTMLElement
    && (target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName));
}

const KEY_ACTIONS: Record<string, () => void> = {
  PageUp: () => goToPage(page.value - 1),
  ArrowLeft: () => goToPage(page.value - 1),
  PageDown: () => goToPage(page.value + 1),
  ArrowRight: () => goToPage(page.value + 1),
  ArrowUp: () => scrollViewer(-120),
  ArrowDown: () => scrollViewer(120),
  "+": zoomIn,
  "=": zoomIn,
  "-": zoomOut,
  "_": zoomOut,
  "0": fitWidth,
};

function onKey(event: KeyboardEvent): void {
  if (!props.standalone && !overlayVisible.value) return;
  if (event.key === "F11") {
    event.preventDefault();
    void toggleFullscreen();
    return;
  }
  if (event.key === "Escape") {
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
    if (agentFullscreen.value) {
      event.preventDefault();
      agentFullscreen.value = false;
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
  if (infoOpen.value || event.ctrlKey || event.metaKey || event.altKey) return;
  if (isEditableTarget(event.target) || isEditableTarget(document.activeElement)) return;
  if (agentFullscreen.value) return;
  const action = KEY_ACTIONS[event.key];
  if (!action) return;
  event.preventDefault();
  action();
}

watch(overlayVisible, (visible) => {
  if (visible) {
    void refreshFullscreenState();
    return;
  }
  clearAgentFocusHighlight();
  abortAgentSnapshots();
  flushAllNotes();
  colorPaletteOpen.value = false;
  infoOpen.value = false;
  agentFullscreen.value = false;
  document.documentElement.classList.remove("pdf-agent-fullscreen");
  if (!props.standalone && fullscreen.value) void exitFullscreenIfNeeded();
});

watch(agentOpen, (open) => {
  if (!open) {
    agentFullscreen.value = false;
    document.documentElement.classList.remove("pdf-agent-fullscreen");
    clearAgentFocusHighlight();
    abortAgentSnapshots();
  }
});

watch(agentFullscreen, (active) => {
  document.documentElement.classList.toggle("pdf-agent-fullscreen", active);
});

onMounted(async () => {
  document.addEventListener("keydown", onKey);
  document.addEventListener("focusin", onDocumentFocusIn);
  document.addEventListener("focusout", onDocumentFocusOut);
  window.addEventListener("pointermove", onOverlayPointerMove, { passive: true });
  syncAgentShellWidth();
  if (typeof ResizeObserver !== "undefined" && shellRef.value) {
    shellResizeObserver = new ResizeObserver(() => syncAgentShellWidth());
    shellResizeObserver.observe(shellRef.value);
  }
  try {
    unlistenResized = await currentWindow.onResized(() => {
      syncAgentShellWidth();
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
  shellResizeObserver?.disconnect();
  shellResizeObserver = null;
  unlistenResized?.();
  unlistenCloseRequested?.();
  if (!props.standalone && fullscreen.value) {
    void currentWindow.setFullscreen(false).catch(() => undefined);
  }
  if (props.standalone || fullscreen.value) {
    document.documentElement.classList.remove("pdf-immersive");
    document.documentElement.classList.remove("pdf-titlebar-visible");
  }
  document.documentElement.classList.remove("pdf-agent-fullscreen");
  if (thumbnailResizeDragging) stopThumbnailResize();
  if (agentResizeDragging) stopAgentResize();
  if (agentContextFrame !== null) {
    window.cancelAnimationFrame(agentContextFrame);
    agentContextFrame = null;
  }
  clearAgentFocusHighlight();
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
      'is-agent-fullscreen': agentFullscreen,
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
          <AppIcon name="arrow-left" />
        </button>
        <span class="pdf-overlay-name">{{ title }}</span>
        <PdfPageInput v-bind="pageInputBindings" />
      </div>
      <PdfToolbarControls v-bind="toolbarControlBindings" />
    </div>
    <Teleport v-if="standalone" defer to="#desktop-titlebar-pdf-status">
      <PdfPageInput v-bind="pageInputBindings" />
    </Teleport>
    <Teleport v-if="standalone" defer to="#desktop-titlebar-pdf-tools">
      <div
        class="pdf-titlebar-tools"
        @pointerenter="onToolbarPointerEnter"
        @pointerleave="onToolbarPointerLeave"
        @focusin="onToolbarFocusIn"
        @focusout="onToolbarFocusOut"
      >
        <PdfToolbarControls v-bind="toolbarControlBindings" />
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
        <div ref="readerStageRef" class="pdf-reader-stage" :id="domId('pdf-reader-stage')">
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
                      :class="{
                        'is-selected': selectedId === mark.annotation.id,
                        'is-pending': mark.annotation.status === 'pending',
                      }"
                      :data-annotation-id="mark.annotation.id"
                      :data-annotation-status="mark.annotation.status || 'confirmed'"
                      :data-annotation-source="mark.annotation.source || 'user'"
                      @click.stop="openAnnotationNote(mark.annotation, pageContext.pageIndex)"
                    >
                      <template v-if="mark.annotation.kind === 'highlight'">
                        <polygon
                          v-for="(quad, quadIndex) in mark.quads"
                          :key="quadIndex"
                          class="pdf-mark-highlight"
                          :points="annotationQuadPolygon(quad, pageContext)"
                          :fill="mark.annotation.color"
                        />
                      </template>
                      <template v-else>
                        <line
                          v-for="(line, lineIndex) in annotationMarkLines(mark.annotation, mark.quads, pageContext)"
                          :key="lineIndex"
                          class="pdf-mark-line"
                          :x1="line.x1"
                          :y1="line.y1"
                          :x2="line.x2"
                          :y2="line.y2"
                          :stroke="mark.annotation.color"
                        />
                        <line
                          v-for="(line, lineIndex) in annotationMarkLines(mark.annotation, mark.quads, pageContext)"
                          :key="`hit-${lineIndex}`"
                          class="pdf-mark-hit"
                          :x1="line.x1"
                          :y1="line.y1"
                          :x2="line.x2"
                          :y2="line.y2"
                        />
                      </template>
                      <g
                        v-if="mark.annotation.status === 'pending'"
                        class="pdf-mark-pending-badge"
                        :transform="annotationNoteBadgeTransform(mark.quads, pageContext)"
                        role="button"
                        tabindex="0"
                        :aria-label="t('agent.ui.toolPendingHighlight')"
                        @pointerdown.stop
                        @click.stop="focusAnnotation(mark.annotation, false, pageContext.pageIndex)"
                        @keydown.enter.prevent="focusAnnotation(mark.annotation, false, pageContext.pageIndex)"
                      >
                        <title>{{ t("agent.ui.toolPendingHighlight") }}</title>
                        <circle r="7.5" />
                        <text text-anchor="middle" dominant-baseline="central" y="0.5">!</text>
                      </g>
                      <g
                        v-else-if="mark.showNoteBadge"
                        class="pdf-mark-note-badge"
                        :transform="annotationNoteBadgeTransform(mark.quads, pageContext)"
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
                    <g
                      v-for="highlight in agentFocusHighlightsForPage(pageContext.pageIndex)"
                      :key="`${highlight.token}-${highlight.targetIndex}`"
                      class="pdf-agent-focus-highlight"
                      :class="{
                        'is-multi': agentFocusHighlights.length > 1,
                        'is-active': agentFocusHighlights.length > 1
                          && highlight.targetIndex === agentFocusActiveIndex,
                        'is-kind-figure': highlight.kind === 'figure',
                        'is-kind-passage': highlight.kind === 'passage',
                        'is-kind-page': highlight.kind === 'page',
                      }"
                      aria-hidden="true"
                    >
                      <template v-if="highlight.rect">
                        <polygon
                          class="pdf-agent-focus-highlight__outline"
                          :points="agentFocusPolygonForHighlight(highlight, pageContext)"
                        />
                      </template>
                      <rect
                        v-else
                        class="pdf-agent-focus-highlight__page"
                        x="3"
                        y="3"
                        :width="Math.max(0, pageContext.transform.contentWidth - 6)"
                        :height="Math.max(0, pageContext.transform.contentHeight - 6)"
                        rx="6"
                      />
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
                      @pointerdown.stop="stashSelection"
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
                      <button
                        v-for="action in markActions"
                        :key="action.action"
                        type="button"
                        class="pdf-selection-btn"
                        :class="{ 'is-note': action.action === 'note' }"
                        :data-mark-action="action.action"
                        :data-tooltip="action.label"
                        :aria-label="action.label"
                        :disabled="creating"
                        @click="markSelection(action.action)"
                      >
                        <AppIcon :name="action.icon" />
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
          <div
            v-if="agentFocusHighlights.length > 1"
            class="pdf-agent-focus-nav"
            role="group"
            :aria-label="t('pdfViewer.agentCitationNavAria')"
          >
            <span class="pdf-agent-focus-nav__count" aria-live="polite">
              {{ agentFocusActiveIndex + 1 }} / {{ agentFocusHighlights.length }}
            </span>
            <button
              type="button"
              class="pdf-agent-focus-nav__next"
              :aria-label="t('pdfViewer.agentCitationNext')"
              @click.stop="advanceAgentFocusTarget"
            >
              {{ t("pdfViewer.agentCitationNext") }}
              <AppIcon name="chevron-right" />
            </button>
          </div>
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
              <AppIcon name="minus" />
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
              <AppIcon name="plus" />
            </button>
          </div>
        </div>
        <aside class="pdf-notes-panel" :class="{ 'is-open': notesOpen }" :id="domId('pdf-notes-panel')" :aria-label="t('pdfViewer.notesPanelAria')">
          <div class="pdf-notes-head">
            <strong>{{ t("pdfViewer.notesTitle") }} <span class="pdf-notes-count">{{ paperAnnotations.length }}</span></strong>
            <button type="button" class="pdf-icon-btn pdf-notes-close" :id="domId('pdf-notes-close')" :data-tooltip="t('pdfViewer.notesHideTooltip')" :aria-label="t('pdfViewer.notesHideAria')" @click="notesOpen = false">
              <AppIcon name="x" />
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
                :class="{
                  'is-selected': selectedId === annotation.id,
                  'is-pending': annotation.status === 'pending',
                }"
                :data-annotation-id="annotation.id"
                :data-annotation-status="annotation.status || 'confirmed'"
                :data-annotation-source="annotation.source || 'user'"
              >
                <button type="button" class="pdf-note-card-head" @click="focusAnnotation(annotation)">
                  <span class="pdf-note-card-meta">
                    <span class="pdf-note-page">{{ annotationPageLabel(annotation) }}</span>
                    <span class="pdf-note-kind">{{ pdfKindLabel(annotation.kind) }}</span>
                  </span>
                  <span v-if="annotation.status === 'pending'" class="pdf-note-pending">
                    {{ t("agent.ui.toolPendingHighlight") }}
                  </span>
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
                      <AppIcon name="pencil" />
                    </button>
                    <button
                      type="button"
                      class="pdf-note-delete pdf-icon-btn"
                      :data-tooltip="t('pdfViewer.deleteAnnotation')"
                      :aria-label="t('pdfViewer.deleteAnnotation')"
                      :disabled="deletingIds.has(annotation.id)"
                      @click="deleteAnnotation(annotation)"
                    >
                      <AppIcon name="trash-2" />
                    </button>
                  </div>
                </div>
              </li>
            </ul>
          </div>
        </aside>
        <aside
          v-if="agentOpen"
          ref="agentPanelRef"
          class="pdf-agent-panel"
          :class="{ 'is-fullscreen': agentFullscreen }"
          :id="domId('pdf-agent-panel')"
          :style="{ '--pdf-agent-width': `${displayedAgentWidth}px` }"
          :aria-label="t('agent.ui.sidebarLabel')"
        >
          <div
            v-if="!agentFullscreen"
            class="pdf-agent-resizer"
            role="separator"
            aria-orientation="vertical"
            :aria-label="t('agent.ui.sidebarResize')"
            @pointerdown="startAgentResize"
            @dblclick="resetAgentWidth"
          ></div>
          <AgentPanel
            :key="agentPaperId || 'local'"
            :paper-id="agentPaperId"
            :attachment-id="attachmentId"
            :page-index="page"
            :page-size="agentPageSize"
            :rotation="agentRotation"
            :viewport="agentViewport"
            :selection="agentSelection"
            :focus="agentFocus"
            :fullscreen="agentFullscreen"
            :capture-snapshot="captureAgentSnapshot"
            @toggle-fullscreen="agentFullscreen = !agentFullscreen"
            @close="closeAgent"
            @annotations-changed="reloadAnnotations"
            @focus-pdf="handleAgentFocusPdf"
          />
        </aside>
      </div>
    </div>
    <PdfMetadataDialog
      v-if="infoOpen"
      :active="overlayVisible"
      :loading="metadataLoading"
      :error="metadataError"
      :metadata="pdfMetadata"
      @close="closeMetadata"
      @retry="loadMetadata"
    />
  </div>
</template>
