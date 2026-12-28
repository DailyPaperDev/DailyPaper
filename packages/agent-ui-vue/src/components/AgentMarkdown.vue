<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch, type CSSProperties } from "vue";
import {
  IncrementalAgentMarkdownParser,
  type MarkdownAlign,
  type MarkdownBlock,
  type MarkdownCitationNode,
} from "../markdown";
import {
  buildHtmlDocument,
  extractHtmlTitle,
  HTML_PDF_PAGE_MESSAGE_TYPE,
  isHtmlCodeBlock,
} from "../html";
import { buildSafeSvgDataUrl, extractSvgTitle, isSvgCodeBlock } from "../svg";
import type { AgentArtifactSaveHandler, AgentImageZoomPayload } from "../types";
import AgentCodeBlock from "./AgentCodeBlock.vue";
import AgentMarkdownInline from "./AgentMarkdownInline.vue";

const props = withDefaults(defineProps<{
  source?: string;
  blocks?: MarkdownBlock[];
  citations?: boolean;
  citationLabel?: (page: number, citation?: MarkdownCitationNode) => string;
  citationTooltip?: (page: number, citation?: MarkdownCitationNode) => string;
  compact?: boolean;
  streaming?: boolean;
  svgPreviewLabel?: string;
  svgSourceLabel?: string;
  htmlPreviewLabel?: string;
  htmlSourceLabel?: string;
  svgFullscreenLabel?: string;
  htmlFullscreenLabel?: string;
  htmlFullscreenCloseLabel?: string;
  artifactFitHeightLabel?: string;
  artifactRestoreHeightLabel?: string;
  artifactResizeHeightLabel?: string;
  blockCollapseLabel?: string;
  blockExpandLabel?: string;
  copyLabel?: string;
  copiedLabel?: string;
  copyFailedLabel?: string;
  downloadSvgLabel?: string;
  downloadHtmlLabel?: string;
  imageZoomLabel?: string;
  svgGeneratingLabel?: string;
  htmlGeneratingLabel?: string;
  saveArtifact?: AgentArtifactSaveHandler;
}>(), {
  source: "",
  citations: true,
  compact: false,
  streaming: false,
  svgPreviewLabel: "Image",
  svgSourceLabel: "Source",
  htmlPreviewLabel: "Preview",
  htmlSourceLabel: "Source",
  svgFullscreenLabel: "Fullscreen SVG",
  htmlFullscreenLabel: "Fullscreen HTML preview",
  htmlFullscreenCloseLabel: "Exit fullscreen",
  artifactFitHeightLabel: "Fill available height",
  artifactRestoreHeightLabel: "Restore default height",
  artifactResizeHeightLabel: "Drag to resize height",
  blockCollapseLabel: "Collapse",
  blockExpandLabel: "Expand",
  copyLabel: "Copy",
  copiedLabel: "Copied",
  copyFailedLabel: "Copy failed",
  downloadSvgLabel: "Download SVG",
  downloadHtmlLabel: "Download HTML",
  imageZoomLabel: "Zoom image",
  svgGeneratingLabel: "Generating SVG…",
  htmlGeneratingLabel: "Generating HTML…",
  saveArtifact: undefined,
});

const emit = defineEmits<{
  (event: "focus-citation", payload: MarkdownCitationNode): void;
  (event: "zoom-image", payload: AgentImageZoomPayload): void;
}>();

const incrementalParser = new IncrementalAgentMarkdownParser();
const parsedChunks = computed<{
  blocks: readonly MarkdownBlock[];
  keys: readonly number[];
  openFenceKey: number | null;
}>(() => {
  if (props.blocks) {
    return {
      blocks: props.blocks,
      keys: props.blocks.map((_, index) => index),
      openFenceKey: null,
    };
  }
  const result = incrementalParser.update(props.source);
  return {
    blocks: [
      ...result.frozen.map((entry) => entry.block),
      ...result.tail.map((entry) => entry.block),
    ],
    keys: [
      ...result.frozen.map((entry) => entry.key),
      ...result.tail.map((entry) => entry.key),
    ],
    openFenceKey: result.openFenceKey,
  };
});
const parsedBlocks = computed(() => parsedChunks.value.blocks);
const blockKeys = computed(() => parsedChunks.value.keys);
const openFenceKey = computed(() => parsedChunks.value.openFenceKey);
const svgPreviews = new WeakMap<MarkdownBlock, string>();
const svgTitles = new WeakMap<MarkdownBlock, string>();
const htmlDocuments = new WeakMap<MarkdownBlock, string>();
const htmlTitles = new WeakMap<MarkdownBlock, string>();
type BlockViewMode = "preview" | "source";
const svgModes = reactive<Record<number, BlockViewMode>>({});
const htmlModes = reactive<Record<number, BlockViewMode>>({});
const collapsedBlocks = reactive<Record<number, boolean>>({});
const htmlHeights = reactive<Record<number, number>>({});
const htmlFitHeights = reactive<Record<number, boolean>>({});
const htmlViewportSize = reactive({ width: 0, height: 0 });
const rootRef = ref<HTMLElement | null>(null);

interface HtmlFullscreenState {
  key: number;
  doc: string;
  code: string;
  title?: string;
}

const htmlFullscreen = ref<HtmlFullscreenState | null>(null);
const htmlFullscreenClose = ref<HTMLButtonElement | null>(null);
const htmlFullscreenFrame = ref<HTMLIFrameElement | null>(null);
const htmlFrameRefs = new Map<number, HTMLIFrameElement>();
let htmlFullscreenPreviousFocus: HTMLElement | null = null;
let htmlViewportObserver: ResizeObserver | null = null;
let htmlViewportObserved: Element[] = [];
let disposed = false;

interface HtmlResizeState {
  key: number;
  pointerId: number | undefined;
  startY: number;
  startHeight: number;
  handle: HTMLElement | null;
}

let htmlResizeState: HtmlResizeState | null = null;
const HTML_MIN_HEIGHT = 180;
const HTML_FIT_HORIZONTAL_GUTTER = 32;
const HTML_FIT_VERTICAL_GUTTER = 16;
const HTML_FIT_FALLBACK_TOOLBAR_HEIGHT = 35;

type CopyStatus = "idle" | "copied" | "failed";
const COPY_FEEDBACK_DURATION_MS = 1500;
const copyStatuses = reactive<Record<number, CopyStatus>>({});
const copyTimers = new Map<number, ReturnType<typeof setTimeout>>();

function alignmentStyle(align: MarkdownAlign): CSSProperties {
  return align ? { textAlign: align } : {};
}

type StreamingArtifactKind = "svg" | "html";

function streamingArtifactKind(block: MarkdownBlock, blockIndex: number): StreamingArtifactKind | null {
  if (!props.streaming || block.type !== "code") return null;
  const key = blockKeys.value[blockIndex];
  if (key === undefined || key !== openFenceKey.value) return null;
  if (isSvgCodeBlock(block)) return "svg";
  if (isHtmlCodeBlock(block)) return "html";
  return null;
}

function streamingArtifactLabel(kind: StreamingArtifactKind | null): string {
  return kind === "svg" ? props.svgGeneratingLabel : props.htmlGeneratingLabel;
}

function svgPreviewFor(block: MarkdownBlock): string | undefined {
  if (block.type !== "code") return undefined;
  const cached = svgPreviews.get(block);
  if (cached !== undefined) return cached || undefined;
  const src = isSvgCodeBlock(block) ? buildSafeSvgDataUrl(block.code) ?? "" : "";
  svgPreviews.set(block, src);
  return src || undefined;
}

function svgTitleFor(block: MarkdownBlock): string | undefined {
  if (block.type !== "code") return undefined;
  const cached = svgTitles.get(block);
  if (cached !== undefined) return cached || undefined;
  const title = isSvgCodeBlock(block) ? extractSvgTitle(block.code) ?? "" : "";
  svgTitles.set(block, title);
  return title || undefined;
}

function svgModeFor(key: number | undefined): BlockViewMode {
  return key !== undefined && svgModes[key] === "source" ? "source" : "preview";
}

function setSvgMode(key: number | undefined, mode: BlockViewMode): void {
  if (key !== undefined) svgModes[key] = mode;
}

function htmlDocumentFor(block: MarkdownBlock): string | undefined {
  if (block.type !== "code") return undefined;
  const cached = htmlDocuments.get(block);
  if (cached !== undefined) return cached || undefined;
  const doc = isHtmlCodeBlock(block) ? buildHtmlDocument(block.code) ?? "" : "";
  htmlDocuments.set(block, doc);
  return doc || undefined;
}

function htmlTitleFor(block: MarkdownBlock): string | undefined {
  if (block.type !== "code") return undefined;
  const cached = htmlTitles.get(block);
  if (cached !== undefined) return cached || undefined;
  const title = isHtmlCodeBlock(block) ? extractHtmlTitle(block.code) ?? "" : "";
  htmlTitles.set(block, title);
  return title || undefined;
}

function htmlModeFor(key: number | undefined): BlockViewMode {
  return key !== undefined && htmlModes[key] === "source" ? "source" : "preview";
}

function setHtmlMode(key: number | undefined, mode: BlockViewMode): void {
  if (key !== undefined) htmlModes[key] = mode;
}

function setHtmlFrameRef(key: number | undefined, element: unknown): void {
  if (key === undefined) return;
  if (typeof HTMLIFrameElement !== "undefined" && element instanceof HTMLIFrameElement) {
    htmlFrameRefs.set(key, element);
  } else {
    htmlFrameRefs.delete(key);
  }
}

function isTrustedHtmlFrame(source: MessageEventSource | null): boolean {
  if (!source) return false;
  for (const frame of htmlFrameRefs.values()) {
    if (frame.contentWindow === source) return true;
  }
  return htmlFullscreenFrame.value?.contentWindow === source;
}

function onHtmlFrameMessage(event: MessageEvent): void {
  const data = asRecord(event.data);
  if (!data || data.type !== HTML_PDF_PAGE_MESSAGE_TYPE) return;
  const page = typeof data.page === "number" ? data.page : Number(data.page);
  if (!Number.isSafeInteger(page) || page < 1) return;
  if (!isTrustedHtmlFrame(event.source)) return;
  emit("focus-citation", { type: "citation", kind: "page", page, label: "" });
}

function asRecord(value: unknown): Record<string, unknown> | undefined {
  return typeof value === "object" && value !== null && !Array.isArray(value)
    ? value as Record<string, unknown>
    : undefined;
}

function isBlockCollapsed(key: number | undefined): boolean {
  return key !== undefined && collapsedBlocks[key] === true;
}

function toggleBlockCollapsed(key: number | undefined): void {
  if (key === undefined) return;
  collapsedBlocks[key] = !collapsedBlocks[key];
}

function blockCollapseActionLabel(key: number | undefined): string {
  return isBlockCollapsed(key) ? props.blockExpandLabel : props.blockCollapseLabel;
}

function copyStatusFor(key: number | undefined): CopyStatus {
  if (key === undefined) return "idle";
  return copyStatuses[key] ?? "idle";
}

function copyActionLabel(key: number | undefined): string {
  const status = copyStatusFor(key);
  if (status === "copied") return props.copiedLabel;
  if (status === "failed") return props.copyFailedLabel;
  return props.copyLabel;
}

function clearCopyTimer(key: number): void {
  const timer = copyTimers.get(key);
  if (timer === undefined) return;
  clearTimeout(timer);
  copyTimers.delete(key);
}

function clearAllCopyTimers(): void {
  for (const key of Array.from(copyTimers.keys())) clearCopyTimer(key);
}

function legacyCopyText(text: string): boolean {
  if (typeof document === "undefined" || !document.body) return false;
  const textarea = document.createElement("textarea");
  textarea.value = text;
  textarea.setAttribute("readonly", "");
  textarea.style.position = "fixed";
  textarea.style.top = "-9999px";
  textarea.style.left = "-9999px";
  textarea.style.opacity = "0";
  document.body.appendChild(textarea);
  try {
    textarea.focus();
    textarea.select();
    return typeof document.execCommand === "function" && document.execCommand("copy");
  } catch {
    return false;
  } finally {
    textarea.remove();
  }
}

async function writeClipboardText(text: string): Promise<boolean> {
  try {
    if (
      typeof navigator !== "undefined"
      && typeof navigator.clipboard?.writeText === "function"
    ) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // Fall back to the legacy selection-based copy path.
  }
  return legacyCopyText(text);
}

async function copyBlockCode(key: number | undefined, text: string): Promise<void> {
  if (key === undefined) return;
  clearCopyTimer(key);
  const succeeded = await writeClipboardText(text);
  if (disposed) return;
  if (!succeeded) {
    copyStatuses[key] = "failed";
    return;
  }
  copyStatuses[key] = "copied";
  const timer = setTimeout(() => {
    copyTimers.delete(key);
    if (copyStatuses[key] === "copied") copyStatuses[key] = "idle";
  }, COPY_FEEDBACK_DURATION_MS);
  copyTimers.set(key, timer);
}

function downloadTextFile(filename: string, content: string, mediaType: string): void {
  if (typeof document === "undefined" || !document.body) return;
  if (
    typeof Blob === "undefined"
    || typeof URL === "undefined"
    || typeof URL.createObjectURL !== "function"
  ) {
    return;
  }
  const blob = new Blob([content], { type: mediaType });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = filename;
  anchor.style.display = "none";
  document.body.appendChild(anchor);
  try {
    anchor.click();
  } finally {
    anchor.remove();
    if (typeof URL.revokeObjectURL === "function") URL.revokeObjectURL(url);
  }
}

function safeArtifactBaseName(title: string | undefined, fallback: string): string {
  const cleaned = title
    ?.replace(/[\\/:*?"<>|\u0000-\u001f]+/g, " ")
    .replace(/\s+/g, " ")
    .trim()
    .replace(/[. ]+$/g, "");
  if (!cleaned) return fallback;
  const shortened = Array.from(cleaned).slice(0, 80).join("").trim().replace(/[. ]+$/g, "");
  return shortened || fallback;
}

function artifactFilename(title: string | undefined, fallback: string, extension: string): string {
  return `${safeArtifactBaseName(title, fallback)}.${extension}`;
}

async function saveArtifactSource(
  title: string | undefined,
  content: string,
  mediaType: string,
  fallback: string,
  extension: string,
): Promise<void> {
  const filename = artifactFilename(title, fallback, extension);
  if (props.saveArtifact) {
    await props.saveArtifact({ filename, content, mediaType });
    return;
  }
  downloadTextFile(filename, content, mediaType);
}

function downloadSvgSource(code: string, title?: string): Promise<void> {
  return saveArtifactSource(
    title,
    code,
    "image/svg+xml;charset=utf-8",
    "diagram",
    "svg",
  );
}

function downloadHtmlSource(code: string, title?: string): Promise<void> {
  return saveArtifactSource(
    title,
    code,
    "text/html;charset=utf-8",
    "preview",
    "html",
  );
}

function htmlViewportContext(key?: number): {
  viewport: HTMLElement | null;
  scroller: HTMLElement | null;
} {
  const frame = key !== undefined ? htmlFrameRefs.get(key) : undefined;
  const viewport = frame?.closest<HTMLElement>(".agent-conversation__viewport")
    ?? rootRef.value?.closest<HTMLElement>(".agent-conversation__viewport")
    ?? null;
  const scroller = frame?.closest<HTMLElement>(".agent-conversation__scroller")
    ?? rootRef.value?.closest<HTMLElement>(".agent-conversation__scroller")
    ?? viewport?.querySelector<HTMLElement>(".agent-conversation__scroller")
    ?? null;
  return { viewport, scroller };
}

function measureHtmlViewport(key?: number): { width: number; height: number } {
  const { viewport, scroller } = htmlViewportContext(key);
  const rect = viewport?.getBoundingClientRect();
  const fallbackWidth = typeof window !== "undefined" ? window.innerWidth : 0;
  const fallbackHeight = typeof window !== "undefined" ? window.innerHeight : 0;
  return {
    width: Math.max(0, Math.round(scroller?.clientWidth || rect?.width || viewport?.clientWidth || fallbackWidth || 0)),
    height: Math.max(0, Math.round(rect?.height || viewport?.clientHeight || fallbackHeight || 0)),
  };
}

function updateHtmlViewportSize(key?: number): void {
  const size = measureHtmlViewport(key);
  if (size.width > 0) htmlViewportSize.width = size.width;
  if (size.height > 0) htmlViewportSize.height = size.height;
}

function ensureHtmlViewportObserver(key?: number): void {
  const { viewport, scroller } = htmlViewportContext(key);
  const targets = [viewport, scroller].filter((element): element is HTMLElement => element !== null);
  const unchanged = targets.length === htmlViewportObserved.length
    && targets.every((element, index) => element === htmlViewportObserved[index]);
  if (targets.length > 0 && !unchanged) {
    htmlViewportObserver?.disconnect();
    htmlViewportObserved = targets;
    if (typeof ResizeObserver !== "undefined") {
      htmlViewportObserver = new ResizeObserver(() => updateHtmlViewportSize(key));
      for (const target of targets) htmlViewportObserver.observe(target);
    }
  }
  updateHtmlViewportSize(key);
}

function isHtmlFit(key: number | undefined): boolean {
  return key !== undefined && htmlFitHeights[key] === true;
}

function htmlFitFrameHeight(key: number | undefined): number {
  const viewportHeight = htmlViewportSize.height
    || (typeof window !== "undefined" ? window.innerHeight : 0)
    || 480;
  const frame = key !== undefined ? htmlFrameRefs.get(key) : undefined;
  const block = frame?.closest<HTMLElement>(".agent-markdown__html-block");
  const toolbar = block?.querySelector<HTMLElement>(".agent-markdown__html-toolbar");
  const toolbarHeight = toolbar?.getBoundingClientRect().height || HTML_FIT_FALLBACK_TOOLBAR_HEIGHT;
  return Math.max(
    HTML_MIN_HEIGHT,
    Math.round(viewportHeight - toolbarHeight - HTML_FIT_VERTICAL_GUTTER),
  );
}

function htmlFrameStyle(key: number | undefined): CSSProperties | undefined {
  if (key === undefined) return undefined;
  if (htmlFitHeights[key]) {
    const height = `${htmlFitFrameHeight(key)}px`;
    return { height, minHeight: height };
  }
  const custom = htmlHeights[key];
  if (custom === undefined || !Number.isFinite(custom) || custom <= 0) return undefined;
  const height = `${Math.round(custom)}px`;
  return { height, minHeight: height };
}

function htmlBlockStyle(key: number | undefined): CSSProperties | undefined {
  if (key === undefined || !htmlFitHeights[key]) return undefined;
  const viewportWidth = htmlViewportSize.width
    || (typeof window !== "undefined" ? window.innerWidth : 0);
  const targetWidth = viewportWidth > 0
    ? Math.max(160, Math.round(viewportWidth - HTML_FIT_HORIZONTAL_GUTTER))
    : undefined;
  const style: CSSProperties = { maxWidth: "none" };
  if (targetWidth !== undefined) style.width = `${targetWidth}px`;
  const columnWidth = rootRef.value?.getBoundingClientRect().width
    || rootRef.value?.clientWidth
    || 0;
  if (targetWidth !== undefined && columnWidth > 0) {
    const expansion = Math.max(0, targetWidth - columnWidth);
    style.marginLeft = `${-Math.round(expansion / 2)}px`;
    style.marginRight = `${-Math.round(expansion / 2)}px`;
  } else {
    style.marginLeft = "50%";
    style.transform = "translateX(-50%)";
  }
  return style;
}

function fitHeightActionLabel(key: number | undefined): string {
  return isHtmlFit(key) ? props.artifactRestoreHeightLabel : props.artifactFitHeightLabel;
}

function toggleHtmlFitHeight(key: number | undefined): void {
  if (key === undefined) return;
  if (htmlFitHeights[key]) {
    htmlFitHeights[key] = false;
    delete htmlHeights[key];
    return;
  }
  ensureHtmlViewportObserver(key);
  htmlFitHeights[key] = true;
  void nextTick(() => updateHtmlViewportSize(key));
}

function onHtmlResizeMove(event: PointerEvent): void {
  if (!htmlResizeState) return;
  if (
    htmlResizeState.pointerId !== undefined
    && typeof event.pointerId === "number"
    && event.pointerId !== htmlResizeState.pointerId
  ) {
    return;
  }
  const viewportHeight = htmlViewportSize.height
    || (typeof window !== "undefined" ? window.innerHeight : 0)
    || 800;
  const maxHeight = Math.max(600, Math.round(viewportHeight * 2));
  const next = Math.min(
    maxHeight,
    Math.max(HTML_MIN_HEIGHT, Math.round(htmlResizeState.startHeight + event.clientY - htmlResizeState.startY)),
  );
  htmlHeights[htmlResizeState.key] = next;
}

function stopHtmlResize(): void {
  if (!htmlResizeState) return;
  const { pointerId, handle } = htmlResizeState;
  htmlResizeState = null;
  if (pointerId !== undefined) {
    try {
      if (handle?.hasPointerCapture?.(pointerId)) handle.releasePointerCapture?.(pointerId);
    } catch {
      // Ignore pointer capture cleanup failures after the handle is removed.
    }
  }
  document.documentElement.classList.remove("agent-html-height-resizing");
  window.removeEventListener("pointermove", onHtmlResizeMove);
  window.removeEventListener("pointerup", stopHtmlResize);
  window.removeEventListener("pointercancel", stopHtmlResize);
  window.removeEventListener("blur", stopHtmlResize);
}

function startHtmlResize(event: PointerEvent, key: number | undefined): void {
  if (key === undefined) return;
  if (typeof event.button === "number" && event.button !== 0) return;
  event.preventDefault();
  const handle = event.currentTarget instanceof HTMLElement ? event.currentTarget : null;
  const pointerId = typeof event.pointerId === "number" ? event.pointerId : undefined;
  if (pointerId !== undefined) handle?.setPointerCapture?.(pointerId);
  const frame = htmlFrameRefs.get(key);
  const measuredHeight = frame?.getBoundingClientRect().height ?? 0;
  const startHeight = htmlFitHeights[key]
    ? htmlFitFrameHeight(key)
    : htmlHeights[key] ?? (measuredHeight > 0 ? Math.round(measuredHeight) : 320);
  htmlFitHeights[key] = false;
  htmlHeights[key] = Math.max(HTML_MIN_HEIGHT, Math.round(startHeight));
  htmlResizeState = {
    key,
    pointerId,
    startY: event.clientY,
    startHeight: htmlHeights[key],
    handle,
  };
  document.documentElement.classList.add("agent-html-height-resizing");
  window.addEventListener("pointermove", onHtmlResizeMove);
  window.addEventListener("pointerup", stopHtmlResize);
  window.addEventListener("pointercancel", stopHtmlResize);
  window.addEventListener("blur", stopHtmlResize);
}

function resetHtmlHeight(key: number | undefined): void {
  if (key === undefined) return;
  delete htmlHeights[key];
  htmlFitHeights[key] = false;
}

function openHtmlFullscreen(key: number | undefined, block: MarkdownBlock): void {
  if (block.type !== "code") return;
  const doc = htmlDocumentFor(block);
  if (!doc) return;
  htmlFullscreenPreviousFocus = document.activeElement instanceof HTMLElement
    ? document.activeElement
    : null;
  htmlFullscreen.value = { key: key ?? -1, doc, code: block.code, title: htmlTitleFor(block) };
  void nextTick(() => htmlFullscreenClose.value?.focus());
}

function closeHtmlFullscreen(): void {
  htmlFullscreen.value = null;
  const target = htmlFullscreenPreviousFocus;
  htmlFullscreenPreviousFocus = null;
  if (target?.isConnected) void nextTick(() => target.focus());
}

function onHtmlFullscreenKeydown(event: KeyboardEvent): void {
  if (!htmlFullscreen.value) return;
  if (event.key === "Escape") {
    event.preventDefault();
    event.stopPropagation();
    event.stopImmediatePropagation();
    closeHtmlFullscreen();
    return;
  }
  if (event.key !== "Tab") event.stopPropagation();
}

watch(htmlFullscreen, (state) => {
  if (state) window.addEventListener("keydown", onHtmlFullscreenKeydown, true);
  else window.removeEventListener("keydown", onHtmlFullscreenKeydown, true);
});

onMounted(() => {
  window.addEventListener("message", onHtmlFrameMessage);
  window.addEventListener("resize", onWindowResize);
  ensureHtmlViewportObserver();
});

function onWindowResize(): void {
  updateHtmlViewportSize();
}

onBeforeUnmount(() => {
  disposed = true;
  stopHtmlResize();
  htmlViewportObserver?.disconnect();
  htmlViewportObserver = null;
  htmlViewportObserved = [];
  window.removeEventListener("keydown", onHtmlFullscreenKeydown, true);
  window.removeEventListener("message", onHtmlFrameMessage);
  window.removeEventListener("resize", onWindowResize);
  htmlFrameRefs.clear();
  clearAllCopyTimers();
});

function openSvgPreview(block: MarkdownBlock): void {
  const src = svgPreviewFor(block);
  if (!src) return;
  emit("zoom-image", { src, alt: svgTitleFor(block) ?? props.svgPreviewLabel });
}

function forwardCitation(node: MarkdownCitationNode): void {
  emit("focus-citation", node);
}

function forwardZoomImage(payload: AgentImageZoomPayload): void {
  emit("zoom-image", payload);
}
</script>

<template>
  <div ref="rootRef" class="agent-markdown" :class="{ 'is-compact': compact, 'is-streaming': streaming }">
    <div
      v-for="(block, blockIndex) in parsedBlocks"
      :key="blockKeys[blockIndex]"
      v-memo="[
        block,
        blockKeys[blockIndex],
        svgModes[blockKeys[blockIndex]],
        htmlModes[blockKeys[blockIndex]],
        collapsedBlocks[blockKeys[blockIndex]],
        htmlHeights[blockKeys[blockIndex]],
        htmlFitHeights[blockKeys[blockIndex]],
        htmlViewportSize.width,
        htmlViewportSize.height,
        copyStatuses[blockKeys[blockIndex]],
        streaming && blockIndex === parsedBlocks.length - 1,
        streaming,
        openFenceKey,
        citations,
        compact,
        citationLabel,
        citationTooltip,
        svgPreviewLabel,
        svgSourceLabel,
        svgFullscreenLabel,
        htmlPreviewLabel,
        htmlSourceLabel,
        htmlFullscreenLabel,
        htmlFullscreenCloseLabel,
        artifactFitHeightLabel,
        artifactRestoreHeightLabel,
        artifactResizeHeightLabel,
        blockCollapseLabel,
        blockExpandLabel,
        copyLabel,
        copiedLabel,
        copyFailedLabel,
        downloadSvgLabel,
        downloadHtmlLabel,
        imageZoomLabel,
        svgGeneratingLabel,
        htmlGeneratingLabel,
        saveArtifact,
      ]"
      class="agent-markdown__block"
      :class="`is-${block.type}`"
    >
      <p v-if="block.type === 'paragraph'" class="agent-markdown__paragraph">
        <AgentMarkdownInline
          :nodes="block.children"
          :citations="citations"
          :citation-label="citationLabel"
          :citation-tooltip="citationTooltip"
          :image-zoom-label="imageZoomLabel"
          :show-caret="streaming && blockIndex === parsedBlocks.length - 1"
          @focus-citation="forwardCitation"
          @zoom-image="forwardZoomImage"
        />
      </p>

      <component
        :is="`h${block.level}`"
        v-else-if="block.type === 'heading'"
        class="agent-markdown__heading"
        :class="`is-level-${block.level}`"
      >
        <AgentMarkdownInline
          :nodes="block.children"
          :citations="citations"
          :citation-label="citationLabel"
          :citation-tooltip="citationTooltip"
          :image-zoom-label="imageZoomLabel"
          :show-caret="streaming && blockIndex === parsedBlocks.length - 1"
          @focus-citation="forwardCitation"
          @zoom-image="forwardZoomImage"
        />
      </component>

      <div
        v-else-if="streamingArtifactKind(block, blockIndex)"
        class="agent-markdown__artifact-placeholder"
        :data-artifact-kind="streamingArtifactKind(block, blockIndex)"
        role="status"
        aria-busy="true"
        :aria-label="streamingArtifactLabel(streamingArtifactKind(block, blockIndex))"
      >
        <div class="agent-markdown__artifact-placeholder-header">
          <span class="agent-markdown__artifact-placeholder-label">{{ streamingArtifactLabel(streamingArtifactKind(block, blockIndex)) }}</span>
          <span class="agent-markdown__artifact-placeholder-dots" aria-hidden="true"><i /><i /><i /></span>
        </div>
        <div class="agent-markdown__artifact-placeholder-body" aria-hidden="true">
          <span class="agent-markdown__artifact-placeholder-line is-long" />
          <span class="agent-markdown__artifact-placeholder-line is-medium" />
          <span class="agent-markdown__artifact-placeholder-line is-short" />
        </div>
      </div>

      <template v-else-if="block.type === 'code' && svgPreviewFor(block)">
        <div
          class="agent-markdown__svg-block"
          :class="{ 'is-collapsed': isBlockCollapsed(blockKeys[blockIndex]) }"
        >
          <div class="agent-markdown__svg-toolbar">
            <span
              v-if="svgTitleFor(block)"
              class="agent-markdown__artifact-title"
              :title="svgTitleFor(block)"
            >{{ svgTitleFor(block) }}</span>
            <span
              v-if="copyStatusFor(blockKeys[blockIndex]) === 'failed'"
              class="agent-markdown__copy-status"
              role="status"
            >{{ copyFailedLabel }}</span>
            <div class="agent-markdown__block-actions">
              <button
                type="button"
                class="agent-markdown__block-toggle"
                :aria-expanded="isBlockCollapsed(blockKeys[blockIndex]) ? 'false' : 'true'"
                :aria-label="blockCollapseActionLabel(blockKeys[blockIndex])"
                :title="blockCollapseActionLabel(blockKeys[blockIndex])"
                @click="toggleBlockCollapsed(blockKeys[blockIndex])"
              >
                <svg viewBox="0 0 16 16" aria-hidden="true">
                  <path d="m4 6 4 4 4-4" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
              </button>
              <button
                type="button"
                class="agent-markdown__block-copy"
                :class="{
                  'is-copied': copyStatusFor(blockKeys[blockIndex]) === 'copied',
                  'is-failed': copyStatusFor(blockKeys[blockIndex]) === 'failed',
                }"
                :aria-label="copyActionLabel(blockKeys[blockIndex])"
                :title="copyActionLabel(blockKeys[blockIndex])"
                :data-copy-status="copyStatusFor(blockKeys[blockIndex])"
                @click="copyBlockCode(blockKeys[blockIndex], block.code)"
              >
                <svg v-if="copyStatusFor(blockKeys[blockIndex]) === 'copied'" viewBox="0 0 16 16" aria-hidden="true">
                  <path d="m3.25 8.5 3.1 3.1 6.4-6.9" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
                <svg v-else viewBox="0 0 16 16" aria-hidden="true">
                  <rect x="5.25" y="5.25" width="7.5" height="8.5" rx="1.6" fill="none" stroke="currentColor" stroke-width="1.4" />
                  <path d="M10.75 5.25V4a1.5 1.5 0 0 0-1.5-1.5h-5A1.5 1.5 0 0 0 2.75 4v5.5A1.5 1.5 0 0 0 4.25 11h1" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
                </svg>
              </button>
              <button
                type="button"
                class="agent-markdown__block-download"
                :aria-label="downloadSvgLabel"
                :title="downloadSvgLabel"
                @click="downloadSvgSource(block.code, svgTitleFor(block))"
              >
                <svg viewBox="0 0 16 16" aria-hidden="true">
                  <path d="M8 2.5v7.3m0 0L5.2 7m2.8 2.8L10.8 7M3.25 12.75h9.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
              </button>
              <div class="agent-markdown__svg-modes">
                <button
                  type="button"
                  class="agent-markdown__svg-mode"
                  :class="{ 'is-active': svgModeFor(blockKeys[blockIndex]) === 'preview' }"
                  :aria-pressed="svgModeFor(blockKeys[blockIndex]) === 'preview' ? 'true' : 'false'"
                  @click="setSvgMode(blockKeys[blockIndex], 'preview')"
                >{{ svgPreviewLabel }}</button>
                <button
                  type="button"
                  class="agent-markdown__svg-mode"
                  :class="{ 'is-active': svgModeFor(blockKeys[blockIndex]) === 'source' }"
                  :aria-pressed="svgModeFor(blockKeys[blockIndex]) === 'source' ? 'true' : 'false'"
                  @click="setSvgMode(blockKeys[blockIndex], 'source')"
                >{{ svgSourceLabel }}</button>
              </div>
              <button
                v-if="!isBlockCollapsed(blockKeys[blockIndex]) && svgModeFor(blockKeys[blockIndex]) === 'preview'"
                type="button"
                class="agent-markdown__block-fullscreen"
                :aria-label="svgFullscreenLabel"
                :title="svgFullscreenLabel"
                @click="openSvgPreview(block)"
              >
                <svg viewBox="0 0 16 16" aria-hidden="true">
                  <path d="M6 2.5H2.5V6M10 2.5h3.5V6M6 13.5H2.5V10M10 13.5h3.5V10" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
              </button>
            </div>
          </div>
          <template v-if="!isBlockCollapsed(blockKeys[blockIndex])">
            <div v-if="svgModeFor(blockKeys[blockIndex]) === 'source'" class="agent-markdown__svg-source">
              <div class="agent-markdown__code-block">
                <div class="agent-markdown__code-header">{{ block.language || "svg" }}</div>
                <AgentCodeBlock :code="block.code" />
              </div>
            </div>
            <div v-else class="agent-markdown__svg-preview">
              <button
                type="button"
                class="agent-markdown__svg-image-button"
                :aria-label="imageZoomLabel"
                :data-tooltip="imageZoomLabel"
                @click.stop="openSvgPreview(block)"
              >
                <img
                  class="agent-markdown__svg-image"
                  :src="svgPreviewFor(block)"
                  :alt="svgTitleFor(block) || svgPreviewLabel"
                  referrerpolicy="no-referrer"
                >
              </button>
            </div>
          </template>
        </div>
      </template>

      <template v-else-if="block.type === 'code' && htmlDocumentFor(block)">
        <div
          class="agent-markdown__html-block"
          :class="{
            'is-collapsed': isBlockCollapsed(blockKeys[blockIndex]),
            'is-fit-height': isHtmlFit(blockKeys[blockIndex]),
          }"
          :style="htmlBlockStyle(blockKeys[blockIndex])"
        >
          <div class="agent-markdown__html-toolbar">
            <span
              v-if="htmlTitleFor(block)"
              class="agent-markdown__artifact-title"
              :title="htmlTitleFor(block)"
            >{{ htmlTitleFor(block) }}</span>
            <span
              v-if="copyStatusFor(blockKeys[blockIndex]) === 'failed'"
              class="agent-markdown__copy-status"
              role="status"
            >{{ copyFailedLabel }}</span>
            <div class="agent-markdown__block-actions">
              <button
                type="button"
                class="agent-markdown__block-toggle"
                :aria-expanded="isBlockCollapsed(blockKeys[blockIndex]) ? 'false' : 'true'"
                :aria-label="blockCollapseActionLabel(blockKeys[blockIndex])"
                :title="blockCollapseActionLabel(blockKeys[blockIndex])"
                @click="toggleBlockCollapsed(blockKeys[blockIndex])"
              >
                <svg viewBox="0 0 16 16" aria-hidden="true">
                  <path d="m4 6 4 4 4-4" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
              </button>
              <button
                type="button"
                class="agent-markdown__block-copy"
                :class="{
                  'is-copied': copyStatusFor(blockKeys[blockIndex]) === 'copied',
                  'is-failed': copyStatusFor(blockKeys[blockIndex]) === 'failed',
                }"
                :aria-label="copyActionLabel(blockKeys[blockIndex])"
                :title="copyActionLabel(blockKeys[blockIndex])"
                :data-copy-status="copyStatusFor(blockKeys[blockIndex])"
                @click="copyBlockCode(blockKeys[blockIndex], block.code)"
              >
                <svg v-if="copyStatusFor(blockKeys[blockIndex]) === 'copied'" viewBox="0 0 16 16" aria-hidden="true">
                  <path d="m3.25 8.5 3.1 3.1 6.4-6.9" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
                <svg v-else viewBox="0 0 16 16" aria-hidden="true">
                  <rect x="5.25" y="5.25" width="7.5" height="8.5" rx="1.6" fill="none" stroke="currentColor" stroke-width="1.4" />
                  <path d="M10.75 5.25V4a1.5 1.5 0 0 0-1.5-1.5h-5A1.5 1.5 0 0 0 2.75 4v5.5A1.5 1.5 0 0 0 4.25 11h1" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
                </svg>
              </button>
              <button
                type="button"
                class="agent-markdown__block-download"
                :aria-label="downloadHtmlLabel"
                :title="downloadHtmlLabel"
                @click="downloadHtmlSource(block.code, htmlTitleFor(block))"
              >
                <svg viewBox="0 0 16 16" aria-hidden="true">
                  <path d="M8 2.5v7.3m0 0L5.2 7m2.8 2.8L10.8 7M3.25 12.75h9.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
              </button>
              <div class="agent-markdown__html-modes">
                <button
                  type="button"
                  class="agent-markdown__html-mode"
                  :class="{ 'is-active': htmlModeFor(blockKeys[blockIndex]) === 'preview' }"
                  :aria-pressed="htmlModeFor(blockKeys[blockIndex]) === 'preview' ? 'true' : 'false'"
                  @click="setHtmlMode(blockKeys[blockIndex], 'preview')"
                >{{ htmlPreviewLabel }}</button>
                <button
                  type="button"
                  class="agent-markdown__html-mode"
                  :class="{ 'is-active': htmlModeFor(blockKeys[blockIndex]) === 'source' }"
                  :aria-pressed="htmlModeFor(blockKeys[blockIndex]) === 'source' ? 'true' : 'false'"
                  @click="setHtmlMode(blockKeys[blockIndex], 'source')"
                >{{ htmlSourceLabel }}</button>
              </div>
              <button
                v-if="!isBlockCollapsed(blockKeys[blockIndex]) && htmlModeFor(blockKeys[blockIndex]) === 'preview'"
                type="button"
                class="agent-markdown__block-fit-height"
                :class="{ 'is-active': isHtmlFit(blockKeys[blockIndex]) }"
                :aria-pressed="isHtmlFit(blockKeys[blockIndex]) ? 'true' : 'false'"
                :aria-label="fitHeightActionLabel(blockKeys[blockIndex])"
                :title="fitHeightActionLabel(blockKeys[blockIndex])"
                @click="toggleHtmlFitHeight(blockKeys[blockIndex])"
              >
                <svg viewBox="0 0 16 16" aria-hidden="true">
                  <path d="M8 2.2v11.6M5.2 5 8 2.2 10.8 5M5.2 11 8 13.8 10.8 11" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
              </button>
              <button
                v-if="!isBlockCollapsed(blockKeys[blockIndex]) && htmlModeFor(blockKeys[blockIndex]) === 'preview'"
                type="button"
                class="agent-markdown__block-fullscreen"
                :aria-label="htmlFullscreenLabel"
                :title="htmlFullscreenLabel"
                @click="openHtmlFullscreen(blockKeys[blockIndex], block)"
              >
                <svg viewBox="0 0 16 16" aria-hidden="true">
                  <path d="M6 2.5H2.5V6M10 2.5h3.5V6M6 13.5H2.5V10M10 13.5h3.5V10" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
              </button>
            </div>
          </div>
          <template v-if="!isBlockCollapsed(blockKeys[blockIndex])">
            <div v-if="htmlModeFor(blockKeys[blockIndex]) === 'source'" class="agent-markdown__html-source">
              <div class="agent-markdown__code-block">
                <div class="agent-markdown__code-header">{{ block.language || "html" }}</div>
                <AgentCodeBlock :code="block.code" />
              </div>
            </div>
            <div v-else class="agent-markdown__html-preview">
              <iframe
                :ref="(element) => setHtmlFrameRef(blockKeys[blockIndex], element)"
                class="agent-markdown__html-frame"
                :style="htmlFrameStyle(blockKeys[blockIndex])"
                :srcdoc="htmlDocumentFor(block)"
                sandbox="allow-scripts allow-forms allow-modals"
                referrerpolicy="no-referrer"
                :title="htmlTitleFor(block) || htmlPreviewLabel"
              ></iframe>
              <div
                class="agent-markdown__html-resizer"
                role="separator"
                aria-orientation="horizontal"
                :aria-label="artifactResizeHeightLabel"
                :title="artifactResizeHeightLabel"
                :data-html-resizer="blockKeys[blockIndex]"
                @pointerdown="startHtmlResize($event, blockKeys[blockIndex])"
                @dblclick="resetHtmlHeight(blockKeys[blockIndex])"
              ></div>
            </div>
          </template>
        </div>
      </template>

      <div v-else-if="block.type === 'code'" class="agent-markdown__code-block">
        <div v-if="block.language" class="agent-markdown__code-header">{{ block.language }}</div>
        <AgentCodeBlock :code="block.code" />
      </div>

      <blockquote v-else-if="block.type === 'blockquote'" class="agent-markdown__blockquote">
        <AgentMarkdown
          :blocks="block.blocks"
          :citations="citations"
          :citation-label="citationLabel"
          :citation-tooltip="citationTooltip"
          :compact="compact"
          :streaming="streaming && blockIndex === parsedBlocks.length - 1"
          :svg-preview-label="svgPreviewLabel"
          :svg-source-label="svgSourceLabel"
          :svg-fullscreen-label="svgFullscreenLabel"
          :html-preview-label="htmlPreviewLabel"
          :html-source-label="htmlSourceLabel"
          :html-fullscreen-label="htmlFullscreenLabel"
          :html-fullscreen-close-label="htmlFullscreenCloseLabel"
          :artifact-fit-height-label="artifactFitHeightLabel"
          :artifact-restore-height-label="artifactRestoreHeightLabel"
          :artifact-resize-height-label="artifactResizeHeightLabel"
          :block-collapse-label="blockCollapseLabel"
          :block-expand-label="blockExpandLabel"
          :copy-label="copyLabel"
          :copied-label="copiedLabel"
          :copy-failed-label="copyFailedLabel"
          :download-svg-label="downloadSvgLabel"
          :download-html-label="downloadHtmlLabel"
          :image-zoom-label="imageZoomLabel"
          :save-artifact="saveArtifact"
          @focus-citation="forwardCitation"
          @zoom-image="forwardZoomImage"
        />
      </blockquote>

      <component
        :is="block.ordered ? 'ol' : 'ul'"
        v-else-if="block.type === 'list'"
        class="agent-markdown__list"
        :class="{ 'is-ordered': block.ordered }"
        :start="block.ordered ? block.start : undefined"
      >
        <li
          v-for="(item, itemIndex) in block.items"
          :key="itemIndex"
          class="agent-markdown__list-item"
        >
          <AgentMarkdown
            :blocks="item"
            :citations="citations"
            :citation-label="citationLabel"
            :citation-tooltip="citationTooltip"
            :compact="compact"
            :streaming="streaming && blockIndex === parsedBlocks.length - 1 && itemIndex === block.items.length - 1"
            :svg-preview-label="svgPreviewLabel"
            :svg-source-label="svgSourceLabel"
            :svg-fullscreen-label="svgFullscreenLabel"
            :html-preview-label="htmlPreviewLabel"
            :html-source-label="htmlSourceLabel"
            :html-fullscreen-label="htmlFullscreenLabel"
            :html-fullscreen-close-label="htmlFullscreenCloseLabel"
            :artifact-fit-height-label="artifactFitHeightLabel"
            :artifact-restore-height-label="artifactRestoreHeightLabel"
            :artifact-resize-height-label="artifactResizeHeightLabel"
            :block-collapse-label="blockCollapseLabel"
            :block-expand-label="blockExpandLabel"
            :copy-label="copyLabel"
            :copied-label="copiedLabel"
            :copy-failed-label="copyFailedLabel"
            :download-svg-label="downloadSvgLabel"
            :download-html-label="downloadHtmlLabel"
            :image-zoom-label="imageZoomLabel"
            :save-artifact="saveArtifact"
            @focus-citation="forwardCitation"
            @zoom-image="forwardZoomImage"
          />
        </li>
      </component>

      <div v-else-if="block.type === 'table'" class="agent-markdown__table-wrap">
        <table class="agent-markdown__table">
          <thead>
            <tr>
              <th
                v-for="(cell, cellIndex) in block.header"
                :key="cellIndex"
                :style="alignmentStyle(block.align[cellIndex])"
              >
                <div class="agent-markdown__table-cell">
                  <AgentMarkdownInline
                    :nodes="cell"
                    :citations="citations"
                    :citation-label="citationLabel"
                    :citation-tooltip="citationTooltip"
                    :image-zoom-label="imageZoomLabel"
                    @focus-citation="forwardCitation"
                    @zoom-image="forwardZoomImage"
                  />
                </div>
              </th>
            </tr>
          </thead>
          <tbody v-if="block.rows.length > 0">
            <tr v-for="(row, rowIndex) in block.rows" :key="rowIndex">
              <td
                v-for="(cell, cellIndex) in row"
                :key="cellIndex"
                :style="alignmentStyle(block.align[cellIndex])"
              >
                <div class="agent-markdown__table-cell">
                  <AgentMarkdownInline
                    :nodes="cell"
                    :citations="citations"
                    :citation-label="citationLabel"
                    :citation-tooltip="citationTooltip"
                    :image-zoom-label="imageZoomLabel"
                    @focus-citation="forwardCitation"
                    @zoom-image="forwardZoomImage"
                  />
                </div>
              </td>
            </tr>
          </tbody>
        </table>
      </div>

      <hr v-else-if="block.type === 'hr'" class="agent-markdown__hr">
    </div>
  </div>

  <Teleport to="body">
    <Transition name="agent-html-fullscreen">
      <div
        v-if="htmlFullscreen"
        class="agent-html-fullscreen"
        data-agent-html-fullscreen="true"
        role="dialog"
        aria-modal="true"
        :aria-label="htmlFullscreen.title || htmlFullscreenLabel"
      >
        <div class="agent-html-fullscreen__bar">
          <span class="agent-html-fullscreen__title">{{ htmlFullscreen.title || htmlFullscreenLabel }}</span>
          <span
            v-if="copyStatusFor(htmlFullscreen.key) === 'failed'"
            class="agent-html-fullscreen__copy-status"
            role="status"
          >{{ copyFailedLabel }}</span>
          <div class="agent-html-fullscreen__actions">
            <button
              type="button"
              class="agent-html-fullscreen__action agent-html-fullscreen__copy"
              :class="{
                'is-copied': copyStatusFor(htmlFullscreen.key) === 'copied',
                'is-failed': copyStatusFor(htmlFullscreen.key) === 'failed',
              }"
              :aria-label="copyActionLabel(htmlFullscreen.key)"
              :title="copyActionLabel(htmlFullscreen.key)"
              :data-copy-status="copyStatusFor(htmlFullscreen.key)"
              @click="copyBlockCode(htmlFullscreen.key, htmlFullscreen.code)"
            >
              <svg v-if="copyStatusFor(htmlFullscreen.key) === 'copied'" viewBox="0 0 16 16" aria-hidden="true">
                <path d="m3.25 8.5 3.1 3.1 6.4-6.9" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
              </svg>
              <svg v-else viewBox="0 0 16 16" aria-hidden="true">
                <rect x="5.25" y="5.25" width="7.5" height="8.5" rx="1.6" fill="none" stroke="currentColor" stroke-width="1.4" />
                <path d="M10.75 5.25V4a1.5 1.5 0 0 0-1.5-1.5h-5A1.5 1.5 0 0 0 2.75 4v5.5A1.5 1.5 0 0 0 4.25 11h1" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
              </svg>
            </button>
            <button
              type="button"
              class="agent-html-fullscreen__action agent-html-fullscreen__download"
              :aria-label="downloadHtmlLabel"
              :title="downloadHtmlLabel"
              @click="downloadHtmlSource(htmlFullscreen.code, htmlFullscreen.title)"
            >
              <svg viewBox="0 0 16 16" aria-hidden="true">
                <path d="M8 2.5v7.3m0 0L5.2 7m2.8 2.8L10.8 7M3.25 12.75h9.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
              </svg>
            </button>
            <button
              ref="htmlFullscreenClose"
              type="button"
              class="agent-html-fullscreen__action agent-html-fullscreen__close"
              :aria-label="htmlFullscreenCloseLabel"
              :title="htmlFullscreenCloseLabel"
              @click="closeHtmlFullscreen"
            >
              <svg viewBox="0 0 16 16" aria-hidden="true">
                <path d="m4 4 8 8m0-8-8 8" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
              </svg>
            </button>
          </div>
        </div>
        <iframe
          ref="htmlFullscreenFrame"
          class="agent-html-fullscreen__frame"
          :srcdoc="htmlFullscreen.doc"
          sandbox="allow-scripts allow-forms allow-modals"
          referrerpolicy="no-referrer"
          :title="htmlFullscreenLabel"
        ></iframe>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
.agent-markdown {
  min-width: 0;
  color: inherit;
  font-size: 14px;
  line-height: 24px;
  overflow-wrap: anywhere;
}

.agent-markdown > .agent-markdown__block:first-child > :first-child {
  margin-top: 0;
}

.agent-markdown > .agent-markdown__block:last-child > :last-child {
  margin-bottom: 0;
}

.agent-markdown__block {
  min-width: 0;
}

.agent-markdown__paragraph {
  margin: 16px 0;
}

.agent-markdown__heading {
  margin: 32px 0 16px;
  color: var(--agent-text, #1c2430);
  font-weight: 700;
  line-height: 30px;
  letter-spacing: 0;
}

.agent-markdown__heading.is-level-1 {
  font-size: 21px;
}

.agent-markdown__heading.is-level-2 {
  font-size: 19px;
  line-height: 28px;
}

.agent-markdown__heading.is-level-3 {
  font-size: 18px;
  line-height: 26px;
}

.agent-markdown__heading.is-level-4,
.agent-markdown__heading.is-level-5,
.agent-markdown__heading.is-level-6 {
  margin: 16px 0;
  font-size: 14px;
  font-weight: 600;
  line-height: 24px;
}

.agent-markdown__block.is-heading + .agent-markdown__block.is-list .agent-markdown__list {
  margin-top: 8px;
}

.agent-markdown__blockquote {
  margin: 16px 0;
  padding-left: 14px;
  border-left: 2px solid color-mix(in srgb, var(--agent-muted, #657083) 58%, transparent);
  background: transparent;
  color: color-mix(in srgb, var(--agent-text, #1c2430) 82%, var(--agent-muted, #657083));
}

.agent-markdown__list {
  display: grid;
  gap: 6px;
  margin: 16px 0;
  padding-left: 18px;
}

.agent-markdown__list-item {
  min-width: 0;
}

.agent-markdown__list-item::marker {
  color: var(--agent-muted, #657083);
  line-height: 24px;
}

.agent-markdown__list-item > .agent-markdown > .agent-markdown__block > .agent-markdown__list {
  gap: 4px;
  margin-top: 4px;
  margin-bottom: 0;
}

.agent-markdown__code-block {
  margin: 16px 0;
  overflow: hidden;
  border: 0.5px solid var(--agent-border, #dfe3ea);
  border-radius: 12px;
  background: var(--agent-code-bg, #f1f3f6);
}

.agent-markdown__artifact-placeholder {
  margin: 16px 0;
  overflow: hidden;
  border: 0.5px solid var(--agent-border, #dfe3ea);
  border-radius: 12px;
  background: var(--agent-bg, #ffffff);
  box-shadow: 0 12px 30px -26px rgb(15 23 42 / 0.55);
}

.agent-markdown__artifact-placeholder-header {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px 10px;
  border-bottom: 1px solid var(--agent-border, #dfe3ea);
  background: var(--agent-surface, #f7f8fa);
  background: color-mix(in srgb, var(--agent-surface, #f7f8fa) 72%, transparent);
}

.agent-markdown__artifact-placeholder-label {
  min-width: 0;
  overflow: hidden;
  color: var(--agent-muted, #657083);
  font-size: 12px;
  font-weight: 500;
  line-height: 18px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent-markdown__artifact-placeholder-dots {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  margin-left: auto;
}

.agent-markdown__artifact-placeholder-dots i {
  width: 4px;
  height: 4px;
  border-radius: 50%;
  background: var(--agent-accent, #2563eb);
  opacity: 0.35;
  animation: agent-artifact-dot 1.2s ease-in-out infinite;
}

.agent-markdown__artifact-placeholder-dots i:nth-child(2) {
  animation-delay: 160ms;
}

.agent-markdown__artifact-placeholder-dots i:nth-child(3) {
  animation-delay: 320ms;
}

.agent-markdown__artifact-placeholder-body {
  display: grid;
  gap: 10px;
  padding: 16px;
}

.agent-markdown__artifact-placeholder-line {
  display: block;
  height: 10px;
  border-radius: 999px;
  background: var(--agent-surface, #f7f8fa);
  background: linear-gradient(
    90deg,
    color-mix(in srgb, var(--agent-surface, #f7f8fa) 92%, transparent) 0%,
    color-mix(in srgb, var(--agent-accent, #2563eb) 14%, var(--agent-surface, #f7f8fa)) 50%,
    color-mix(in srgb, var(--agent-surface, #f7f8fa) 92%, transparent) 100%
  );
  background-size: 200% 100%;
  animation: agent-artifact-shimmer 1.6s ease-in-out infinite;
}

.agent-markdown__artifact-placeholder-line.is-long {
  width: 74%;
}

.agent-markdown__artifact-placeholder-line.is-medium {
  width: 48%;
}

.agent-markdown__artifact-placeholder-line.is-short {
  width: 32%;
}

.agent-markdown__svg-block,
.agent-markdown__html-block {
  margin: 16px 0;
  overflow: clip;
  border: 0.5px solid var(--agent-border, #dfe3ea);
  border-radius: 12px;
  background: var(--agent-bg, #ffffff);
  box-shadow: 0 12px 30px -26px rgb(15 23 42 / 0.55);
}

.agent-markdown__svg-block {
  animation: agent-markdown-svg-in 320ms cubic-bezier(0.22, 1, 0.36, 1) both;
}

.agent-markdown__svg-toolbar,
.agent-markdown__html-toolbar {
  position: sticky;
  top: 0;
  z-index: 2;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 6px 10px;
  border-bottom: 1px solid var(--agent-border, #dfe3ea);
  background: var(--agent-surface, #f7f8fa);
  background: color-mix(in srgb, var(--agent-surface, #f7f8fa) 92%, transparent);
  backdrop-filter: blur(10px);
  -webkit-backdrop-filter: blur(10px);
}

.agent-markdown__svg-block.is-collapsed .agent-markdown__svg-toolbar,
.agent-markdown__html-block.is-collapsed .agent-markdown__html-toolbar {
  border-bottom: 0;
  border-radius: 12px;
}

.agent-markdown__artifact-title {
  min-width: 0;
  overflow: hidden;
  flex: 1 1 auto;
  color: var(--agent-text, #1c2430);
  font-size: 11.5px;
  font-weight: 650;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent-markdown__copy-status {
  min-width: 0;
  overflow: hidden;
  color: var(--agent-danger, #dc2626);
  font-size: 10.5px;
  font-weight: 600;
  line-height: 16px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent-markdown__block-actions {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  min-width: 0;
  margin-left: auto;
}

.agent-markdown__block-toggle,
.agent-markdown__block-copy,
.agent-markdown__block-download,
.agent-markdown__block-fit-height,
.agent-markdown__block-fullscreen {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: none;
  width: 24px;
  height: 22px;
  padding: 0;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--agent-muted, #657083);
  cursor: pointer;
  transition: background 140ms ease, color 140ms ease;
}

.agent-markdown__block-toggle svg,
.agent-markdown__block-copy svg,
.agent-markdown__block-download svg,
.agent-markdown__block-fit-height svg,
.agent-markdown__block-fullscreen svg {
  display: block;
  width: 14px;
  height: 14px;
}

.agent-markdown__block-toggle:hover,
.agent-markdown__block-copy:hover,
.agent-markdown__block-download:hover,
.agent-markdown__block-fit-height:hover,
.agent-markdown__block-fullscreen:hover {
  background: color-mix(in srgb, var(--agent-surface-hover, #eef1f5) 88%, transparent);
  color: var(--agent-text, #1c2430);
}

.agent-markdown__block-toggle:focus-visible,
.agent-markdown__block-copy:focus-visible,
.agent-markdown__block-download:focus-visible,
.agent-markdown__block-fit-height:focus-visible,
.agent-markdown__block-fullscreen:focus-visible {
  outline: 2px solid var(--agent-accent, #2563eb);
  outline-offset: 1px;
}

.agent-markdown__block-toggle svg {
  transition: transform 160ms ease;
}

.agent-markdown__svg-block.is-collapsed .agent-markdown__block-toggle svg,
.agent-markdown__html-block.is-collapsed .agent-markdown__block-toggle svg {
  transform: rotate(-90deg);
}

.agent-markdown__block-copy.is-copied {
  color: var(--agent-success, #16a34a);
}

.agent-markdown__block-copy.is-failed {
  color: var(--agent-danger, #dc2626);
}

.agent-markdown__block-fit-height.is-active {
  background: color-mix(in srgb, var(--agent-accent, #2563eb) 12%, transparent);
  color: var(--agent-accent, #2563eb);
}

.agent-markdown__svg-modes,
.agent-markdown__html-modes {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  flex: none;
  padding: 2px;
  border: 0.5px solid color-mix(in srgb, var(--agent-border, #dfe3ea) 82%, transparent);
  border-radius: 7px;
  background: color-mix(in srgb, var(--agent-bg, #ffffff) 58%, transparent);
}

.agent-markdown__svg-mode,
.agent-markdown__html-mode {
  padding: 2px 7px;
  border: 0;
  border-radius: 5px;
  background: transparent;
  color: var(--agent-muted, #657083);
  font: inherit;
  font-size: 10.5px;
  font-weight: 600;
  line-height: 1.45;
  cursor: pointer;
  transition: background 140ms ease, color 140ms ease;
}

.agent-markdown__svg-mode:hover,
.agent-markdown__html-mode:hover {
  color: var(--agent-text, #1c2430);
}

.agent-markdown__svg-mode.is-active,
.agent-markdown__html-mode.is-active {
  background: color-mix(in srgb, var(--agent-surface, #f7f8fa) 92%, var(--agent-text, #1c2430) 8%);
  color: var(--agent-text, #1c2430);
}

.agent-markdown__svg-mode:focus-visible,
.agent-markdown__html-mode:focus-visible {
  outline: 2px solid var(--agent-accent, #2563eb);
  outline-offset: 1px;
}

.agent-markdown__svg-preview {
  display: flex;
  align-items: center;
  justify-content: center;
  min-height: 44px;
  padding: 12px;
  overflow: auto;
  background: var(--agent-svg-bg, #ffffff);
  scrollbar-color: transparent transparent;
  scrollbar-width: thin;
  transition: scrollbar-color 180ms ease;
}

.agent-markdown__svg-preview:hover,
.agent-markdown__svg-preview:focus-within {
  scrollbar-color: var(--agent-scrollbar-thumb, rgba(100, 116, 139, 0.35)) transparent;
}

.agent-markdown__svg-image {
  display: block;
  width: auto;
  max-width: 100%;
  height: auto;
  min-width: 1px;
  min-height: 1px;
  max-height: 460px;
  object-fit: contain;
}

.agent-markdown__svg-image-button {
  display: flex;
  align-items: center;
  justify-content: center;
  max-width: 100%;
  padding: 0;
  border: 0;
  border-radius: 8px;
  background: transparent;
  cursor: zoom-in;
  transition: transform 180ms cubic-bezier(0.22, 1, 0.36, 1);
}

.agent-markdown__svg-image-button:hover {
  transform: scale(1.012);
}

.agent-markdown__svg-image-button:focus-visible {
  outline: 2px solid var(--agent-accent, #2563eb);
  outline-offset: 2px;
}

.agent-markdown__svg-source {
  background: color-mix(in srgb, var(--agent-surface, #f7f8fa) 62%, transparent);
}

.agent-markdown__svg-source .agent-markdown__code-block {
  margin: 0;
  border: 0;
  border-radius: 0;
  box-shadow: none;
}

.agent-markdown__html-source {
  background: color-mix(in srgb, var(--agent-surface, #f7f8fa) 62%, transparent);
}

.agent-markdown__html-source .agent-markdown__code-block {
  margin: 0;
  border: 0;
  border-radius: 0;
  box-shadow: none;
}

.agent-markdown__html-preview {
  position: relative;
  background: #ffffff;
}

.agent-markdown__html-frame {
  display: block;
  width: 100%;
  height: clamp(240px, 42vh, 460px);
  min-height: 220px;
  border: 0;
  background: #ffffff;
}

.agent-markdown__html-resizer {
  position: absolute;
  right: 0;
  bottom: 0;
  left: 0;
  z-index: 3;
  height: 12px;
  cursor: ns-resize;
  touch-action: none;
}

.agent-markdown__html-resizer::after {
  position: absolute;
  bottom: 3px;
  left: 50%;
  width: 34px;
  height: 3px;
  border-radius: 999px;
  background: color-mix(in srgb, var(--agent-muted, #657083) 58%, transparent);
  content: "";
  opacity: 0;
  transform: translateX(-50%);
  transition: opacity 140ms ease;
}

.agent-markdown__html-preview:hover .agent-markdown__html-resizer::after,
.agent-markdown__html-resizer:focus-visible::after,
.agent-markdown__html-resizer:active::after {
  opacity: 0.9;
}

:global(html.agent-html-height-resizing),
:global(html.agent-html-height-resizing *) {
  cursor: ns-resize !important;
  user-select: none !important;
}

:global(html.agent-html-height-resizing) .agent-markdown__html-frame {
  pointer-events: none;
}

.agent-markdown__code-header {
  padding: 7px 14px;
  border-bottom: 0.5px solid var(--agent-border, #dfe3ea);
  background: color-mix(in srgb, var(--agent-surface, #f7f8fa) 70%, transparent);
  color: var(--agent-muted, #657083);
  font-size: 11px;
  font-weight: 500;
  line-height: 18px;
}

.agent-markdown__code-block pre {
  margin: 0;
  padding: 12px 16px;
  overflow-x: auto;
  font-family: var(--agent-mono, ui-monospace, SFMono-Regular, Menlo, Consolas, monospace);
  font-size: 11px;
  line-height: 19px;
  tab-size: 2;
  scrollbar-color: transparent transparent;
  scrollbar-width: thin;
  transition: scrollbar-color 180ms ease;
}

.agent-markdown__table-wrap {
  margin: 16px 0;
  overflow-x: auto;
  border: 0;
  border-radius: 0;
  background: transparent;
  scrollbar-color: transparent transparent;
  scrollbar-width: thin;
  transition: scrollbar-color 180ms ease;
}

.agent-markdown__code-block pre:hover,
.agent-markdown__code-block pre:focus-within,
.agent-markdown__table-wrap:hover,
.agent-markdown__table-wrap:focus-within {
  scrollbar-color: var(--agent-scrollbar-thumb, rgba(100, 116, 139, 0.35)) transparent;
}

.agent-markdown__code-block pre::-webkit-scrollbar,
.agent-markdown__table-wrap::-webkit-scrollbar {
  width: 5px;
  height: 5px;
}

.agent-markdown__code-block pre::-webkit-scrollbar-track,
.agent-markdown__table-wrap::-webkit-scrollbar-track {
  background: transparent;
}

.agent-markdown__code-block pre::-webkit-scrollbar-thumb,
.agent-markdown__table-wrap::-webkit-scrollbar-thumb {
  border-radius: 999px;
  background: transparent;
  transition: background 180ms ease;
}

.agent-markdown__code-block pre:hover::-webkit-scrollbar-thumb,
.agent-markdown__code-block pre:focus-within::-webkit-scrollbar-thumb,
.agent-markdown__table-wrap:hover::-webkit-scrollbar-thumb,
.agent-markdown__table-wrap:focus-within::-webkit-scrollbar-thumb {
  background: var(--agent-scrollbar-thumb, rgba(100, 116, 139, 0.35));
}

.agent-markdown__table {
  width: max-content;
  min-width: 100%;
  border-collapse: collapse;
  font-size: 13px;
  line-height: 22px;
}

.agent-markdown__table-cell {
  min-width: 96px;
  max-width: 280px;
  overflow-wrap: break-word;
  word-break: normal;
}

.agent-markdown__table th,
.agent-markdown__table td {
  padding: 10px 16px;
  border-bottom: 0.5px solid color-mix(in srgb, var(--agent-border, #dfe3ea) 86%, transparent);
  text-align: left;
  vertical-align: top;
}

.agent-markdown__table th:first-child,
.agent-markdown__table td:first-child {
  padding-left: 0;
}

.agent-markdown__table th:last-child,
.agent-markdown__table td:last-child {
  padding-right: 0;
}

.agent-markdown__table th {
  background: transparent;
  color: var(--agent-text, #1c2430);
  font-weight: 500;
}

.agent-markdown__table tbody tr:last-child td {
  border-bottom: 0;
}

.agent-markdown__hr {
  height: 0.5px;
  margin: 32px 0;
  border: 0;
  background: var(--agent-border, #dfe3ea);
}

.agent-markdown.is-compact {
  font-size: 13px;
  line-height: 20px;
}

.agent-markdown.is-compact .agent-markdown__paragraph,
.agent-markdown.is-compact .agent-markdown__list,
.agent-markdown.is-compact .agent-markdown__blockquote {
  margin: 4px 0;
}

.agent-markdown.is-compact .agent-markdown__heading {
  margin: 8px 0 4px;
  font-size: inherit;
  font-weight: 600;
  line-height: inherit;
}

.agent-markdown.is-compact .agent-markdown__block.is-heading + .agent-markdown__block.is-list .agent-markdown__list {
  margin-top: 2px;
}

.agent-markdown.is-compact .agent-markdown__list {
  gap: 2px;
}

.agent-markdown.is-compact .agent-markdown__list-item::marker {
  color: inherit;
  line-height: inherit;
}

.agent-markdown.is-compact .agent-markdown__list-item > .agent-markdown > .agent-markdown__block > .agent-markdown__list {
  gap: 2px;
  margin-top: 2px;
}

.agent-markdown.is-compact .agent-markdown__code-block,
.agent-markdown.is-compact .agent-markdown__svg-block,
.agent-markdown.is-compact .agent-markdown__html-block,
.agent-markdown.is-compact .agent-markdown__table-wrap,
.agent-markdown.is-compact .agent-markdown__blockquote {
  margin: 4px 0;
}

.agent-markdown.is-compact .agent-markdown__code-block pre {
  padding: 8px 10px;
  font-size: 11px;
  line-height: 16px;
}

.agent-markdown.is-compact .agent-markdown__table {
  font-size: inherit;
  line-height: inherit;
}

.agent-markdown.is-compact .agent-markdown__table-cell {
  min-width: 72px;
  max-width: 220px;
}

.agent-markdown.is-compact .agent-markdown__table th,
.agent-markdown.is-compact .agent-markdown__table td {
  padding: 4px 8px;
}

.agent-markdown.is-compact .agent-markdown__table th:first-child,
.agent-markdown.is-compact .agent-markdown__table td:first-child {
  padding-left: 0;
}

.agent-markdown.is-compact .agent-markdown__table th:last-child,
.agent-markdown.is-compact .agent-markdown__table td:last-child {
  padding-right: 0;
}

.agent-markdown.is-compact .agent-markdown__blockquote {
  padding-left: 8px;
}

.agent-markdown.is-compact .agent-markdown__hr {
  margin: 8px 0;
}

.agent-markdown.is-compact .agent-markdown__svg-toolbar,
.agent-markdown.is-compact .agent-markdown__html-toolbar {
  padding: 5px 8px;
}

.agent-markdown.is-compact .agent-markdown__svg-source .agent-markdown__code-block,
.agent-markdown.is-compact .agent-markdown__html-source .agent-markdown__code-block {
  margin: 0;
}

.agent-markdown.is-compact .agent-markdown__html-frame {
  height: clamp(180px, 36vh, 340px);
  min-height: 180px;
}

.agent-markdown.is-compact :deep(.agent-markdown__inline-code) {
  padding: 0 3px;
  border-radius: 4px;
  font-size: 1em;
}

.agent-markdown.is-compact :deep(.agent-markdown__link) {
  color: inherit;
  font-weight: inherit;
  text-decoration: underline dotted;
}

.agent-html-fullscreen {
  position: fixed;
  inset: 0;
  z-index: 400;
  display: flex;
  flex-direction: column;
  background: var(--paper, #ffffff);
  color: var(--ink, #1c2430);
}

.agent-html-fullscreen__bar {
  display: flex;
  align-items: center;
  gap: 8px;
  flex: none;
  padding: 8px 14px;
  border-bottom: 1px solid var(--line, #dfe3ea);
  background: var(--paper, #ffffff);
  background: color-mix(in srgb, var(--paper, #ffffff) 92%, transparent);
  color: var(--ink, #1c2430);
  backdrop-filter: blur(12px);
  -webkit-backdrop-filter: blur(12px);
}

.agent-html-fullscreen__title {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  color: var(--ink, #1c2430);
  font-size: 12px;
  font-weight: 650;
  line-height: 20px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent-html-fullscreen__copy-status {
  flex: none;
  color: #dc2626;
  font-size: 11px;
  font-weight: 600;
  line-height: 20px;
  white-space: nowrap;
}

.agent-html-fullscreen__actions {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  flex: none;
}

.agent-html-fullscreen__action {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 24px;
  height: 24px;
  padding: 0;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--muted, #657083);
  cursor: pointer;
  transition: background 140ms ease, color 140ms ease;
}

.agent-html-fullscreen__action svg {
  display: block;
  width: 14px;
  height: 14px;
}

.agent-html-fullscreen__action:hover {
  background: color-mix(in srgb, var(--ink, #1c2430) 7%, transparent);
  color: var(--ink, #1c2430);
}

.agent-html-fullscreen__action:focus-visible {
  outline: 2px solid var(--blue, #2563eb);
  outline-offset: 1px;
}

.agent-html-fullscreen__copy.is-copied {
  color: color-mix(in srgb, #16a34a 86%, var(--ink, #1c2430));
}

.agent-html-fullscreen__copy.is-failed {
  color: #dc2626;
}

.agent-html-fullscreen__frame {
  display: block;
  flex: 1;
  width: 100%;
  height: 100%;
  min-height: 0;
  border: 0;
  background: #ffffff;
}

.agent-html-fullscreen-enter-active,
.agent-html-fullscreen-leave-active {
  transition: opacity 180ms ease;
}

.agent-html-fullscreen-enter-active .agent-html-fullscreen__frame,
.agent-html-fullscreen-leave-active .agent-html-fullscreen__frame {
  transition: transform 220ms cubic-bezier(0.22, 1, 0.36, 1);
}

.agent-html-fullscreen-enter-from,
.agent-html-fullscreen-leave-to {
  opacity: 0;
}

.agent-html-fullscreen-enter-from .agent-html-fullscreen__frame,
.agent-html-fullscreen-leave-to .agent-html-fullscreen__frame {
  transform: scale(0.985);
}

@keyframes agent-markdown-svg-in {
  from {
    opacity: 0;
    transform: translateY(5px) scale(0.992);
  }
  to {
    opacity: 1;
    transform: translateY(0) scale(1);
  }
}

@keyframes agent-artifact-dot {
  0%,
  80%,
  100% {
    opacity: 0.3;
    transform: translateY(0);
  }
  40% {
    opacity: 1;
    transform: translateY(-2px);
  }
}

@keyframes agent-artifact-shimmer {
  from {
    background-position: 100% 0;
  }
  to {
    background-position: -100% 0;
  }
}

@media (prefers-reduced-motion: reduce) {
  .agent-markdown__code-block pre,
  .agent-markdown__svg-block,
  .agent-markdown__svg-preview,
  .agent-markdown__svg-image-button,
  .agent-markdown__svg-mode,
  .agent-markdown__html-mode,
  .agent-markdown__block-toggle,
  .agent-markdown__block-copy,
  .agent-markdown__block-download,
  .agent-markdown__block-fit-height,
  .agent-markdown__block-fullscreen,
  .agent-markdown__html-resizer::after,
  .agent-markdown__block-toggle svg,
  .agent-markdown__artifact-placeholder-dots i,
  .agent-markdown__artifact-placeholder-line,
  .agent-markdown__table-wrap,
  .agent-html-fullscreen-enter-active,
  .agent-html-fullscreen-leave-active,
  .agent-html-fullscreen-enter-active .agent-html-fullscreen__frame,
  .agent-html-fullscreen-leave-active .agent-html-fullscreen__frame,
  .agent-html-fullscreen__action,
  .agent-markdown__code-block pre::-webkit-scrollbar-thumb,
  .agent-markdown__table-wrap::-webkit-scrollbar-thumb {
    transition: none;
    animation: none;
  }
}
</style>
