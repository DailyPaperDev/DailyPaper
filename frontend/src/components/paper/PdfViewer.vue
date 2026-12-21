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
import { DocumentGate, Viewer } from "@embedpdf/vue/runtime";
import type { Kernel, OpenInput, PageContextValue } from "@embedpdf/vue/runtime";
import { RenderLayer } from "@embedpdf/vue/render";
import { SelectionHandles, SelectionLayer, SelectionMenu, SelectionToken } from "@embedpdf/vue/selection";
import type { SelectionCapability } from "@embedpdf/vue/selection";
import { Scrollbar, Stage, StageToken } from "@embedpdf/vue/stage";
import type { StageCapability } from "@embedpdf/vue/stage";
import {
  PDF_KIND_LABELS,
  PDF_MARK_COLORS,
  annotationPageLabel,
  annotationPages,
  annotationQuoteLabel,
  annotationsForPage,
  quadCorners,
  quadNumbers,
  withAlpha,
} from "../../domain/pdfAnnotations";
import { currentRouteTarget, useRouteWriter } from "../../composables/useUrlQuery";
import { iconSvg } from "../../domain";
import {
  parsePdfAnnotationId,
  parsePdfFitWidth,
  parsePdfNotes,
  parsePdfPage,
  parsePdfPaperId,
  parsePdfZoomPercent,
} from "../../domain/urlState";
import { isTauri } from "@tauri-apps/api/core";
import { pdfFileUrl, readLocalPdfBytes } from "../../services/pdf";
import { useContentStore } from "../../stores/content";
import { usePdfStore } from "../../stores/pdf";
import { useThemeStore } from "../../stores/theme";
import { useUiStore } from "../../stores/ui";
import type { PdfAnnotation, PdfAnnotationKind, PdfAnnotationPage } from "../../types/api";

type MarkAction = PdfAnnotationKind | "note";

interface SelectionPayload {
  pages: PdfAnnotationPage[];
  quote: string;
}

const MAX_QUOTE_LENGTH = 4000;
const SCROLLBAR_MIN_THUMB = 36;

const MARK_COLOR_KEY = "dailypaper.pdfMarkColor";

function isNarrowScreen(): boolean {
  return window.matchMedia("(max-width: 900px)").matches;
}

function loadMarkColor(): string {
  try {
    const stored = window.localStorage.getItem(MARK_COLOR_KEY);
    if (stored && PDF_MARK_COLORS.some((item) => item.value === stored)) return stored;
  } catch {
    // ignore storage failures
  }
  return PDF_MARK_COLORS[0].value;
}

function errorText(error: unknown): string {
  if (error instanceof Error) return error.message;
  if (typeof error === "string") return error;
  return "未知错误";
}

const route = useRoute();
const urlWriter = useRouteWriter();
const ui = useUiStore();
const content = useContentStore();
const pdf = usePdfStore();
const theme = useThemeStore();

const paperId = computed(() => ui.pdfViewerId);
const activePaperId = ref<string | null>(null);
const documentId = computed(() => (activePaperId.value ? `dailypaper-${activePaperId.value}` : "dailypaper"));
const paper = computed(() => paperId.value ? content.paperById(paperId.value) : null);
const title = computed(() => paper.value?.shortTitle || paper.value?.title || "本地 PDF");
const desktopPdfBlobUrl = ref("");
const url = computed(() => {
  if (!paperId.value) return "";
  return isTauri() ? desktopPdfBlobUrl.value : pdfFileUrl(paperId.value);
});
const fileName = computed(() => pdf.localPdf(paperId.value || "")?.fileName || "dailypaper.pdf");

const markColor = ref<string>(loadMarkColor());
const activeMarkColor = computed(() => PDF_MARK_COLORS.find((item) => item.value === markColor.value) ?? PDF_MARK_COLORS[0]);
const selectionPreviewColor = computed(() => withAlpha(markColor.value, 0.32));
const overlayStyle = computed<Record<string, string>>(() => ({
  "--epdf-text-selection": selectionPreviewColor.value,
}));
const colorPaletteOpen = ref(false);
const colorPaletteBelow = ref(false);
const colorPickerRef = ref<HTMLElement | null>(null);
const colorTriggerRef = ref<HTMLButtonElement | null>(null);
const notesOpen = ref(false);
const selectedId = ref<string | null>(null);
const creating = ref(false);
const deletingIds = reactive(new Set<string>());
const draftNotes = reactive<Record<string, string>>({});
const noteDirty = reactive<Record<string, boolean>>({});
const savedNotice = reactive<Record<string, string>>({});
const noteTimers = new Map<string, number>();
const notePending = new Set<string>();
const noteSaving = reactive<Record<string, boolean>>({});

const page = ref(0);
const zoom = ref<number | undefined>(undefined);
const toolbar = reactive({
  ready: false,
  pageCount: 0,
  zoomLevel: 1,
  zoomMode: "",
});

interface PdfRouteViewState {
  page: number | null;
  zoomPercent: number | null;
  fit: boolean;
  notes: boolean | null;
  annotationId: string | null;
}

function emptyPdfViewState(): PdfRouteViewState {
  return { page: null, zoomPercent: null, fit: false, notes: null, annotationId: null };
}

function readRouteView(paperId: string | null): PdfRouteViewState {
  if (!paperId || parsePdfPaperId(route.query) !== paperId) return emptyPdfViewState();
  return {
    page: parsePdfPage(route.query),
    zoomPercent: parsePdfZoomPercent(route.query),
    fit: parsePdfFitWidth(route.query),
    notes: parsePdfNotes(route.query),
    annotationId: parsePdfAnnotationId(route.query),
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
const canPrevPage = computed(() => toolbar.ready && page.value > 0);
const canNextPage = computed(() => toolbar.ready && page.value + 1 < toolbar.pageCount);

const initialDocuments = [{ source: loadPdfSource }];

function clearDesktopPdfBlobUrl(): void {
  if (desktopPdfBlobUrl.value) {
    URL.revokeObjectURL(desktopPdfBlobUrl.value);
    desktopPdfBlobUrl.value = "";
  }
}

function setDesktopPdfBlobUrl(bytes: Uint8Array): void {
  clearDesktopPdfBlobUrl();
  if (!isTauri()) return;
  const buffer = bytes.buffer.slice(
    bytes.byteOffset,
    bytes.byteOffset + bytes.byteLength,
  ) as ArrayBuffer;
  desktopPdfBlobUrl.value = URL.createObjectURL(new Blob([buffer], { type: "application/pdf" }));
}

async function loadPdfSource(signal: AbortSignal): Promise<OpenInput> {
  loadFailure.value = "";
  const id = activePaperId.value;
  if (!id) throw new Error("没有可打开的论文");
  try {
    const bytes = await readLocalPdfBytes(id, signal);
    if (signal.aborted) {
      const error = new Error("Aborted");
      error.name = "AbortError";
      throw error;
    }
    if (bytes.byteLength < 5 || String.fromCharCode(...bytes.slice(0, 5)) !== "%PDF-") {
      throw new Error("本地文件不是有效 PDF");
    }
    setDesktopPdfBlobUrl(bytes);
    return { kind: "bytes", id: documentId.value, bytes };
  } catch (error) {
    if (signal.aborted) throw error;
    loadFailure.value = errorText(error);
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

function syncDrafts(): void {
  for (const item of pdf.annotations) {
    if (!(item.id in draftNotes)) draftNotes[item.id] = item.note;
  }
}

function clearNoteState(): void {
  for (const timer of noteTimers.values()) window.clearTimeout(timer);
  noteTimers.clear();
  notePending.clear();
  for (const key of Object.keys(draftNotes)) delete draftNotes[key];
  for (const key of Object.keys(noteDirty)) delete noteDirty[key];
  for (const key of Object.keys(savedNotice)) delete savedNotice[key];
  for (const key of Object.keys(noteSaving)) delete noteSaving[key];
}

function clearNoteTimer(annotationId: string): void {
  const timer = noteTimers.get(annotationId);
  if (timer !== undefined) {
    window.clearTimeout(timer);
    noteTimers.delete(annotationId);
  }
}

function scheduleNoteSave(annotationId: string): void {
  clearNoteTimer(annotationId);
  noteTimers.set(annotationId, window.setTimeout(() => {
    noteTimers.delete(annotationId);
    void persistNote(annotationId);
  }, 650));
}

async function persistNote(annotationId: string): Promise<void> {
  const target = activePaperId.value;
  if (!target) return;
  if (noteSaving[annotationId]) {
    notePending.add(annotationId);
    return;
  }
  const annotation = pdf.annotations.find((item) => item.id === annotationId);
  if (!annotation) return;
  const draft = draftNotes[annotationId] ?? annotation.note;
  if (draft.trim() === annotation.note) {
    noteDirty[annotationId] = false;
    if (savedNotice[annotationId] === "保存中…") savedNotice[annotationId] = "已保存";
    return;
  }
  noteSaving[annotationId] = true;
  savedNotice[annotationId] = "保存中…";
  try {
    const updated = await pdf.updateAnnotation(target, annotationId, { note: draft });
    if (!(annotationId in draftNotes)) return;
    if ((draftNotes[annotationId] ?? "").trim() === updated.note) {
      noteDirty[annotationId] = false;
      savedNotice[annotationId] = "已保存";
    } else {
      noteDirty[annotationId] = true;
      savedNotice[annotationId] = "未保存";
      scheduleNoteSave(annotationId);
    }
  } catch (error) {
    savedNotice[annotationId] = "保存失败";
    ui.showToast(`保存备注失败：${errorText(error)}`, true);
  } finally {
    noteSaving[annotationId] = false;
    if (notePending.has(annotationId)) {
      notePending.delete(annotationId);
      if (noteDirty[annotationId]) void persistNote(annotationId);
    }
  }
}

function flushNote(annotation: PdfAnnotation): void {
  clearNoteTimer(annotation.id);
  void persistNote(annotation.id);
}

function onNoteInput(annotation: PdfAnnotation, event: Event): void {
  const value = (event.target as HTMLTextAreaElement).value;
  draftNotes[annotation.id] = value;
  noteDirty[annotation.id] = true;
  savedNotice[annotation.id] = "";
  scheduleNoteSave(annotation.id);
}

function flushAllNotes(): void {
  for (const id of [...noteTimers.keys()]) {
    clearNoteTimer(id);
    void persistNote(id);
  }
}

function focusNoteEditor(annotationId: string): void {
  const editor = document.getElementById(`pdf-note-${annotationId}`) as HTMLTextAreaElement | null;
  editor?.focus();
  editor?.scrollIntoView({ block: "nearest" });
  const card = editor?.closest(".pdf-note-card") as HTMLElement | null;
  card?.scrollIntoView({ block: "nearest" });
}

function annotationRevealRect(annotation: PdfAnnotation, pageIndex: number): { x: number; y: number; width: number; height: number } | null {
  const pages = annotationPages(annotation);
  const page = pages.find((entry) => entry.pageIndex === pageIndex) ?? pages[0];
  if (!page) return null;
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const quad of page.quads) {
    for (const [x, y] of quadCorners(quad)) {
      if (!Number.isFinite(x) || !Number.isFinite(y)) continue;
      if (x < minX) minX = x;
      if (y < minY) minY = y;
      if (x > maxX) maxX = x;
      if (y > maxY) maxY = y;
    }
  }
  if (!Number.isFinite(minX) || !Number.isFinite(minY) || !Number.isFinite(maxX) || !Number.isFinite(maxY)) return null;
  return { x: minX, y: minY, width: Math.max(0, maxX - minX), height: Math.max(0, maxY - minY) };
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
    void nextTick(() => focusNoteEditor(annotation.id));
  }
}

async function deleteAnnotation(annotation: PdfAnnotation): Promise<void> {
  const target = activePaperId.value;
  if (!target || deletingIds.has(annotation.id)) return;
  clearNoteTimer(annotation.id);
  notePending.delete(annotation.id);
  deletingIds.add(annotation.id);
  try {
    await pdf.deleteAnnotation(target, annotation.id);
    delete draftNotes[annotation.id];
    delete noteDirty[annotation.id];
    delete savedNotice[annotation.id];
    if (selectedId.value === annotation.id) selectedId.value = null;
    ui.showToast("已删除标注");
  } catch (error) {
    ui.showToast(`删除标注失败：${errorText(error)}`, true);
  } finally {
    deletingIds.delete(annotation.id);
  }
}

function selectMarkColor(color: string): void {
  if (!PDF_MARK_COLORS.some((item) => item.value === color)) return;
  markColor.value = color;
  try {
    window.localStorage.setItem(MARK_COLOR_KEY, color);
  } catch {
    // ignore storage failures
  }
}

function positionColorPalette(): void {
  const rect = colorTriggerRef.value?.getBoundingClientRect();
  colorPaletteBelow.value = Boolean(rect && rect.top < 64);
}

function openColorPalette(): void {
  positionColorPalette();
  colorPaletteOpen.value = true;
}

function closeColorPalette(restoreFocus = false): void {
  if (!colorPaletteOpen.value) return;
  colorPaletteOpen.value = false;
  if (restoreFocus) void nextTick(() => colorTriggerRef.value?.focus());
}

function onColorTriggerClick(event: MouseEvent): void {
  if (event.detail === 0) {
    if (colorPaletteOpen.value) colorPaletteOpen.value = false;
    else openColorPalette();
    return;
  }
  if (window.matchMedia("(hover: hover)").matches) {
    openColorPalette();
  } else if (colorPaletteOpen.value) {
    colorPaletteOpen.value = false;
  } else {
    openColorPalette();
  }
}

function onColorPickerPointerEnter(event: PointerEvent): void {
  if (event.pointerType === "mouse") openColorPalette();
}

function onColorPickerPointerLeave(event: PointerEvent): void {
  if (event.pointerType === "mouse") colorPaletteOpen.value = false;
}

function onColorPickerFocusOut(event: FocusEvent): void {
  const next = event.relatedTarget;
  if (next instanceof Node && colorPickerRef.value?.contains(next)) return;
  colorPaletteOpen.value = false;
}

function onColorPickerKeydown(event: KeyboardEvent): void {
  if (event.key !== "Escape" || !colorPaletteOpen.value) return;
  event.preventDefault();
  event.stopPropagation();
  closeColorPalette(true);
}

function chooseMarkColor(color: string): void {
  selectMarkColor(color);
  closeColorPalette(true);
}

function onDocumentPointerDown(event: PointerEvent): void {
  if (!colorPaletteOpen.value) return;
  const target = event.target;
  if (target instanceof Node && colorPickerRef.value?.contains(target)) return;
  colorPaletteOpen.value = false;
}

function toggleNotes(): void {
  notesOpen.value = !notesOpen.value;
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
  if (wanted.fit) stage.fitWidth();
  else if (wanted.zoomPercent !== null) stage.zoomTo(wanted.zoomPercent / 100);
  if (wanted.page !== null) {
    const index = Math.max(0, Math.min(Math.max(0, toolbar.pageCount - 1), wanted.page - 1));
    stage.goToPage(index);
  } else if (wanted.annotationId) {
    const annotation = pdf.annotations.find((item) => item.id === wanted.annotationId);
    if (annotation) stage.goToPage(annotationPages(annotation)[0]?.pageIndex ?? annotation.pageIndex);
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

function fitWidth(): void {
  const stage = getStage();
  if (!stage) return;
  stage.fitWidth();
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
  pendingView = readRouteView(activePaperId.value);
  pendingAnnotationId = pendingView.annotationId;
  viewRestored = false;
  viewerSessionKey.value += 1;
  if (activePaperId.value) void pdf.loadAnnotations(activePaperId.value);
}

function reloadAnnotations(): void {
  if (activePaperId.value) void pdf.loadAnnotations(activePaperId.value);
}

function close(): void {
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
    draftNotes[created.id] = created.note;
    noteDirty[created.id] = false;
    savedNotice[created.id] = "";
    if (action === "note") notesOpen.value = true;
    await nextTick();
    if (action === "note") {
      focusNoteEditor(created.id);
    } else {
      ui.showToast(`已添加${PDF_KIND_LABELS[created.kind]}`);
    }
  } catch (error) {
    ui.showToast(`添加标注失败：${errorText(error)}`, true);
  } finally {
    creating.value = false;
  }
}

function quadPolygon(quad: number[], pageContext: PageContextValue): string {
  return quadCorners(quad).map(([x, y]) => {
    const point = pageContext.transform.toPixels({ x, y });
    return `${point.x.toFixed(2)},${point.y.toFixed(2)}`;
  }).join(" ");
}

interface MarkLine {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
}

function markLines(annotation: PdfAnnotation, quads: number[][], pageContext: PageContextValue): MarkLine[] {
  const lines: MarkLine[] = [];
  for (const quad of quads) {
    const corners = quadCorners(quad);
    if (corners.length !== 4) continue;
    const [upperLeft, upperRight, lowerRight, lowerLeft] = corners;
    const start = annotation.kind === "strikeout"
      ? [(upperLeft[0] + lowerLeft[0]) / 2, (upperLeft[1] + lowerLeft[1]) / 2]
      : lowerLeft;
    const end = annotation.kind === "strikeout"
      ? [(upperRight[0] + lowerRight[0]) / 2, (upperRight[1] + lowerRight[1]) / 2]
      : lowerRight;
    const p1 = pageContext.transform.toPixels({ x: start[0], y: start[1] });
    const p2 = pageContext.transform.toPixels({ x: end[0], y: end[1] });
    lines.push({ x1: p1.x, y1: p1.y, x2: p2.x, y2: p2.y });
  }
  return lines;
}

function noteBadgeTransform(quads: number[][], pageContext: PageContextValue): string {
  const quad = quads[quads.length - 1] || [];
  const corners = quadCorners(quad);
  if (corners.length !== 4) return "translate(0 0)";
  const upperRight = corners[1];
  const point = pageContext.transform.toPixels({ x: upperRight[0], y: upperRight[1] });
  return `translate(${(point.x + 5).toFixed(2)} ${(point.y - 2).toFixed(2)})`;
}

watch(paperId, (id) => {
  clearDesktopPdfBlobUrl();
  colorPaletteOpen.value = false;
  teardownViewerBinding();
  clearNoteState();
  selectedId.value = null;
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
  const initialView = readRouteView(id);
  pendingView = initialView;
  pendingAnnotationId = initialView.annotationId;
  viewRestored = false;
  if (id) {
    notesOpen.value = initialView.notes ?? !isNarrowScreen();
    void pdf.loadAnnotations(id);
  } else {
    notesOpen.value = false;
    pendingView = emptyPdfViewState();
    pendingAnnotationId = null;
    viewRestored = true;
    pdf.clearAnnotations();
  }
}, { immediate: true });

watch(
  () => [pdf.annotations, pdf.annotationsLoading] as const,
  () => {
    if (!pendingAnnotationId || pdf.annotationsLoading) return;
    const wanted = pendingAnnotationId;
    pendingAnnotationId = null;
    const found = pdf.annotations.find((item) => item.id === wanted);
    if (!found) {
      if (ui.pdfViewerVisible && parsePdfAnnotationId(route.query) === wanted) {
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
    route.query.pdf,
  ],
  () => {
    if (!ui.pdfViewerVisible || !toolbar.ready || !activePaperId.value) return;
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

watch(() => pdf.annotations, syncDrafts, { immediate: true, deep: false });

function onKey(event: KeyboardEvent): void {
  if (!ui.pdfViewerVisible || event.key !== "Escape") return;
  if (colorPaletteOpen.value) {
    event.preventDefault();
    closeColorPalette(true);
    return;
  }
  close();
}

watch(() => ui.pdfViewerVisible, (visible) => {
  if (visible) return;
  flushAllNotes();
  colorPaletteOpen.value = false;
});

onMounted(() => {
  document.addEventListener("keydown", onKey);
  document.addEventListener("pointerdown", onDocumentPointerDown, true);
});
onBeforeUnmount(() => {
  document.removeEventListener("keydown", onKey);
  document.removeEventListener("pointerdown", onDocumentPointerDown, true);
  flushAllNotes();
  teardownViewerBinding();
  clearNoteState();
  clearDesktopPdfBlobUrl();
  if (activePaperId.value) pdf.clearAnnotations(activePaperId.value);
});
</script>

<template>
  <div
    class="pdf-overlay"
    :class="{ 'is-hidden': !ui.pdfViewerVisible }"
    id="pdf-viewer"
    role="dialog"
    aria-modal="true"
    :aria-hidden="ui.pdfViewerVisible ? undefined : 'true'"
    :inert="ui.pdfViewerVisible ? undefined : true"
    :aria-label="`PDF 查看器：${title}`"
    :style="overlayStyle"
  >
    <div class="pdf-overlay-bar">
      <div class="pdf-overlay-heading">
        <button type="button" class="pdf-tool-btn pdf-icon-btn" id="pdf-close-btn" data-tooltip="返回" aria-label="返回" @click="close">
          <span class="icon-svg" aria-hidden="true" v-html="iconSvg('arrow-left')"></span>
        </button>
        <span class="pdf-overlay-name">{{ title }}</span>
        <span class="pdf-page-status" id="pdf-page-status">{{ toolbar.ready ? `${page + 1} / ${toolbar.pageCount}` : "…" }}</span>
      </div>
      <div class="pdf-overlay-tools" role="toolbar" aria-label="PDF 阅读工具栏">
        <button type="button" class="pdf-tool-btn pdf-icon-btn" id="pdf-prev-page" :disabled="!canPrevPage" data-tooltip="上一页" aria-label="上一页" @click="goToPage(page - 1)">
          <span class="icon-svg" aria-hidden="true" v-html="iconSvg('chevron-left')"></span>
        </button>
        <button type="button" class="pdf-tool-btn pdf-icon-btn" id="pdf-next-page" :disabled="!canNextPage" data-tooltip="下一页" aria-label="下一页" @click="goToPage(page + 1)">
          <span class="icon-svg" aria-hidden="true" v-html="iconSvg('chevron-right')"></span>
        </button>
        <span class="pdf-zoom-group">
          <button type="button" class="pdf-tool-btn pdf-icon-btn" id="pdf-zoom-out" :disabled="!toolbar.ready" data-tooltip="缩小" aria-label="缩小" @click="zoomOut">
            <span class="icon-svg" aria-hidden="true" v-html="iconSvg('minus')"></span>
          </button>
          <span class="pdf-zoom-level" id="pdf-zoom-level" aria-live="polite">{{ zoomPercent }}%</span>
          <button type="button" class="pdf-tool-btn pdf-icon-btn" id="pdf-zoom-in" :disabled="!toolbar.ready" data-tooltip="放大" aria-label="放大" @click="zoomIn">
            <span class="icon-svg" aria-hidden="true" v-html="iconSvg('plus')"></span>
          </button>
        </span>
        <button type="button" class="pdf-tool-btn pdf-icon-btn" id="pdf-fit-width" :class="{ 'is-active': toolbar.zoomMode === 'fit-width' }" :disabled="!toolbar.ready" data-tooltip="适应宽度" aria-label="适应宽度" @click="fitWidth">
          <span class="icon-svg" aria-hidden="true" v-html="iconSvg('move-horizontal')"></span>
        </button>
        <button type="button" class="pdf-tool-btn pdf-icon-btn" id="pdf-theme-toggle" :data-tooltip="theme.resolved === 'dark' ? '浅色模式' : '深色模式'" :aria-label="theme.resolved === 'dark' ? '切换为浅色模式' : '切换为深色模式'" @click="theme.toggle()">
          <span class="icon-svg" aria-hidden="true" v-html="iconSvg(theme.resolved === 'dark' ? 'sun' : 'moon')"></span>
        </button>
        <button type="button" class="pdf-tool-btn pdf-icon-btn" id="pdf-notes-toggle" :class="{ 'is-active': notesOpen }" aria-controls="pdf-notes-panel" :aria-expanded="notesOpen" data-tooltip="标注与备注" aria-label="标注与备注" @click="toggleNotes">
          <span class="icon-svg" aria-hidden="true" v-html="iconSvg('panel-right')"></span>
          <span v-if="pdf.annotations.length" class="pdf-tool-badge">{{ pdf.annotations.length }}</span>
        </button>
        <a :href="url || undefined" target="_blank" rel="noopener noreferrer" class="pdf-tool-link pdf-icon-btn" id="pdf-new-window" data-tooltip="新窗口打开" aria-label="新窗口打开" @click="!url && $event.preventDefault()">
          <span class="icon-svg" aria-hidden="true" v-html="iconSvg('external-link')"></span>
        </a>
        <a :href="url || undefined" :download="fileName" class="pdf-tool-link pdf-icon-btn" id="pdf-download-link" data-tooltip="下载 PDF" aria-label="下载 PDF" @click="!url && $event.preventDefault()">
          <span class="icon-svg" aria-hidden="true" v-html="iconSvg('download')"></span>
        </a>
      </div>
    </div>
    <div class="pdf-overlay-body">
      <div class="pdf-reader-shell">
        <div class="pdf-reader-stage" id="pdf-reader-stage">
          <Viewer
            :key="viewerSessionKey"
            :engine="engine"
            :plugins="plugins"
            :initial-documents="initialDocuments"
            @ready="onViewerReady"
          >
            <template #fallback>
              <div class="pdf-overlay-hint" id="pdf-engine-loading">正在加载 PDF 引擎…</div>
            </template>
            <template #error="{ error }">
              <div class="pdf-native-fallback" id="pdf-engine-error">
                <div class="pdf-overlay-hint is-error" role="alert">
                  PDFium 渲染引擎启动失败，已切换为浏览器内置查看器：{{ errorText(error) }}
                  <button type="button" class="text-btn" @click="retryViewer">重试引擎</button>
                </div>
                <iframe :src="url || undefined" class="pdf-frame" :title="`PDF：${title}`"></iframe>
              </div>
            </template>
            <DocumentGate>
              <template #fallback>
                <div class="pdf-overlay-hint" id="pdf-loading">正在加载 PDF…</div>
              </template>
              <template #locked>
                <div v-if="nativeFallback" class="pdf-native-fallback">
                  <div class="pdf-overlay-hint is-error" role="alert">
                    PDF 已加密，当前为浏览器内置查看器。
                    <button type="button" class="text-btn" @click="retryViewer">重试</button>
                  </div>
                  <iframe :src="url || undefined" class="pdf-frame" :title="`PDF：${title}`"></iframe>
                </div>
                <div v-else class="pdf-overlay-hint is-error" id="pdf-locked" role="alert">
                  PDF 已加密，需要密码才能预览。
                  <button type="button" class="text-btn" id="pdf-native-fallback" @click="nativeFallback = true">使用兼容模式</button>
                </div>
              </template>
              <template #error="{ document: failedDoc }">
                <div v-if="nativeFallback" class="pdf-native-fallback">
                  <div class="pdf-overlay-hint is-error" role="alert">
                    PDFium 打开失败，当前为浏览器内置查看器：{{ loadFailure || failedDoc.error?.message || "未知错误" }}
                    <button type="button" class="text-btn" @click="retryViewer">重试</button>
                  </div>
                  <iframe :src="url || undefined" class="pdf-frame" :title="`PDF：${title}`"></iframe>
                </div>
                <div v-else class="pdf-overlay-hint is-error" id="pdf-error" role="alert">
                  {{ loadFailure || failedDoc.error?.message || "本地 PDF 加载失败" }}
                  <span class="pdf-error-actions">
                    <button type="button" class="text-btn" id="pdf-retry-btn" @click="retryViewer">重试</button>
                    <button type="button" class="text-btn" id="pdf-native-fallback" @click="nativeFallback = true">兼容模式</button>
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
                    aria-label="PDF 标注"
                  >
                    <g
                      v-for="mark in annotationsForPage(pdf.annotations, pageContext.pageIndex)"
                      :key="`${mark.annotation.id}-${pageContext.pageIndex}`"
                      class="pdf-mark"
                      :class="{ 'is-selected': selectedId === mark.annotation.id }"
                      :data-annotation-id="mark.annotation.id"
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
                      </template>
                      <g
                        v-if="mark.showNoteBadge"
                        class="pdf-mark-note-badge"
                        :transform="noteBadgeTransform(mark.quads, pageContext)"
                        role="button"
                        tabindex="0"
                        :aria-label="`查看${annotationPageLabel(mark.annotation)}标注备注`"
                        @pointerdown.stop
                        @click.stop="focusAnnotation(mark.annotation, true, pageContext.pageIndex)"
                        @keydown.enter.prevent="focusAnnotation(mark.annotation, true, pageContext.pageIndex)"
                      >
                        <title>查看备注</title>
                        <circle r="7.5" />
                        <text text-anchor="middle" dominant-baseline="central" y="0.5">注</text>
                      </g>
                    </g>
                  </svg>
                </template>
                <template #overlay>
                  <SelectionMenu :gap="8">
                    <div
                      class="pdf-selection-menu"
                      id="pdf-selection-menu"
                      role="toolbar"
                      aria-label="标记所选文本"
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
                          id="pdf-mark-color-trigger"
                          aria-haspopup="true"
                          aria-controls="pdf-color-palette"
                          :aria-expanded="colorPaletteOpen"
                          :aria-label="`画笔颜色：${activeMarkColor.name}`"
                          :data-active-color="markColor"
                          @click.stop="onColorTriggerClick"
                        >
                          <span class="pdf-color-dot" :style="{ background: markColor }" aria-hidden="true"></span>
                        </button>
                        <div v-if="colorPaletteOpen" class="pdf-color-popover" :class="{ 'is-below': colorPaletteBelow }">
                          <div class="pdf-color-swatches" id="pdf-color-palette" role="group" aria-label="画笔颜色">
                            <button
                              v-for="color in PDF_MARK_COLORS"
                              :key="color.value"
                              type="button"
                              class="pdf-color-swatch"
                              :class="{ 'is-active': markColor === color.value }"
                              :style="{ background: color.value }"
                              :data-tooltip="`画笔颜色：${color.name}`"
                              :aria-label="`画笔颜色：${color.name}`"
                              :aria-pressed="markColor === color.value"
                              :data-mark-color="color.value"
                              @click.stop="chooseMarkColor(color.value)"
                            ></button>
                          </div>
                        </div>
                      </div>
                      <span class="pdf-selection-divider" aria-hidden="true"></span>
                      <button type="button" class="pdf-selection-btn" data-mark-action="highlight" data-tooltip="高亮" aria-label="高亮" :disabled="creating" @click="markSelection('highlight')">
                        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('highlighter')"></span>
                      </button>
                      <button type="button" class="pdf-selection-btn" data-mark-action="underline" data-tooltip="下划线" aria-label="下划线" :disabled="creating" @click="markSelection('underline')">
                        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('underline')"></span>
                      </button>
                      <button type="button" class="pdf-selection-btn" data-mark-action="strikeout" data-tooltip="删除线" aria-label="删除线" :disabled="creating" @click="markSelection('strikeout')">
                        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('strikethrough')"></span>
                      </button>
                      <button type="button" class="pdf-selection-btn is-note" data-mark-action="note" data-tooltip="添加备注" aria-label="添加备注" :disabled="creating" @click="markSelection('note')">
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
        </div>
        <aside class="pdf-notes-panel" :class="{ 'is-open': notesOpen }" id="pdf-notes-panel" aria-label="标注与备注">
          <div class="pdf-notes-head">
            <strong>标注 <span class="pdf-notes-count">{{ pdf.annotations.length }}</span></strong>
            <button type="button" class="pdf-icon-btn pdf-notes-close" id="pdf-notes-close" data-tooltip="收起" aria-label="收起标注" @click="notesOpen = false">
              <span class="icon-svg" aria-hidden="true" v-html="iconSvg('x')"></span>
            </button>
          </div>
          <div class="pdf-notes-body">
            <div v-if="pdf.annotationsLoading" class="pdf-overlay-hint" id="pdf-notes-loading">正在读取标注…</div>
            <div v-else-if="pdf.annotationsError" class="pdf-overlay-hint is-error" id="pdf-notes-error" role="alert">
              {{ pdf.annotationsError }}
              <button type="button" class="text-btn" @click="reloadAnnotations">重试</button>
            </div>
            <div v-else-if="!pdf.annotations.length" class="pdf-notes-empty" id="pdf-notes-empty">
              暂无标注
            </div>
            <ul v-else class="pdf-notes-list">
              <li
                v-for="annotation in pdf.annotations"
                :key="annotation.id"
                class="pdf-note-card"
                :class="{ 'is-selected': selectedId === annotation.id }"
                :data-annotation-id="annotation.id"
              >
                <button type="button" class="pdf-note-card-head" @click="focusAnnotation(annotation)">
                  <span class="pdf-note-page">{{ annotationPageLabel(annotation) }}</span>
                  <span class="pdf-note-kind" :style="{ '--kind-color': annotation.color }">{{ PDF_KIND_LABELS[annotation.kind] }}</span>
                </button>
                <p class="pdf-note-quote">{{ annotationQuoteLabel(annotation) }}</p>
                <textarea
                  :id="`pdf-note-${annotation.id}`"
                  class="pdf-note-input"
                  :value="draftNotes[annotation.id] ?? annotation.note"
                  placeholder="备注…"
                  rows="3"
                  :aria-label="`${annotationPageLabel(annotation)}标注备注`"
                  @input="onNoteInput(annotation, $event)"
                  @blur="flushNote(annotation)"
                ></textarea>
                <div class="pdf-note-foot">
                  <span class="pdf-note-status" :class="{ 'is-error': savedNotice[annotation.id] === '保存失败' }">{{ savedNotice[annotation.id] || "" }}</span>
                  <button
                    type="button"
                    class="pdf-note-delete pdf-icon-btn"
                    data-tooltip="删除标注"
                    aria-label="删除标注"
                    :disabled="deletingIds.has(annotation.id)"
                    @click="deleteAnnotation(annotation)"
                  >
                    <span class="icon-svg" aria-hidden="true" v-html="iconSvg('trash-2')"></span>
                  </button>
                </div>
              </li>
            </ul>
          </div>
        </aside>
      </div>
    </div>
  </div>
</template>
