<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch, type CSSProperties } from "vue";
import {
  formatAgentToolName,
  isToolPart,
  normalizeAgentModel,
  normalizeAgentFollowUpQuestions,
  normalizeAgentTokenUsage,
} from "@dailypaper/agent-ui-core";
import type {
  AgentDynamicToolPart,
  AgentMessagePart,
  AgentSourceDocumentPart,
  AgentUIMessage,
} from "@dailypaper/agent-ui-core";
import {
  formatAgentDuration,
  formatAgentMessageClock,
  formatAgentUiLabel,
  formatAgentUsageSummary,
  resolveAgentUiLabels,
  type AgentUiLabels,
} from "../labels";
import type {
  AgentArtifactSaveHandler,
  AgentHighlightActionPayload,
  AgentImageZoomPayload,
  AgentSourceFocusPayload,
  AgentSourceFocusTarget,
  AgentToolActionPayload,
  AgentToolRendererRegistry,
} from "../types";
import type { MarkdownCitationNode, MarkdownCitationTarget } from "../markdown";
import { isSvgMediaType, safeSvgImageSrc } from "../svg";
import { reasoningPreview, reasoningText } from "../reasoning";
import {
  CLIPBOARD_FEEDBACK_DURATION_MS,
  writeClipboardText,
  type ClipboardCopyStatus,
} from "../clipboard";
import AgentMarkdown from "./AgentMarkdown.vue";
import AgentToolPart from "./AgentToolPart.vue";
import AgentUsagePanel from "./AgentUsagePanel.vue";

const props = defineProps<{
  message: AgentUIMessage;
  labels?: Partial<AgentUiLabels>;
  toolRenderers?: AgentToolRendererRegistry;
  toolTitles?: Record<string, string>;
  saveArtifact?: AgentArtifactSaveHandler;
  followUpsEnabled?: boolean;
}>();

const emit = defineEmits<{
  (event: "approve", payload: AgentToolActionPayload): void;
  (event: "reject", payload: AgentToolActionPayload): void;
  (event: "keep", payload: AgentHighlightActionPayload): void;
  (event: "discard", payload: AgentHighlightActionPayload): void;
  (event: "focus-source", payload: AgentSourceFocusPayload): void;
  (event: "select-follow-up", question: string): void;
}>();

const resolvedLabels = computed(() => resolveAgentUiLabels(props.labels));
const IMAGE_SCALE_MIN = 0.25;
const IMAGE_SCALE_MAX = 4;
const IMAGE_SCALE_STEP = 0.1;
const IMAGE_SCALE_RESET = 1;
const LIGHTBOX_PDF_KEYS = new Set([
  "PageUp",
  "PageDown",
  "ArrowLeft",
  "ArrowRight",
  "ArrowUp",
  "ArrowDown",
  "F11",
]);

const zoomedImage = ref<AgentImageZoomPayload | null>(null);
const zoomedImageClose = ref<HTMLButtonElement | null>(null);
const zoomedImageStage = ref<HTMLDivElement | null>(null);
const zoomedImageElement = ref<HTMLImageElement | null>(null);
const imageScale = ref(IMAGE_SCALE_RESET);
const imageNaturalSize = ref<{ width: number; height: number } | null>(null);
const lightboxStageSize = ref({ width: 0, height: 0 });
const imagePannable = ref(false);
const imagePanning = ref(false);
let previousFocus: HTMLElement | null = null;
let copyResetTimer: ReturnType<typeof setTimeout> | null = null;
let copyRequestId = 0;
let disposed = false;

interface ImagePanState {
  pointerId: number | undefined;
  startX: number;
  startY: number;
  scrollLeft: number;
  scrollTop: number;
}

let imagePan: ImagePanState | null = null;
const IMAGE_STAGE_PADDING = 24;

function clampImageScale(value: number): number {
  const rounded = Math.round(value * 100) / 100;
  return Math.min(IMAGE_SCALE_MAX, Math.max(IMAGE_SCALE_MIN, rounded));
}

const imageZoomPercent = computed(() => `${Math.round(imageScale.value * 100)}%`);

const zoomedImageStyle = computed<CSSProperties | undefined>(() => {
  if (!zoomedImage.value) return undefined;
  const natural = imageNaturalSize.value;
  if (!natural) {
    return {
      maxWidth: "100%",
      maxHeight: "calc(min(72vh, 100vh - 168px) - 24px)",
      transform: `scale(${imageScale.value})`,
      transformOrigin: "center center",
    };
  }
  const stage = lightboxStageSize.value;
  const availableWidth = Math.max(1, stage.width - IMAGE_STAGE_PADDING);
  const availableHeight = Math.max(1, stage.height - IMAGE_STAGE_PADDING);
  const fitScale = Math.min(
    1,
    availableWidth > 0 ? availableWidth / natural.width : 1,
    availableHeight > 0 ? availableHeight / natural.height : 1,
  );
  const scale = fitScale * imageScale.value;
  return {
    width: `${Math.max(1, Math.round(natural.width * scale))}px`,
    height: `${Math.max(1, Math.round(natural.height * scale))}px`,
    maxWidth: "none",
    maxHeight: "none",
    transform: "none",
  };
});

function updateLightboxStageSize(): void {
  const stage = zoomedImageStage.value;
  const fallbackWidth = typeof window === "undefined"
    ? 0
    : Math.min(window.innerWidth * 0.92, 1280) - IMAGE_STAGE_PADDING;
  const fallbackHeight = typeof window === "undefined"
    ? 0
    : Math.min(window.innerHeight * 0.72, window.innerHeight - 168) - IMAGE_STAGE_PADDING;
  const width = stage?.clientWidth || fallbackWidth;
  const height = stage?.clientHeight || fallbackHeight;
  lightboxStageSize.value = {
    width: Math.max(0, Math.round(width)),
    height: Math.max(0, Math.round(height)),
  };
  syncImagePanMode();
}

function captureZoomedImageSize(image: HTMLImageElement | null): void {
  if (!image || !image.complete || image.naturalWidth <= 0 || image.naturalHeight <= 0) return;
  imageNaturalSize.value = { width: image.naturalWidth, height: image.naturalHeight };
}

function resetLightboxScroll(): void {
  const stage = zoomedImageStage.value;
  if (!stage) return;
  stage.scrollLeft = 0;
  stage.scrollTop = 0;
}

function syncImagePanMode(): void {
  const stage = zoomedImageStage.value;
  if (!stage || !zoomedImage.value) {
    imagePannable.value = false;
    stopImagePan();
    return;
  }
  const pannable = stage.scrollWidth > stage.clientWidth + 1
    || stage.scrollHeight > stage.clientHeight + 1;
  imagePannable.value = pannable;
  if (!pannable) stopImagePan();
}

function imageScaleAnchor(clientX?: number, clientY?: number): {
  xRatio: number;
  yRatio: number;
  clientX: number;
  clientY: number;
} | null {
  const stage = zoomedImageStage.value;
  const image = zoomedImageElement.value;
  if (!stage || !image) return null;
  const stageRect = stage.getBoundingClientRect();
  const imageRect = image.getBoundingClientRect();
  if (imageRect.width <= 0 || imageRect.height <= 0) return null;
  const anchorX = clientX ?? stageRect.left + stage.clientWidth / 2;
  const anchorY = clientY ?? stageRect.top + stage.clientHeight / 2;
  return {
    xRatio: (anchorX - imageRect.left) / imageRect.width,
    yRatio: (anchorY - imageRect.top) / imageRect.height,
    clientX: anchorX,
    clientY: anchorY,
  };
}

function restoreImageScaleAnchor(anchor: ReturnType<typeof imageScaleAnchor>): void {
  const stage = zoomedImageStage.value;
  const image = zoomedImageElement.value;
  if (!anchor || !stage || !image) {
    syncImagePanMode();
    return;
  }
  const stageRect = stage.getBoundingClientRect();
  const imageRect = image.getBoundingClientRect();
  if (imageRect.width > 0 && imageRect.height > 0) {
    const desiredLeft = anchor.clientX - anchor.xRatio * imageRect.width;
    const desiredTop = anchor.clientY - anchor.yRatio * imageRect.height;
    stage.scrollLeft = Math.max(0, desiredLeft - stageRect.left);
    stage.scrollTop = Math.max(0, desiredTop - stageRect.top);
  }
  syncImagePanMode();
}

function setImageScale(value: number, clientX?: number, clientY?: number): void {
  const next = clampImageScale(value);
  if (next === imageScale.value) return;
  const anchor = imageScaleAnchor(clientX, clientY);
  imageScale.value = next;
  void nextTick(() => restoreImageScaleAnchor(anchor));
}

function adjustImageScale(delta: number, clientX?: number, clientY?: number): void {
  setImageScale(imageScale.value + delta, clientX, clientY);
}

function resetImageScale(): void {
  stopImagePan();
  imageScale.value = IMAGE_SCALE_RESET;
  void nextTick(() => {
    resetLightboxScroll();
    syncImagePanMode();
  });
}

function onZoomedImageLoad(event: Event): void {
  captureZoomedImageSize(event.currentTarget as HTMLImageElement | null);
  updateLightboxStageSize();
  void nextTick(syncImagePanMode);
}

function onZoomedImagePointerDown(event: PointerEvent): void {
  if (event.button !== 0) return;
  const stage = zoomedImageStage.value;
  if (!stage) return;
  const pannable = stage.scrollWidth > stage.clientWidth + 1
    || stage.scrollHeight > stage.clientHeight + 1;
  imagePannable.value = pannable;
  if (!pannable) return;
  event.preventDefault();
  const pointerId = typeof event.pointerId === "number" ? event.pointerId : undefined;
  imagePan = {
    pointerId,
    startX: event.clientX,
    startY: event.clientY,
    scrollLeft: stage.scrollLeft,
    scrollTop: stage.scrollTop,
  };
  imagePanning.value = true;
  if (pointerId !== undefined) {
    try {
      zoomedImageElement.value?.setPointerCapture?.(pointerId);
    } catch {}
  }
  window.addEventListener("pointermove", onZoomedImagePointerMove);
  window.addEventListener("pointerup", stopImagePan);
  window.addEventListener("pointercancel", stopImagePan);
  window.addEventListener("blur", stopImagePan);
}

function imagePanPointerMatches(pan: ImagePanState, event: PointerEvent): boolean {
  return pan.pointerId === undefined
    || typeof event.pointerId !== "number"
    || event.pointerId === pan.pointerId;
}

function onZoomedImagePointerMove(event: PointerEvent): void {
  const pan = imagePan;
  const stage = zoomedImageStage.value;
  if (!pan || !stage || !imagePanPointerMatches(pan, event)) return;
  event.preventDefault();
  const maxLeft = Math.max(0, stage.scrollWidth - stage.clientWidth);
  const maxTop = Math.max(0, stage.scrollHeight - stage.clientHeight);
  stage.scrollLeft = Math.min(
    maxLeft,
    Math.max(0, pan.scrollLeft - (event.clientX - pan.startX)),
  );
  stage.scrollTop = Math.min(
    maxTop,
    Math.max(0, pan.scrollTop - (event.clientY - pan.startY)),
  );
}

function stopImagePan(event?: Event): void {
  const pan = imagePan;
  if (!pan) return;
  if (
    event
    && "pointerId" in event
    && typeof (event as PointerEvent).pointerId === "number"
    && pan.pointerId !== undefined
    && (event as PointerEvent).pointerId !== pan.pointerId
  ) {
    return;
  }
  imagePan = null;
  imagePanning.value = false;
  window.removeEventListener("pointermove", onZoomedImagePointerMove);
  window.removeEventListener("pointerup", stopImagePan);
  window.removeEventListener("pointercancel", stopImagePan);
  window.removeEventListener("blur", stopImagePan);
  const image = zoomedImageElement.value;
  if (image && pan.pointerId !== undefined) {
    try {
      if (image.hasPointerCapture?.(pan.pointerId)) image.releasePointerCapture?.(pan.pointerId);
    } catch {}
  }
}

function openImage(payload: AgentImageZoomPayload): void {
  const src = payload.src?.trim();
  if (!src) return;
  stopImagePan();
  previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  imageScale.value = IMAGE_SCALE_RESET;
  imageNaturalSize.value = null;
  imagePannable.value = false;
  imagePanning.value = false;
  zoomedImage.value = { src, alt: payload.alt?.trim() ?? "" };
  void nextTick(() => {
    zoomedImageClose.value?.focus();
    updateLightboxStageSize();
    resetLightboxScroll();
    captureZoomedImageSize(zoomedImageElement.value);
    syncImagePanMode();
  });
}

function closeImage(): void {
  stopImagePan();
  zoomedImage.value = null;
  imageScale.value = IMAGE_SCALE_RESET;
  imageNaturalSize.value = null;
  imagePannable.value = false;
  const target = previousFocus;
  previousFocus = null;
  if (target?.isConnected) void nextTick(() => target.focus());
}

function onZoomImageKeydown(event: KeyboardEvent): void {
  if (!zoomedImage.value) return;
  const key = event.key;
  const isCloseKey = key === "Escape";
  const isZoomKey = key === "+" || key === "=" || key === "-" || key === "_" || key === "0";
  if (!isCloseKey && !isZoomKey && !LIGHTBOX_PDF_KEYS.has(key)) return;
  event.preventDefault();
  event.stopPropagation();
  event.stopImmediatePropagation();
  if (isCloseKey) closeImage();
  else if (key === "+" || key === "=") adjustImageScale(IMAGE_SCALE_STEP);
  else if (key === "-" || key === "_") adjustImageScale(-IMAGE_SCALE_STEP);
  else if (key === "0") resetImageScale();
}

function onImageLightboxWheel(event: WheelEvent): void {
  if (!zoomedImage.value) return;
  if (event.ctrlKey || event.metaKey) {
    event.preventDefault();
    event.stopPropagation();
    event.stopImmediatePropagation();
    if (event.deltaY === 0) return;
    adjustImageScale(
      event.deltaY < 0 ? IMAGE_SCALE_STEP : -IMAGE_SCALE_STEP,
      event.clientX,
      event.clientY,
    );
    return;
  }
  event.stopPropagation();
}

watch(zoomedImage, (image) => {
  if (image) {
    window.addEventListener("keydown", onZoomImageKeydown, true);
    window.addEventListener("resize", updateLightboxStageSize);
  } else {
    stopImagePan();
    window.removeEventListener("keydown", onZoomImageKeydown, true);
    window.removeEventListener("resize", updateLightboxStageSize);
  }
});

onBeforeUnmount(() => {
  disposed = true;
  copyRequestId += 1;
  clearCopyResetTimer();
  stopImagePan();
  window.removeEventListener("keydown", onZoomImageKeydown, true);
  window.removeEventListener("resize", updateLightboxStageSize);
});

const roleLabel = computed(() => {
  const labels = resolvedLabels.value;
  if (props.message.role === "user") return labels.roleUser;
  if (props.message.role === "system") return labels.roleSystem;
  return labels.roleAssistant;
});

const messageError = computed(() => {
  const value = props.message.metadata?.errorText;
  return typeof value === "string" && value.trim() ? value.trim() : "";
});

const messageClock = computed(() => {
  const createdAt = props.message.createdAt;
  if (typeof createdAt !== "string" || !createdAt.trim()) return undefined;
  return formatAgentMessageClock(createdAt, resolvedLabels.value);
});

const messageDuration = computed(() => {
  if (props.message.role === "assistant" && hasActivePart(props.message.parts)) {
    return undefined;
  }
  const durationMs = props.message.metadata?.durationMs;
  if (typeof durationMs !== "number" || !Number.isFinite(durationMs) || durationMs < 0) {
    return undefined;
  }
  return formatAgentDuration(durationMs, resolvedLabels.value);
});

const messageUsage = computed(() => {
  if (props.message.role !== "assistant") return undefined;
  if (hasActivePart(props.message.parts)) return undefined;
  const usage = normalizeAgentTokenUsage(props.message.metadata?.usage);
  if (!usage) return undefined;
  const labels = resolvedLabels.value;
  if (!formatAgentUsageSummary(usage, labels)) return undefined;
  const model = props.message.metadata?.model;
  const normalizedModel = normalizeAgentModel(model);
  return {
    usage,
    ...(normalizedModel ? { model: normalizedModel } : {}),
  };
});

const followUpQuestions = computed(() => {
  if (props.followUpsEnabled === false) return [];
  if (props.message.role !== "assistant" || hasActivePart(props.message.parts)) return [];
  return normalizeAgentFollowUpQuestions(props.message.metadata?.followUpQuestions);
});

const copyableText = computed(() => {
  if (props.message.role !== "user" && props.message.role !== "assistant") return "";
  const chunks: string[] = [];
  for (const part of props.message.parts) {
    if (part.type === "text" && part.text.trim()) chunks.push(part.text);
  }
  return chunks.join("\n\n");
});

const canCopyMessage = computed(() => Boolean(copyableText.value));
const hasMessageFooter = computed(() => Boolean(
  messageClock.value || messageDuration.value || messageUsage.value || canCopyMessage.value,
));
const copyStatus = ref<ClipboardCopyStatus>("idle");
const copyActionLabel = computed(() => {
  const labels = resolvedLabels.value;
  if (copyStatus.value === "copied") return labels.copied;
  if (copyStatus.value === "failed") return labels.copyFailed;
  return labels.copy;
});

function clearCopyResetTimer(): void {
  if (copyResetTimer === null) return;
  clearTimeout(copyResetTimer);
  copyResetTimer = null;
}

function resetCopyFeedback(): void {
  clearCopyResetTimer();
  copyStatus.value = "idle";
}

async function copyMessageText(): Promise<void> {
  const text = copyableText.value;
  if (!text) return;
  const requestId = ++copyRequestId;
  clearCopyResetTimer();
  const succeeded = await writeClipboardText(text);
  if (disposed || requestId !== copyRequestId) return;
  if (!succeeded) {
    copyStatus.value = "failed";
    return;
  }
  copyStatus.value = "copied";
  copyResetTimer = setTimeout(() => {
    copyResetTimer = null;
    if (copyStatus.value === "copied") copyStatus.value = "idle";
  }, CLIPBOARD_FEEDBACK_DURATION_MS);
}

const processOpenOverride = ref<boolean | null>(null);

watch(() => props.message.id, () => {
  processOpenOverride.value = null;
  sectionGroupOpen.value = {};
  copyRequestId += 1;
  resetCopyFeedback();
});

function hasActivePart(parts: readonly AgentMessagePart[]): boolean {
  return parts.some((part) => {
    if (part.type === "text" || part.type === "reasoning") return part.state === "streaming";
    if (part.type === "dynamic-tool") {
      return part.state === "input-streaming"
        || part.state === "input-available"
        || part.state === "approval-requested";
    }
    return false;
  });
}

function isPendingHighlightPart(part: AgentMessagePart): boolean {
  if (part.type !== "dynamic-tool" || part.toolName !== "highlight_passage") return false;
  const output = asRecord(part.output);
  if (!output || output.status !== "pending") return false;
  const annotation = asRecord(output.annotation);
  return Boolean(asString(output.annotationId) ?? (annotation ? asString(annotation.id) : undefined));
}

function isPinnedProcessPart(part: AgentMessagePart): boolean {
  if (part.type !== "dynamic-tool") return false;
  return isPendingHighlightPart(part) || part.state === "approval-requested";
}

const finalAnswerIndex = computed(() => {
  if (props.message.role !== "assistant") return -1;
  for (let index = props.message.parts.length - 1; index >= 0; index -= 1) {
    const part = props.message.parts[index];
    if (part?.type === "text" && part.text.trim()) return index;
  }
  return -1;
});

const processPartIndexes = computed<ReadonlySet<number>>(() => {
  const answerIndex = finalAnswerIndex.value;
  if (answerIndex <= 0 || hasActivePart(props.message.parts)) return new Set();
  const indexes = new Set<number>();
  for (let index = 0; index < answerIndex; index += 1) {
    const part = props.message.parts[index];
    if (part && !isPinnedProcessPart(part)) indexes.add(index);
  }
  return indexes;
});

const firstProcessIndex = computed(() => {
  let first = -1;
  for (const index of processPartIndexes.value) {
    if (first < 0 || index < first) first = index;
  }
  return first;
});

const processStepCount = computed(() => {
  let count = 0;
  for (const index of processPartIndexes.value) {
    if (props.message.parts[index]?.type !== "step-start") count += 1;
  }
  return count;
});

const processFoldable = computed(() => processStepCount.value > 0);
const processOpen = computed(() => processOpenOverride.value ?? false);
const processToggleLabel = computed(() => {
  const labels = resolvedLabels.value;
  return `${labels.processCompleted} · ${formatAgentUiLabel(labels.processStepCount, { count: processStepCount.value })}`;
});
const processToggleActionLabel = computed(() => (
  processOpen.value ? resolvedLabels.value.processHide : resolvedLabels.value.processShow
));

function showProcessToggle(index: number): boolean {
  return processFoldable.value && index === firstProcessIndex.value;
}

function isPartHidden(index: number): boolean {
  return processFoldable.value && !processOpen.value && processPartIndexes.value.has(index);
}

function toggleProcess(): void {
  processOpenOverride.value = !processOpen.value;
}

interface SectionGroup {
  key: string;
  label: string;
  firstIndex: number;
  partIndexes: number[];
  parts: AgentDynamicToolPart[];
  active: boolean;
  pages: number;
  readCount: number;
}

const sectionGroupOpen = ref<Record<string, boolean>>({});

function finiteNumber(value: unknown): number | undefined {
  return typeof value === "number" && Number.isFinite(value) ? value : undefined;
}

function stringList(value: unknown): string[] {
  if (!Array.isArray(value)) return [];
  return value
    .map((item) => asString(item))
    .filter((item): item is string => Boolean(item));
}

function sectionSelectorsFromInput(input: unknown): string[] {
  const record = asRecord(input);
  if (!record) return [];
  const single = asString(record.section)
    ?? asString(record.sectionId)
    ?? asString(record.section_id);
  const multiple = stringList(record.sections);
  return single ? [single, ...multiple] : multiple;
}

function sectionGroupInfo(part: AgentMessagePart): {
  part: AgentDynamicToolPart;
  key: string;
  label: string;
} | null {
  if (part.type !== "dynamic-tool" || part.toolName !== "read_paper_sections") return null;
  const selectors = sectionSelectorsFromInput(part.input);
  if (selectors.length === 0) return null;
  const output = asRecord(part.output);
  const outputSections = Array.isArray(output?.sections) ? output.sections : [];
  const outputNames = outputSections
    .map((item) => asString(asRecord(item)?.name))
    .filter((name): name is string => Boolean(name));
  const names = outputNames.length > 0 ? outputNames : selectors;
  const key = `section:${names.map((name) => name.toLowerCase()).join("|")}`;
  const label = names.length === 1 ? names[0]! : `${names[0]} +${names.length - 1}`;
  return { part, key, label };
}

function sectionCallPages(part: AgentDynamicToolPart): number {
  const output = asRecord(part.output);
  const sections = Array.isArray(output?.sections) ? output.sections : [];
  let pages = 0;
  for (const item of sections) {
    const record = asRecord(item);
    if (!record) continue;
    const pageCount = finiteNumber(record.pageCount);
    if (pageCount !== undefined && pageCount > 0) {
      pages += Math.floor(pageCount);
      continue;
    }
    const startPage = finiteNumber(record.startPage);
    const endPage = finiteNumber(record.endPage);
    if (startPage !== undefined && endPage !== undefined && endPage >= startPage) {
      pages += Math.floor(endPage - startPage + 1);
    }
  }
  return pages;
}

function isActiveToolState(state: AgentDynamicToolPart["state"]): boolean {
  return state === "input-streaming"
    || state === "input-available"
    || state === "approval-requested";
}

const sectionGroups = computed<SectionGroup[]>(() => {
  const groups = new Map<string, SectionGroup>();
  props.message.parts.forEach((part, index) => {
    const info = sectionGroupInfo(part);
    if (!info) return;
    let group = groups.get(info.key);
    if (!group) {
      group = {
        key: info.key,
        label: info.label,
        firstIndex: index,
        partIndexes: [],
        parts: [],
        active: false,
        pages: 0,
        readCount: 0,
      };
      groups.set(info.key, group);
    }
    group.partIndexes.push(index);
    group.parts.push(info.part);
    group.readCount += 1;
    if (isActiveToolState(info.part.state)) group.active = true;
    group.pages = Math.max(group.pages, sectionCallPages(info.part));
  });
  return [...groups.values()];
});

const sectionGroupByFirstIndex = computed(() => {
  const map = new Map<number, SectionGroup>();
  for (const group of sectionGroups.value) map.set(group.firstIndex, group);
  return map;
});

const groupedSectionPartIndexes = computed<ReadonlySet<number>>(() => {
  const indexes = new Set<number>();
  for (const group of sectionGroups.value) {
    for (const index of group.partIndexes) indexes.add(index);
  }
  return indexes;
});

function sectionGroupAt(index: number): SectionGroup | undefined {
  return sectionGroupByFirstIndex.value.get(index);
}

function isGroupedSectionPart(index: number): boolean {
  return groupedSectionPartIndexes.value.has(index);
}

function sectionGroupIsOpen(key: string): boolean {
  return Boolean(sectionGroupOpen.value[key]);
}

function sectionGroupIsOpenAt(index: number): boolean {
  const group = sectionGroupAt(index);
  return group ? sectionGroupIsOpen(group.key) : false;
}

function sectionGroupIsActiveAt(index: number): boolean {
  return sectionGroupAt(index)?.active ?? false;
}

function sectionGroupPartsAt(index: number): AgentDynamicToolPart[] {
  return sectionGroupAt(index)?.parts ?? [];
}

function sectionGroupTitleAt(index: number): string {
  const group = sectionGroupAt(index);
  if (!group) return "";
  const labels = resolvedLabels.value;
  return formatAgentUiLabel(group.active ? labels.sectionReading : labels.sectionRead, {
    section: group.label,
  });
}

function sectionGroupMetaAt(index: number): string | undefined {
  const group = sectionGroupAt(index);
  if (!group || group.active || group.pages <= 0) return undefined;
  const labels = resolvedLabels.value;
  return group.readCount > 1
    ? formatAgentUiLabel(labels.sectionReadMeta, { pages: group.pages, count: group.readCount })
    : formatAgentUiLabel(labels.sectionPages, { pages: group.pages });
}

function sectionGroupActionLabelAt(index: number): string {
  const labels = resolvedLabels.value;
  return sectionGroupIsOpenAt(index) ? labels.sectionHideDetails : labels.sectionShowDetails;
}

function toggleSectionGroupAt(index: number): void {
  const group = sectionGroupAt(index);
  if (!group) return;
  sectionGroupOpen.value = {
    ...sectionGroupOpen.value,
    [group.key]: !sectionGroupOpen.value[group.key],
  };
}

function asRecord(value: unknown): Record<string, unknown> | undefined {
  return typeof value === "object" && value !== null && !Array.isArray(value)
    ? value as Record<string, unknown>
    : undefined;
}

function asString(value: unknown): string | undefined {
  return typeof value === "string" && value.trim() ? value.trim() : undefined;
}

function isHttpUrl(value: unknown): value is string {
  return typeof value === "string" && /^https?:\/\//i.test(value);
}

const filePreviewCache = new WeakMap<AgentMessagePart, string | undefined>();

function filePreviewSrc(part: Extract<AgentMessagePart, { type: "file" }>): string | undefined {
  if (filePreviewCache.has(part)) return filePreviewCache.get(part);
  let src: string | undefined;
  if (isSvgMediaType(part.mediaType)) {
    src = safeSvgImageSrc(part.previewUrl) ?? safeSvgImageSrc(part.url);
  } else if (part.previewUrl && part.mediaType.toLowerCase().startsWith("image/")) {
    src = part.previewUrl;
  }
  filePreviewCache.set(part, src);
  return src;
}

function openFilePreview(part: Extract<AgentMessagePart, { type: "file" }>): void {
  const src = filePreviewSrc(part);
  if (!src) return;
  openImage({ src, alt: part.filename ?? resolvedLabels.value.fileLabel });
}

function formatSourcePage(pageIndex: number): string {
  return formatAgentUiLabel(resolvedLabels.value.sourcePage, { page: pageIndex + 1 });
}

let citationLabelCache = new WeakMap<
  MarkdownCitationNode,
  { labels: AgentUiLabels; value: string }
>();
let citationTooltipCache = new WeakMap<
  MarkdownCitationNode,
  { labels: AgentUiLabels; value: string }
>();
interface CitationFocusEntry {
  target: MarkdownCitationTarget;
  source?: AgentSourceDocumentPart;
  payload: AgentSourceFocusTarget;
}
interface CitationResolution {
  entries: CitationFocusEntry[];
  targets: AgentSourceFocusTarget[];
}
let citationResolutionCache = new WeakMap<
  MarkdownCitationNode,
  CitationResolution
>();
let citationCacheIndex: SourceIndex | null = null;
const compactQuoteCache = new Map<string, string>();
const normalizedQuoteCache = new Map<string, string>();
const QUOTE_CACHE_LIMIT = 256;

function cachedString(cache: Map<string, string>, key: string, compute: () => string): string {
  const cached = cache.get(key);
  if (cached !== undefined) return cached;
  const value = compute();
  if (cache.size >= QUOTE_CACHE_LIMIT) {
    const oldest = cache.keys().next().value;
    if (oldest !== undefined) cache.delete(oldest);
  }
  cache.set(key, value);
  return value;
}

function compactQuoteText(value: string): string {
  return cachedString(compactQuoteCache, value, () => value.replace(/\s+/g, " ").trim());
}

function validCitationPage(
  target: MarkdownCitationTarget,
  source?: AgentSourceDocumentPart,
): number | undefined {
  if (source?.pageIndex !== undefined && Number.isFinite(source.pageIndex) && source.pageIndex >= 0) {
    return Math.floor(source.pageIndex) + 1;
  }
  if (Number.isFinite(target.page) && (target.page ?? 0) >= 1) {
    return Math.floor(target.page as number);
  }
  return undefined;
}

function formatCitationEntryLabel(
  target: MarkdownCitationTarget,
  source?: AgentSourceDocumentPart,
): string {
  const labels = resolvedLabels.value;
  const targetPage = Number.isFinite(target.page) && (target.page ?? 0) >= 1
    ? Math.floor(target.page as number)
    : undefined;
  const sourcePage = source?.pageIndex !== undefined && Number.isFinite(source.pageIndex)
    ? Math.floor(source.pageIndex) + 1
    : undefined;
  const page = target.kind === "figure" ? (sourcePage ?? targetPage) : (targetPage ?? sourcePage);
  const validPage = page !== undefined && page >= 1;
  if (target.kind === "figure") {
    const figure = target.figure ?? (source ? sourceFigureNumber(source) : undefined);
    if (figure) {
      return validPage
        ? formatAgentUiLabel(labels.citationJumpFigure, { figure, page })
        : formatAgentUiLabel(labels.citationJumpFigureNoPage, { figure });
    }
  }
  if (target.kind === "passage" && validPage) {
    return formatAgentUiLabel(labels.citationJumpPassage, { page });
  }
  return validPage
    ? formatAgentUiLabel(labels.citationJump, { page })
    : target.label;
}

function citationLabel(page: number, citation?: MarkdownCitationNode): string {
  if (!citation) {
    const labels = resolvedLabels.value;
    return Number.isFinite(page) && page >= 1
      ? formatAgentUiLabel(labels.citationJump, { page })
      : "";
  }
  const labels = resolvedLabels.value;
  syncCitationSourceCache();
  const cached = citationLabelCache.get(citation);
  if (cached && cached.labels === labels) return cached.value;
  const resolution = resolveCitation(citation);
  let value: string;
  if (resolution.entries.length > 1) {
    value = formatAgentUiLabel(labels.citationJumpMultiple, { count: resolution.entries.length });
  } else if (resolution.entries[0]) {
    const entry = resolution.entries[0];
    value = formatCitationEntryLabel(entry.target, entry.source);
  } else {
    value = formatCitationEntryLabel(citation);
  }
  citationLabelCache.set(citation, { labels, value });
  return value;
}

function citationTooltip(page: number, citation?: MarkdownCitationNode): string {
  if (!citation) return citationLabel(page);
  const labels = resolvedLabels.value;
  syncCitationSourceCache();
  const cached = citationTooltipCache.get(citation);
  if (cached && cached.labels === labels) return cached.value;
  const resolution = resolveCitation(citation);
  let value: string;
  if (resolution.entries.length > 1) {
    value = resolution.entries
      .map((entry) => formatCitationEntryLabel(entry.target, entry.source))
      .join("\n");
  } else {
    const entry = resolution.entries[0];
    const label = citationLabel(page, citation);
    const rawQuote = (entry?.source ? sourceQuote(entry.source) : "")
      || entry?.target.quote?.trim()
      || citation.quote?.trim()
      || "";
    value = label;
    if (rawQuote) {
      const compact = compactQuoteText(rawQuote);
      const clipped = compact.length > 220 ? `${compact.slice(0, 219).trimEnd()}…` : compact;
      value = `“${clipped}”\n${label}`;
    }
  }
  citationTooltipCache.set(citation, { labels, value });
  return value;
}

function validSourceRect(rect: AgentSourceDocumentPart["rect"]): AgentSourceDocumentPart["rect"] | undefined {
  if (!rect) return undefined;
  if (![rect.x, rect.y, rect.width, rect.height].every(Number.isFinite)) return undefined;
  if (rect.width < 0 || rect.height < 0) return undefined;
  return { x: rect.x, y: rect.y, width: rect.width, height: rect.height };
}

function isCitationSource(part: AgentSourceDocumentPart): boolean {
  return part.kind === "citation" || part.sourceId.startsWith("citation:");
}

function canFocusSource(part: AgentSourceDocumentPart): boolean {
  return part.pageIndex !== undefined && !isCitationSource(part);
}

function sourceTitle(part: AgentSourceDocumentPart): string {
  const title = part.title?.trim();
  if (title) return title;
  if (part.pageIndex !== undefined) return formatSourcePage(part.pageIndex);
  return part.sourceId;
}

function sourceBadgeLabel(part: AgentSourceDocumentPart): string {
  const labels = resolvedLabels.value;
  switch (part.kind) {
    case "page":
      return labels.sourceKindPage;
    case "passage":
      return labels.sourceKindPassage;
    case "figure":
      return labels.sourceKindFigure;
    case "snapshot":
      return labels.sourceKindSnapshot;
    case "citation":
      return labels.sourceKindCitation;
    default:
      return labels.sourceLabel;
  }
}

function sourceFigureNumber(part: AgentSourceDocumentPart): string | undefined {
  for (const text of [part.title ?? "", part.quote ?? ""]) {
    const match = /(?:figure|fig\.?|图)\s*#?([A-Za-z]?\d+(?:\.\d+)?[A-Za-z]?)/i.exec(text);
    if (match?.[1]) return match[1].toLowerCase();
  }
  const idMatch = /#fig-([^#]+)/i.exec(part.sourceId);
  if (idMatch?.[1]) return idMatch[1].trim().toLowerCase();
  return undefined;
}

function sourceJumpLabel(part: AgentSourceDocumentPart): string {
  const labels = resolvedLabels.value;
  const page = (part.pageIndex ?? 0) + 1;
  if (part.kind === "figure") {
    const figure = sourceFigureNumber(part);
    return formatAgentUiLabel(labels.sourceJumpFigure, figure ? { page, figure } : { page });
  }
  if (part.kind === "passage") {
    return formatAgentUiLabel(labels.sourceJumpPassage, { page });
  }
  return formatAgentUiLabel(labels.sourceJump, { page });
}

function sourceQuote(part: AgentSourceDocumentPart): string {
  return part.quote?.trim() ?? "";
}

function sourceScore(part: AgentSourceDocumentPart): number {
  return (validSourceRect(part.rect) ? 4 : 0)
    + (sourceQuote(part) ? 2 : 0)
    + (part.kind === "passage" || part.kind === "figure" || part.kind === "snapshot" ? 1 : 0);
}

function normalizeQuoteText(value: string): string {
  return value
    .toLowerCase()
    .replace(/[“”"'‘’「」『』]/g, "")
    .replace(/[.,;:!?()[\]{}]/g, "")
    .replace(/\s+/g, " ")
    .trim();
}

function cachedNormalizeQuoteText(value: string): string {
  if (!value) return "";
  return cachedString(normalizedQuoteCache, value, () => normalizeQuoteText(value));
}

interface SourceIndex {
  sources: AgentSourceDocumentPart[];
  byPage: Map<number, AgentSourceDocumentPart[]>;
  figures: Array<{ part: AgentSourceDocumentPart; figure: string }>;
  quotes: Map<AgentSourceDocumentPart, string>;
  scores: Map<AgentSourceDocumentPart, number>;
}

function createSourceIndex(sources: AgentSourceDocumentPart[]): SourceIndex {
  const byPage = new Map<number, AgentSourceDocumentPart[]>();
  const figures: Array<{ part: AgentSourceDocumentPart; figure: string }> = [];
  const quotes = new Map<AgentSourceDocumentPart, string>();
  const scores = new Map<AgentSourceDocumentPart, number>();
  for (const part of sources) {
    if (part.pageIndex !== undefined) {
      const onPage = byPage.get(part.pageIndex);
      if (onPage) onPage.push(part);
      else byPage.set(part.pageIndex, [part]);
    }
    const figure = sourceFigureNumber(part);
    if (figure) figures.push({ part, figure });
    const quote = cachedNormalizeQuoteText(sourceQuote(part));
    if (quote) quotes.set(part, quote);
    scores.set(part, sourceScore(part));
  }
  return { sources, byPage, figures, quotes, scores };
}

let sourceIndexSources: AgentSourceDocumentPart[] = [];
let sourceIndexValue: SourceIndex = createSourceIndex([]);

const sourceIndex = computed<SourceIndex>(() => {
  const sources: AgentSourceDocumentPart[] = [];
  for (const part of props.message.parts) {
    if (
      part.type === "source-document"
      && part.pageIndex !== undefined
      && !isCitationSource(part)
    ) {
      sources.push(part);
    }
  }
  if (
    sourceIndexSources.length === sources.length
    && sources.every((part, index) => part === sourceIndexSources[index])
  ) {
    return sourceIndexValue;
  }
  sourceIndexSources = sources;
  sourceIndexValue = createSourceIndex(sources);
  return sourceIndexValue;
});

function syncCitationSourceCache(): SourceIndex {
  const index = sourceIndex.value;
  if (citationCacheIndex !== index) {
    citationCacheIndex = index;
    citationLabelCache = new WeakMap();
    citationResolutionCache = new WeakMap();
    citationTooltipCache = new WeakMap();
  }
  return index;
}

function resolveSourceForCitation(
  citation: MarkdownCitationTarget,
  index: SourceIndex,
): AgentSourceDocumentPart | undefined {
  const candidates = index.sources;
  const hasPage = Number.isFinite(citation.page) && (citation.page ?? 0) >= 1;
  const pageIndex = hasPage ? Math.floor(citation.page as number) - 1 : undefined;
  const exact = pageIndex === undefined ? [] : index.byPage.get(pageIndex) ?? [];
  const inRange = pageIndex !== undefined
    && exact.length === 0
    && citation.pageEnd !== undefined
    && citation.pageEnd > pageIndex
    ? candidates.filter((part) => (
      part.pageIndex !== undefined
      && part.pageIndex >= pageIndex
      && part.pageIndex < citation.pageEnd!
    ))
    : [];
  const pagePool = exact.length ? exact : inRange;
  const bestOf = (pool: AgentSourceDocumentPart[]): AgentSourceDocumentPart | undefined => {
    let best: AgentSourceDocumentPart | undefined;
    let bestScore = -Infinity;
    for (const part of pool) {
      const score = index.scores.get(part) ?? 0;
      if (score > bestScore) {
        best = part;
        bestScore = score;
      }
    }
    return best;
  };

  if (citation.kind === "figure") {
    const figure = citation.figure?.trim().toLowerCase();
    if (figure) {
      const figureMatches = index.figures
        .filter((entry) => entry.figure === figure)
        .map((entry) => entry.part);
      if (pagePool.length) {
        const onPage = figureMatches.filter((part) => pagePool.includes(part));
        if (onPage.length) return bestOf(onPage);
        const figuresOnPage = pagePool.filter((part) => part.kind === "figure");
        if (figuresOnPage.length) return bestOf(figuresOnPage);
      }
      if (figureMatches.length) return bestOf(figureMatches);
      if (!pagePool.length) {
        const figureCandidates = candidates.filter((part) => part.kind === "figure");
        if (figureCandidates.length === 1) return figureCandidates[0];
      }
    }
    const figuresOnPage = pagePool.filter((part) => part.kind === "figure");
    return figuresOnPage.length ? bestOf(figuresOnPage) : undefined;
  }

  if (citation.kind === "passage" && citation.quote) {
    const targetQuote = cachedNormalizeQuoteText(citation.quote);
    const quoteMatches = (part: AgentSourceDocumentPart): boolean => {
      const candidate = index.quotes.get(part);
      if (!candidate || !targetQuote) return false;
      if (candidate === targetQuote || candidate.includes(targetQuote) || targetQuote.includes(candidate)) {
        return true;
      }
      const shorter = candidate.length <= targetQuote.length ? candidate : targetQuote;
      const longer = candidate.length <= targetQuote.length ? targetQuote : candidate;
      const probe = shorter.slice(0, Math.min(60, shorter.length));
      return probe.length >= 12 && longer.includes(probe);
    };
    if (pagePool.length) {
      const matching = pagePool.filter(quoteMatches);
      const matchingPassages = matching.filter((part) => part.kind === "passage");
      if (matchingPassages.length) return bestOf(matchingPassages);
      if (matching.length) return bestOf(matching);
      return undefined;
    }
    const matching = candidates.filter(quoteMatches);
    if (matching.length) {
      const matchingPassages = matching.filter((part) => part.kind === "passage");
      return bestOf(matchingPassages.length ? matchingPassages : matching);
    }
    return undefined;
  }

  return pagePool.length ? bestOf(pagePool) : undefined;
}

function focusTargetKey(target: AgentSourceFocusTarget): string {
  if (target.rect) {
    return [
      target.pageIndex,
      target.rect.x,
      target.rect.y,
      target.rect.width,
      target.rect.height,
    ].join("|");
  }
  return [
    target.pageIndex,
    target.kind ?? "",
    target.figure ?? "",
    target.quote?.replace(/\s+/g, " ").trim().toLowerCase() ?? "",
  ].join("|");
}

function buildCitationFocusTarget(
  target: MarkdownCitationTarget,
  source?: AgentSourceDocumentPart,
): AgentSourceFocusTarget | null {
  const pageNumber = validCitationPage(target, source);
  if (pageNumber === undefined || pageNumber < 1) return null;
  const payload: AgentSourceFocusTarget = {
    pageIndex: source?.pageIndex !== undefined
      ? Math.max(0, Math.floor(source.pageIndex))
      : Math.floor(pageNumber) - 1,
  };
  const rect = validSourceRect(source?.rect);
  if (rect) payload.rect = rect;
  const quote = (source ? sourceQuote(source) : "") || target.quote?.trim();
  if (quote) payload.quote = quote;
  const kind = source?.kind ?? target.kind ?? "page";
  if (kind) payload.kind = kind;
  if (target.kind === "figure") {
    const figure = target.figure ?? (source ? sourceFigureNumber(source) : undefined);
    if (figure) payload.figure = figure;
  }
  return payload;
}

function resolveCitation(citation: MarkdownCitationNode): CitationResolution {
  const index = syncCitationSourceCache();
  const cached = citationResolutionCache.get(citation);
  if (cached) return cached;
  const rawTargets = citation.targets?.length ? citation.targets : [citation];
  const entries: CitationFocusEntry[] = [];
  const targets: AgentSourceFocusTarget[] = [];
  const seen = new Set<string>();
  for (const target of rawTargets) {
    const source = resolveSourceForCitation(target, index);
    const payload = buildCitationFocusTarget(target, source);
    if (!payload) continue;
    const key = focusTargetKey(payload);
    if (seen.has(key)) continue;
    seen.add(key);
    entries.push({ target, source, payload });
    targets.push(payload);
  }
  const resolution = { entries, targets };
  citationResolutionCache.set(citation, resolution);
  return resolution;
}

function focusSource(part: AgentSourceDocumentPart): void {
  if (!canFocusSource(part) || part.pageIndex === undefined) return;
  const payload: AgentSourceFocusPayload = {
    sourceId: part.sourceId,
    pageIndex: part.pageIndex,
  };
  const rect = validSourceRect(part.rect);
  if (rect) payload.rect = rect;
  const quote = sourceQuote(part);
  if (quote) payload.quote = quote;
  if (part.kind) payload.kind = part.kind;
  if (part.kind === "figure") {
    const figure = sourceFigureNumber(part);
    if (figure) payload.figure = figure;
  }
  if (isHttpUrl(part.url)) payload.url = part.url;
  emit("focus-source", payload);
}

function forwardFocusSource(payload: AgentSourceFocusPayload): void {
  emit("focus-source", payload);
}

function forwardCitation(citation: MarkdownCitationNode): void {
  const resolution = resolveCitation(citation);
  const primary = resolution.entries[0];
  if (!primary) return;
  const payload: AgentSourceFocusPayload = { ...primary.payload };
  if (primary.source) {
    payload.sourceId = primary.source.sourceId;
    if (isHttpUrl(primary.source.url)) payload.url = primary.source.url;
  }
  if (resolution.targets.length > 1) {
    payload.targets = resolution.targets.map((target) => ({ ...target }));
  }
  emit("focus-source", payload);
}

function partKey(part: AgentMessagePart, index: number): string {
  switch (part.type) {
    case "text":
      return `text-${part.id ?? index}`;
    case "reasoning":
      return `reasoning-${part.id ?? index}`;
    case "file":
      return `file-${part.artifactId ?? part.filename ?? index}`;
    case "source-document":
      return `source-${part.sourceId}`;
    case "dynamic-tool":
      return `tool-${part.toolCallId}`;
    case "step-start":
      return `step-${index}`;
  }
}

function reasoningDisplay(part: Extract<AgentMessagePart, { type: "reasoning" }>): string {
  return reasoningText(part.text);
}

function reasoningPreviewText(part: Extract<AgentMessagePart, { type: "reasoning" }>): string {
  return reasoningPreview(part.text, part.state === "streaming");
}

function rendererFor(part: AgentDynamicToolPart) {
  return props.toolRenderers?.[part.toolName];
}

function toolTitle(part: AgentDynamicToolPart): string | undefined {
  return props.toolTitles?.[part.toolName];
}

function isActionPayload(value: unknown): value is AgentToolActionPayload {
  const record = asRecord(value);
  return Boolean(record && asRecord(record.part) && asString(record.toolCallId));
}

function isHighlightPayload(value: unknown): value is AgentHighlightActionPayload {
  const record = asRecord(value);
  return Boolean(record && asString(record.annotationId) && isActionPayload(value));
}

function normalizeActionPayload(part: AgentDynamicToolPart, payload?: unknown): AgentToolActionPayload {
  if (isActionPayload(payload)) return payload;
  const normalized: AgentToolActionPayload = {
    part,
    toolCallId: part.toolCallId,
  };
  if (part.approval?.id) normalized.approvalId = part.approval.id;
  return normalized;
}

function pendingAnnotationId(part: AgentDynamicToolPart): string | undefined {
  if (part.toolName !== "highlight_passage") return undefined;
  const output = asRecord(part.output);
  if (!output) return undefined;
  const annotation = asRecord(output.annotation);
  return asString(output.annotationId) ?? (annotation ? asString(annotation.id) : undefined);
}

function normalizeHighlightPayload(part: AgentDynamicToolPart, payload?: unknown): AgentHighlightActionPayload {
  if (isHighlightPayload(payload)) return payload;
  return {
    ...normalizeActionPayload(part, payload),
    annotationId: pendingAnnotationId(part) ?? "",
  };
}

function forwardApprove(part: AgentDynamicToolPart, payload?: unknown): void {
  emit("approve", normalizeActionPayload(part, payload));
}

function forwardReject(part: AgentDynamicToolPart, payload?: unknown): void {
  emit("reject", normalizeActionPayload(part, payload));
}

function forwardKeep(part: AgentDynamicToolPart, payload?: unknown): void {
  emit("keep", normalizeHighlightPayload(part, payload));
}

function forwardDiscard(part: AgentDynamicToolPart, payload?: unknown): void {
  emit("discard", normalizeHighlightPayload(part, payload));
}

interface ToolSlotHandlers {
  approve: (payload?: unknown) => void;
  reject: (payload?: unknown) => void;
  keep: (payload?: unknown) => void;
  discard: (payload?: unknown) => void;
  focusSource: (payload: AgentSourceFocusPayload) => void;
}

function toolSlotHandlers(part: AgentDynamicToolPart): ToolSlotHandlers {
  return {
    approve: (payload?: unknown) => forwardApprove(part, payload),
    reject: (payload?: unknown) => forwardReject(part, payload),
    keep: (payload?: unknown) => forwardKeep(part, payload),
    discard: (payload?: unknown) => forwardDiscard(part, payload),
    focusSource: (payload) => forwardFocusSource(payload),
  };
}
</script>

<template>
  <article
    class="agent-message"
    :class="`is-${message.role}`"
    :data-message-id="message.id"
  >
    <header class="agent-message__header">
      <span class="agent-message__role">{{ roleLabel }}</span>
    </header>

    <div class="agent-message__parts">
      <template v-for="(part, index) in message.parts" :key="partKey(part, index)">
        <button
          v-if="showProcessToggle(index)"
          type="button"
          class="agent-message__process-toggle"
          :class="{ 'is-open': processOpen }"
          :aria-expanded="processOpen ? 'true' : 'false'"
          :aria-label="processToggleActionLabel"
          :title="processToggleActionLabel"
          @click="toggleProcess"
        >
          <span class="agent-message__process-toggle-label">{{ processToggleLabel }}</span>
          <svg viewBox="0 0 16 16" aria-hidden="true">
            <path d="M6 3.5 10.5 8 6 12.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </button>

        <template v-if="sectionGroupAt(index)">
          <div
            v-show="!isPartHidden(index)"
            class="agent-message__tool-part agent-message__section-group"
          >
            <button
              type="button"
              class="agent-message__section-toggle"
              :class="{
                'is-open': sectionGroupIsOpenAt(index),
                'is-reading': sectionGroupIsActiveAt(index),
              }"
              :aria-expanded="sectionGroupIsOpenAt(index) ? 'true' : 'false'"
              :aria-label="sectionGroupActionLabelAt(index)"
              :title="sectionGroupActionLabelAt(index)"
              @click="toggleSectionGroupAt(index)"
            >
              <svg class="agent-message__section-chevron" viewBox="0 0 16 16" aria-hidden="true">
                <path d="M6 3.5 10.5 8 6 12.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
              </svg>
              <span class="agent-message__section-title">{{ sectionGroupTitleAt(index) }}</span>
              <span
                v-if="sectionGroupMetaAt(index)"
                class="agent-message__section-meta"
              >{{ sectionGroupMetaAt(index) }}</span>
            </button>
            <div
              v-if="sectionGroupIsOpenAt(index)"
              class="agent-message__section-parts"
            >
              <div
                v-for="(child, childIndex) in sectionGroupPartsAt(index)"
                :key="child.toolCallId || childIndex"
                class="agent-message__tool-part"
              >
                <slot
                  v-if="$slots.tool"
                  name="tool"
                  :part="child"
                  :message="message"
                  :labels="resolvedLabels"
                  v-bind="toolSlotHandlers(child)"
                />
                <component
                  :is="rendererFor(child)"
                  v-else-if="rendererFor(child)"
                  :part="child"
                  :message="message"
                  :labels="resolvedLabels"
                  :tool-title="toolTitle(child) ?? formatAgentToolName(child.toolName)"
                  @approve="forwardApprove(child, $event)"
                  @reject="forwardReject(child, $event)"
                  @keep="forwardKeep(child, $event)"
                  @discard="forwardDiscard(child, $event)"
                  @focus-source="forwardFocusSource"
                />
                <AgentToolPart
                  v-else
                  :part="child"
                  :labels="resolvedLabels"
                  :title="toolTitle(child)"
                  @approve="forwardApprove(child, $event)"
                  @reject="forwardReject(child, $event)"
                  @keep="forwardKeep(child, $event)"
                  @discard="forwardDiscard(child, $event)"
                  @focus-source="forwardFocusSource"
                />
              </div>
            </div>
          </div>
        </template>

        <template v-else-if="!isGroupedSectionPart(index)">
        <div
          v-if="part.type === 'text'"
          v-show="!isPartHidden(index)"
          class="agent-message__text"
          :class="{ 'is-streaming': part.state === 'streaming', 'is-markdown': message.role === 'assistant' }"
        >
          <AgentMarkdown
            v-if="message.role === 'assistant'"
            :source="part.text"
            :citation-label="citationLabel"
            :citation-tooltip="citationTooltip"
            :svg-preview-label="resolvedLabels.svgPreview"
            :svg-source-label="resolvedLabels.svgSource"
            :svg-fullscreen-label="resolvedLabels.svgFullscreen"
            :html-preview-label="resolvedLabels.htmlPreview"
            :html-source-label="resolvedLabels.htmlSource"
            :html-fullscreen-label="resolvedLabels.htmlFullscreen"
            :html-fullscreen-close-label="resolvedLabels.htmlFullscreenClose"
            :artifact-fit-height-label="resolvedLabels.artifactFitHeight"
            :artifact-restore-height-label="resolvedLabels.artifactRestoreHeight"
            :artifact-resize-height-label="resolvedLabels.artifactResizeHeight"
            :block-collapse-label="resolvedLabels.blockCollapse"
            :block-expand-label="resolvedLabels.blockExpand"
            :copy-label="resolvedLabels.copy"
            :copied-label="resolvedLabels.copied"
            :copy-failed-label="resolvedLabels.copyFailed"
            :download-svg-label="resolvedLabels.downloadSvg"
            :download-html-label="resolvedLabels.downloadHtml"
            :image-zoom-label="resolvedLabels.imageZoom"
            :svg-generating-label="resolvedLabels.svgGenerating"
            :html-generating-label="resolvedLabels.htmlGenerating"
            :save-artifact="saveArtifact"
            :streaming="part.state === 'streaming'"
            @focus-citation="forwardCitation"
            @zoom-image="openImage"
          />
          <span v-else class="agent-message__plain">{{ part.text }}</span>
        </div>

        <details
          v-else-if="part.type === 'reasoning' && reasoningDisplay(part)"
          v-show="!isPartHidden(index)"
          class="agent-reasoning"
          :class="{ 'is-streaming': part.state === 'streaming' }"
        >
          <summary class="agent-reasoning__summary">
            <svg class="agent-reasoning__chevron" viewBox="0 0 16 16" aria-hidden="true">
              <path d="M6 3.5 10.5 8 6 12.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
            <span class="agent-reasoning__title">
              {{ part.state === "streaming" ? resolvedLabels.reasoningStreamingTitle : resolvedLabels.reasoningTitle }}
            </span>
            <template v-if="reasoningPreviewText(part)">
              <span class="agent-reasoning__separator" aria-hidden="true" />
              <span
                class="agent-reasoning__preview"
                :class="{ 'is-streaming': part.state === 'streaming' }"
              >
                <span class="agent-reasoning__preview-text">{{ reasoningPreviewText(part) }}</span>
              </span>
            </template>
          </summary>
          <div class="agent-reasoning__body">
            <AgentMarkdown
              :source="reasoningDisplay(part)"
              :citations="false"
              :svg-preview-label="resolvedLabels.svgPreview"
              :svg-source-label="resolvedLabels.svgSource"
              :svg-fullscreen-label="resolvedLabels.svgFullscreen"
              :html-preview-label="resolvedLabels.htmlPreview"
              :html-source-label="resolvedLabels.htmlSource"
              :html-fullscreen-label="resolvedLabels.htmlFullscreen"
              :html-fullscreen-close-label="resolvedLabels.htmlFullscreenClose"
              :artifact-fit-height-label="resolvedLabels.artifactFitHeight"
              :artifact-restore-height-label="resolvedLabels.artifactRestoreHeight"
              :artifact-resize-height-label="resolvedLabels.artifactResizeHeight"
              :block-collapse-label="resolvedLabels.blockCollapse"
              :block-expand-label="resolvedLabels.blockExpand"
              :copy-label="resolvedLabels.copy"
              :copied-label="resolvedLabels.copied"
              :copy-failed-label="resolvedLabels.copyFailed"
              :download-svg-label="resolvedLabels.downloadSvg"
              :download-html-label="resolvedLabels.downloadHtml"
              :image-zoom-label="resolvedLabels.imageZoom"
              :svg-generating-label="resolvedLabels.svgGenerating"
              :html-generating-label="resolvedLabels.htmlGenerating"
              :save-artifact="saveArtifact"
              compact
              @zoom-image="openImage"
            />
          </div>
        </details>

        <div
          v-else-if="part.type === 'file'"
          v-show="!isPartHidden(index)"
          class="agent-message__card agent-message__file"
        >
          <button
            v-if="filePreviewSrc(part)"
            type="button"
            class="agent-message__preview-button"
            :aria-label="resolvedLabels.imageZoom"
            :data-tooltip="resolvedLabels.imageZoom"
            @click.stop="openFilePreview(part)"
          >
            <img
              :src="filePreviewSrc(part)"
              :alt="part.filename ?? resolvedLabels.fileLabel"
              class="agent-message__preview"
              :class="{ 'is-svg': isSvgMediaType(part.mediaType) }"
              referrerpolicy="no-referrer"
            >
          </button>
          <div class="agent-message__card-body">
            <a
              v-if="isHttpUrl(part.url)"
              class="agent-message__card-title"
              :href="part.url"
              target="_blank"
              rel="noopener noreferrer"
            >{{ part.filename ?? resolvedLabels.fileLabel }}</a>
            <span v-else class="agent-message__card-title">{{ part.filename ?? resolvedLabels.fileLabel }}</span>
            <span class="agent-message__card-meta">
              {{ part.mediaType }}<template v-if="part.artifactId"> · {{ part.artifactId }}</template>
            </span>
          </div>
        </div>

        <div
          v-else-if="part.type === 'source-document'"
          v-show="!isPartHidden(index)"
          class="agent-message__card agent-message__source"
          :class="{
            'is-clickable': canFocusSource(part),
            'is-citation': isCitationSource(part),
            [`is-kind-${part.kind}`]: Boolean(part.kind),
          }"
        >
          <button
            v-if="canFocusSource(part)"
            type="button"
            class="agent-message__source-main"
            :aria-label="sourceJumpLabel(part)"
            :title="sourceJumpLabel(part)"
            @click="focusSource(part)"
          >
            <span class="agent-message__source-badge">{{ sourceBadgeLabel(part) }}</span>
            <span class="agent-message__source-copy">
              <span class="agent-message__card-title">{{ sourceTitle(part) }}</span>
              <span v-if="part.pageIndex !== undefined || part.mediaType" class="agent-message__card-meta">
                <template v-if="part.pageIndex !== undefined">{{ formatSourcePage(part.pageIndex) }}</template>
                <template v-if="part.pageIndex !== undefined && part.mediaType"> · </template>
                <template v-if="part.mediaType">{{ part.mediaType }}</template>
              </span>
              <span v-if="sourceQuote(part)" class="agent-message__source-quote">{{ sourceQuote(part) }}</span>
            </span>
            <span class="agent-message__source-jump" aria-hidden="true">
              <svg viewBox="0 0 16 16" aria-hidden="true">
                <path d="M4 12 12 4M6.5 4H12v5.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
              </svg>
            </span>
          </button>
          <div v-else class="agent-message__source-main is-static">
            <span class="agent-message__source-badge">{{ sourceBadgeLabel(part) }}</span>
            <span class="agent-message__source-copy">
              <a
                v-if="isHttpUrl(part.url)"
                class="agent-message__card-title"
                :href="part.url"
                target="_blank"
                rel="noopener noreferrer"
              >{{ sourceTitle(part) }}</a>
              <span v-else class="agent-message__card-title">{{ sourceTitle(part) }}</span>
              <span v-if="part.pageIndex !== undefined || part.mediaType" class="agent-message__card-meta">
                <template v-if="part.pageIndex !== undefined">{{ formatSourcePage(part.pageIndex) }}</template>
                <template v-if="part.pageIndex !== undefined && part.mediaType"> · </template>
                <template v-if="part.mediaType">{{ part.mediaType }}</template>
              </span>
              <span v-if="sourceQuote(part)" class="agent-message__source-quote">{{ sourceQuote(part) }}</span>
            </span>
          </div>
          <a
            v-if="canFocusSource(part) && isHttpUrl(part.url)"
            class="agent-message__source-external"
            :href="part.url"
            target="_blank"
            rel="noopener noreferrer"
            :aria-label="resolvedLabels.sourceOpenExternal"
            :title="resolvedLabels.sourceOpenExternal"
          >
            <svg viewBox="0 0 16 16" aria-hidden="true">
              <path d="M6.5 3.5H12.5V9.5M12 4 5.2 10.8" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
              <path d="M8 4H4.2A1.2 1.2 0 0 0 3 5.2v6.6A1.2 1.2 0 0 0 4.2 13h6.6a1.2 1.2 0 0 0 1.2-1.2V8" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
            </svg>
          </a>
        </div>

        <div
          v-else-if="isToolPart(part)"
          v-show="!isPartHidden(index)"
          class="agent-message__tool-part"
        >
          <slot
            v-if="$slots.tool"
            name="tool"
            :part="part"
            :message="message"
            :labels="resolvedLabels"
            v-bind="toolSlotHandlers(part)"
          />
          <component
            :is="rendererFor(part)"
            v-else-if="rendererFor(part)"
            :part="part"
            :message="message"
            :labels="resolvedLabels"
            :tool-title="toolTitle(part) ?? formatAgentToolName(part.toolName)"
            @approve="forwardApprove(part, $event)"
            @reject="forwardReject(part, $event)"
            @keep="forwardKeep(part, $event)"
            @discard="forwardDiscard(part, $event)"
            @focus-source="forwardFocusSource"
          />
          <AgentToolPart
            v-else
            :part="part"
            :labels="resolvedLabels"
            :title="toolTitle(part)"
            @approve="forwardApprove(part, $event)"
            @reject="forwardReject(part, $event)"
            @keep="forwardKeep(part, $event)"
            @discard="forwardDiscard(part, $event)"
            @focus-source="forwardFocusSource"
          />
        </div>

        <div
          v-else-if="part.type === 'step-start'"
          v-show="!isPartHidden(index)"
          class="agent-message__step"
          aria-hidden="true"
        />
        </template>
      </template>
    </div>

    <section
      v-if="followUpQuestions.length > 0"
      class="agent-message__follow-ups"
      :aria-label="resolvedLabels.followUpTitle"
      aria-live="polite"
    >
      <div class="agent-message__follow-ups-head">
        <span class="agent-message__follow-ups-title">
          <svg viewBox="0 0 16 16" fill="none" aria-hidden="true">
            <path d="M8 1.8 9.5 6l4.2 1.5-4.2 1.5L8 13.2 6.5 9 2.3 7.5 6.5 6 8 1.8Z" fill="currentColor" />
          </svg>
          {{ resolvedLabels.followUpTitle }}
        </span>
        <span class="agent-message__follow-ups-hint">
          {{ resolvedLabels.followUpHint }}
        </span>
      </div>
      <div class="agent-message__follow-up-list">
        <button
          v-for="(question, index) in followUpQuestions"
          :key="question"
          type="button"
          class="agent-message__follow-up"
          @click="emit('select-follow-up', question)"
        >
          <span class="agent-message__follow-up-index" aria-hidden="true">{{ index + 1 }}</span>
          <span class="agent-message__follow-up-text">{{ question }}</span>
          <svg
            class="agent-message__follow-up-arrow"
            viewBox="0 0 16 16"
            fill="none"
            aria-hidden="true"
          >
            <path d="M3.5 8h9m-3.5-3.5L12.5 8 9 11.5" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </button>
      </div>
    </section>

    <p v-if="messageError" class="agent-message__error" role="alert">{{ messageError }}</p>

    <footer v-if="hasMessageFooter" class="agent-message__footer">
      <time
        v-if="messageClock"
        class="agent-message__time"
        :datetime="message.createdAt"
      >{{ messageClock }}</time>
      <span v-if="messageDuration" class="agent-message__duration">{{ messageDuration }}</span>
      <AgentUsagePanel
        v-if="messageUsage"
        :usage="messageUsage.usage"
        :labels="resolvedLabels"
        :model="messageUsage.model"
      />
      <div v-if="canCopyMessage" class="agent-message__actions">
        <button
          type="button"
          class="agent-message__copy"
          :class="{
            'is-copied': copyStatus === 'copied',
            'is-failed': copyStatus === 'failed',
          }"
          :aria-label="copyActionLabel"
          :data-tooltip="copyActionLabel"
          :data-copy-status="copyStatus"
          @click="copyMessageText"
        >
          <svg v-if="copyStatus === 'copied'" viewBox="0 0 16 16" aria-hidden="true">
            <path d="m3.25 8.5 3.1 3.1 6.4-6.9" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
          <svg v-else viewBox="0 0 16 16" aria-hidden="true">
            <rect x="5.25" y="5.25" width="7.5" height="8.5" rx="1.6" fill="none" stroke="currentColor" stroke-width="1.4" />
            <path d="M10.75 5.25V4a1.5 1.5 0 0 0-1.5-1.5h-5A1.5 1.5 0 0 0 2.75 4v5.5A1.5 1.5 0 0 0 4.25 11h1" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
          </svg>
        </button>
      </div>
    </footer>
  </article>

  <Teleport to="body">
    <Transition name="agent-image-lightbox">
      <div
        v-if="zoomedImage"
        class="agent-image-lightbox"
        role="dialog"
        aria-modal="true"
        :aria-label="zoomedImage.alt || resolvedLabels.imageZoom"
        @wheel="onImageLightboxWheel"
      >
        <button
          type="button"
          class="agent-image-lightbox__scrim"
          tabindex="-1"
          :aria-label="resolvedLabels.imageZoomClose"
          @click="closeImage"
        />
        <figure class="agent-image-lightbox__frame" @click="closeImage">
          <button
            ref="zoomedImageClose"
            type="button"
            class="agent-image-lightbox__close"
            :aria-label="resolvedLabels.imageZoomClose"
            :title="resolvedLabels.imageZoomClose"
            @click.stop="closeImage"
          >
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M18 6 6 18M6 6l12 12" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
            </svg>
          </button>
          <div ref="zoomedImageStage" class="agent-image-lightbox__stage">
            <img
              ref="zoomedImageElement"
              :src="zoomedImage.src"
              :alt="zoomedImage.alt"
              class="agent-image-lightbox__image"
              :style="zoomedImageStyle"
              :data-pan="imagePannable ? (imagePanning ? 'active' : 'available') : 'none'"
              draggable="false"
              @load="onZoomedImageLoad"
              @pointerdown.stop="onZoomedImagePointerDown"
              @dragstart.prevent
              @click.stop
            >
          </div>
          <figcaption v-if="zoomedImage.alt" class="agent-image-lightbox__caption">{{ zoomedImage.alt }}</figcaption>
          <div
            class="agent-image-lightbox__controls"
            role="group"
            :aria-label="resolvedLabels.imageZoom"
            @click.stop
          >
            <button
              type="button"
              class="agent-image-lightbox__zoom-button"
              :aria-label="resolvedLabels.imageZoomOut"
              :title="resolvedLabels.imageZoomOut"
              :disabled="imageScale <= IMAGE_SCALE_MIN"
              @click="adjustImageScale(-IMAGE_SCALE_STEP)"
            >
              <svg viewBox="0 0 16 16" aria-hidden="true">
                <path d="M4 8h8" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
              </svg>
            </button>
            <button
              type="button"
              class="agent-image-lightbox__zoom-value"
              :aria-label="resolvedLabels.imageZoomReset"
              :title="resolvedLabels.imageZoomReset"
              @click="resetImageScale"
            >
              <span aria-live="polite">{{ imageZoomPercent }}</span>
            </button>
            <button
              type="button"
              class="agent-image-lightbox__zoom-button"
              :aria-label="resolvedLabels.imageZoomIn"
              :title="resolvedLabels.imageZoomIn"
              :disabled="imageScale >= IMAGE_SCALE_MAX"
              @click="adjustImageScale(IMAGE_SCALE_STEP)"
            >
              <svg viewBox="0 0 16 16" aria-hidden="true">
                <path d="M8 4v8M4 8h8" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
              </svg>
            </button>
          </div>
        </figure>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
.agent-message {
  position: relative;
  display: flex;
  flex-direction: column;
  min-width: 0;
  content-visibility: auto;
  contain-intrinsic-size: auto 120px;
  color: var(--agent-text, #1c2430);
  font-family: var(--agent-font, inherit);
  animation: agent-message-enter 280ms cubic-bezier(0.22, 1, 0.36, 1) both;
}

.agent-message.is-user {
  align-items: flex-end;
}

.agent-message__header {
  position: absolute;
  width: 1px;
  height: 1px;
  margin: -1px;
  padding: 0;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
  border: 0;
}

.agent-message__role {
  font-size: 0;
}

.agent-message__parts {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
  max-width: 100%;
}

.agent-message.is-assistant .agent-message__parts {
  width: 100%;
}

.agent-message.is-user .agent-message__parts {
  align-items: flex-end;
  max-width: min(calc(var(--agent-column-width, 100%) * 0.702), 82%);
  padding: 10px 16px;
  border-radius: 20px;
  background: var(--agent-user-bg, color-mix(in srgb, var(--blue, #2563eb) 12%, var(--paper, #ffffff)));
  color: var(--agent-text, #1c2430);
  animation: agent-user-bubble-enter 260ms cubic-bezier(0.22, 1, 0.36, 1) both;
}

.agent-message__parts > .agent-message__text {
  margin: 8px 0;
}

.agent-message__parts > :first-child {
  margin-top: 0;
}

.agent-message__parts > :last-child {
  margin-bottom: 0;
}

.agent-message__process-toggle {
  display: flex;
  align-items: center;
  gap: 6px;
  box-sizing: border-box;
  width: 100%;
  min-width: 0;
  height: 32px;
  margin: 0;
  padding: 0 0 8px;
  border: 0;
  border-bottom: 1px solid var(--agent-border, #dfe3ea);
  background: transparent;
  color: var(--agent-muted, #657083);
  font: inherit;
  font-size: 13px;
  font-weight: 500;
  line-height: 24px;
  text-align: left;
  cursor: pointer;
  user-select: none;
  transition: color 140ms ease;
}

.agent-message__process-toggle:hover,
.agent-message__process-toggle:focus-visible {
  color: var(--agent-text, #1c2430);
}

.agent-message__process-toggle:focus-visible {
  outline: none;
  border-bottom-color: color-mix(in srgb, var(--agent-accent, #2563eb) 58%, transparent);
}

.agent-message__process-toggle-label {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent-message__process-toggle svg {
  width: 14px;
  height: 14px;
  flex: none;
  transition: transform 160ms cubic-bezier(0.22, 1, 0.36, 1);
}

.agent-message__process-toggle.is-open svg {
  transform: rotate(90deg);
}

.agent-message__tool-part {
  min-width: 0;
}

.agent-message__section-group {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.agent-message__section-toggle {
  display: flex;
  align-items: center;
  gap: 8px;
  box-sizing: border-box;
  width: 100%;
  min-width: 0;
  min-height: 34px;
  padding: 6px 10px;
  border: 1px solid var(--agent-border, #dfe3ea);
  border-radius: 10px;
  background: var(--agent-surface, #f7f8fa);
  color: var(--agent-text, #1c2430);
  font: inherit;
  font-size: 13px;
  font-weight: 500;
  line-height: 20px;
  text-align: left;
  cursor: pointer;
  transition: background 140ms ease, border-color 140ms ease, color 140ms ease;
}

.agent-message__section-toggle:hover,
.agent-message__section-toggle:focus-visible {
  background: var(--agent-surface-hover, #eef1f5);
}

.agent-message__section-toggle:focus-visible {
  outline: none;
  border-color: color-mix(in srgb, var(--agent-accent, #2563eb) 58%, var(--agent-border, #dfe3ea));
}

.agent-message__section-toggle.is-reading {
  border-color: color-mix(in srgb, var(--agent-accent, #2563eb) 32%, var(--agent-border, #dfe3ea));
  background: var(--agent-accent-soft, color-mix(in srgb, #2563eb 10%, transparent));
  color: var(--agent-accent, #2563eb);
}

.agent-message__section-chevron {
  width: 14px;
  height: 14px;
  flex: none;
  transition: transform 160ms cubic-bezier(0.22, 1, 0.36, 1);
}

.agent-message__section-toggle.is-open .agent-message__section-chevron {
  transform: rotate(90deg);
}

.agent-message__section-title {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent-message__section-meta {
  margin-left: auto;
  flex: none;
  color: var(--agent-muted, #657083);
  font-size: 12px;
  font-weight: 400;
  white-space: nowrap;
}

.agent-message__section-parts {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding-left: 10px;
  border-left: 1px solid var(--agent-border, #dfe3ea);
}

.agent-message__text {
  min-width: 0;
  font-size: 14px;
  line-height: 24px;
  overflow-wrap: anywhere;
}

.agent-message.is-user .agent-message__text {
  font-size: 14px;
  line-height: 22px;
}

.agent-message.is-system .agent-message__text {
  color: var(--agent-muted, #657083);
  font-size: 13px;
  line-height: 20px;
}

.agent-message__plain {
  white-space: pre-wrap;
  word-break: break-word;
}

.agent-message__text.is-streaming .agent-message__plain::after {
  display: inline-block;
  width: 2px;
  height: 1.08em;
  margin-left: 3px;
  border-radius: 2px;
  background: var(--agent-accent, #2563eb);
  box-shadow: 0 0 10px color-mix(in srgb, var(--agent-accent, #2563eb) 62%, transparent);
  vertical-align: -0.16em;
  content: "";
  animation: agent-ui-caret 1s ease-in-out infinite;
}

.agent-reasoning {
  min-width: 0;
  color: var(--agent-muted, #657083);
  font-size: 13px;
  line-height: 24px;
}

.agent-reasoning__summary {
  position: sticky;
  top: 0;
  z-index: 2;
  display: flex;
  align-items: center;
  box-sizing: border-box;
  height: 32px;
  min-width: 0;
  padding: 4px 0;
  background: var(--agent-bg, #ffffff);
  cursor: pointer;
  list-style: none;
  user-select: none;
  transition: color 100ms ease;
}

.agent-reasoning__summary::-webkit-details-marker {
  display: none;
}

.agent-reasoning__summary:hover {
  color: var(--agent-text, #1c2430);
}

.agent-reasoning__chevron {
  box-sizing: border-box;
  width: 16px;
  height: 16px;
  flex: none;
  margin-right: 6px;
  padding: 2px;
  color: currentColor;
  transition: transform 160ms cubic-bezier(0.22, 1, 0.36, 1);
}

.agent-reasoning[open] .agent-reasoning__chevron {
  transform: rotate(90deg);
}

.agent-reasoning__title {
  flex: none;
  color: inherit;
  font-size: 13px;
  font-weight: 400;
  line-height: 24px;
  white-space: nowrap;
}

.agent-reasoning__separator {
  width: 2px;
  height: 2px;
  flex: none;
  margin: 0 8px;
  border-radius: 1px;
  background: currentColor;
  opacity: 0.72;
}

.agent-reasoning__preview {
  flex: 1 1 auto;
  min-width: 0;
  overflow: hidden;
  font-size: 13px;
  line-height: 24px;
  white-space: nowrap;
}

.agent-reasoning__preview-text {
  display: block;
  overflow: hidden;
  text-overflow: ellipsis;
}

.agent-reasoning__preview.is-streaming {
  mask-image: linear-gradient(to right, black calc(100% - 48px), transparent);
}

.agent-reasoning__preview.is-streaming .agent-reasoning__preview-text {
  overflow: visible;
  text-overflow: clip;
  background: linear-gradient(
    90deg,
    var(--agent-muted, #657083),
    var(--agent-text, #1c2430),
    var(--agent-muted, #657083)
  );
  background-size: 200% 100%;
  color: transparent;
  -webkit-background-clip: text;
  background-clip: text;
  animation: agent-ui-shimmer 1.8s linear infinite;
}

.agent-reasoning[open] .agent-reasoning__separator,
.agent-reasoning[open] .agent-reasoning__preview {
  display: none;
}

.agent-reasoning__body {
  min-width: 0;
  padding: 4px 0 4px 22px;
  line-height: 20px;
  overflow-wrap: anywhere;
  animation: agent-reasoning-reveal 200ms cubic-bezier(0.22, 1, 0.36, 1) both;
}

.agent-message__card {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  padding: 8px 10px;
  border: 1px solid var(--agent-border, #dfe3ea);
  border-radius: 13px;
  background: color-mix(in srgb, var(--agent-surface, #f7f8fa) 78%, var(--agent-bg, #ffffff));
  box-shadow: 0 1px 2px rgba(15, 23, 42, 0.03);
  transition: border-color 160ms ease, background 160ms ease, box-shadow 180ms ease, transform 180ms cubic-bezier(0.22, 1, 0.36, 1);
}

.agent-message__card:hover {
  border-color: color-mix(in srgb, var(--agent-accent, #2563eb) 34%, var(--agent-border, #dfe3ea));
  box-shadow: 0 8px 20px -16px rgba(15, 23, 42, 0.35);
}

.agent-message__source {
  align-items: stretch;
  gap: 4px;
  padding: 4px;
}

.agent-message__source.is-clickable:hover {
  background: color-mix(in srgb, var(--agent-accent-soft, rgba(37, 99, 235, 0.1)) 38%, var(--agent-surface, #f7f8fa));
  transform: translateY(-1px);
}

.agent-message__source-main {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  min-width: 0;
  flex: 1;
  padding: 5px 6px;
  border: 0;
  border-radius: 9px;
  background: transparent;
  color: inherit;
  font: inherit;
  text-align: left;
  cursor: pointer;
  transition: background 150ms ease;
}

.agent-message__source-main.is-static {
  cursor: default;
}

.agent-message__source-main:focus-visible {
  outline: 2px solid var(--agent-accent, #2563eb);
  outline-offset: 1px;
}

.agent-message__source-copy {
  display: grid;
  gap: 2px;
  min-width: 0;
  flex: 1;
}

.agent-message__source-quote {
  display: -webkit-box;
  margin-top: 2px;
  padding-left: 7px;
  overflow: hidden;
  border-left: 2px solid color-mix(in srgb, var(--agent-border, #dfe3ea) 82%, var(--agent-accent, #2563eb));
  color: var(--agent-muted, #657083);
  font-size: 11px;
  font-style: italic;
  line-height: 1.45;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
}

.agent-message__source-jump {
  display: grid;
  place-items: center;
  width: 24px;
  height: 24px;
  flex: none;
  border-radius: 7px;
  color: var(--agent-muted, #657083);
  opacity: 0.7;
  transition: color 150ms ease, background 150ms ease, opacity 150ms ease, transform 180ms cubic-bezier(0.22, 1, 0.36, 1);
}

.agent-message__source-jump svg,
.agent-message__source-external svg {
  width: 13px;
  height: 13px;
}

.agent-message__source-main:hover .agent-message__source-jump {
  background: var(--agent-accent-soft, rgba(37, 99, 235, 0.1));
  color: var(--agent-accent, #2563eb);
  opacity: 1;
  transform: translate(1px, -1px);
}

.agent-message__source-external {
  display: grid;
  place-items: center;
  width: 30px;
  flex: none;
  border-radius: 9px;
  color: var(--agent-muted, #657083);
  text-decoration: none;
  transition: color 150ms ease, background 150ms ease, transform 160ms ease;
}

.agent-message__source-external:hover {
  background: var(--agent-accent-soft, rgba(37, 99, 235, 0.1));
  color: var(--agent-accent, #2563eb);
  transform: translate(1px, -1px);
}

.agent-message__source-external:focus-visible {
  outline: 2px solid var(--agent-accent, #2563eb);
  outline-offset: 1px;
}

.agent-message__preview-button {
  display: block;
  flex: none;
  padding: 0;
  border: 0;
  border-radius: var(--agent-radius-sm, 6px);
  background: transparent;
  line-height: 0;
  cursor: zoom-in;
  transition: transform 180ms cubic-bezier(0.22, 1, 0.36, 1), box-shadow 180ms ease;
}

.agent-message__preview-button:hover {
  box-shadow: 0 8px 18px -12px rgb(15 23 42 / 0.45);
  transform: scale(1.04);
}

.agent-message__preview-button:focus-visible {
  outline: 2px solid var(--agent-accent, #2563eb);
  outline-offset: 2px;
}

.agent-message__preview {
  width: 64px;
  height: 48px;
  flex: none;
  border-radius: var(--agent-radius-sm, 6px);
  object-fit: cover;
  background: var(--agent-surface-hover, #eef1f5);
}

.agent-message__preview.is-svg {
  padding: 4px;
  background: #ffffff;
  object-fit: contain;
}

.agent-message__card-body {
  display: grid;
  gap: 2px;
  min-width: 0;
  flex: 1;
}

.agent-message__card-title {
  overflow: hidden;
  color: var(--agent-text, #1c2430);
  font-size: 12px;
  font-weight: 650;
  text-decoration: none;
  text-overflow: ellipsis;
  white-space: nowrap;
}

a.agent-message__card-title:hover {
  color: var(--agent-accent, #2563eb);
  text-decoration: underline;
}

.agent-message__card-meta {
  overflow: hidden;
  color: var(--agent-muted, #657083);
  font-size: 10.5px;
  line-height: 1.35;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent-message__source-badge {
  display: inline-flex;
  align-items: center;
  height: 20px;
  flex: none;
  padding: 0 6px;
  border-radius: 999px;
  background: color-mix(in srgb, var(--agent-accent-soft, rgba(37, 99, 235, 0.1)) 86%, transparent);
  color: var(--agent-accent, #2563eb);
  font-size: 9.5px;
  font-weight: 700;
  letter-spacing: 0.02em;
  white-space: nowrap;
}

.agent-message__source.is-kind-figure .agent-message__source-badge {
  background: color-mix(in srgb, var(--amber-soft, rgba(180, 83, 9, 0.12)) 88%, transparent);
  color: var(--amber, #b45309);
}

.agent-message__source.is-kind-passage .agent-message__source-badge {
  background: color-mix(in srgb, var(--green-soft, rgba(21, 128, 61, 0.12)) 88%, transparent);
  color: var(--green, #15803d);
}

.agent-message__source.is-kind-snapshot .agent-message__source-badge {
  background: color-mix(in srgb, var(--green-soft, rgba(21, 128, 61, 0.12)) 88%, transparent);
  color: var(--green, #15803d);
}

.agent-message__source.is-citation {
  background: color-mix(in srgb, var(--agent-surface, #f7f8fa) 86%, transparent);
}

.agent-message__step {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 12px;
}

.agent-message__step::before,
.agent-message__step::after {
  height: 1px;
  flex: 1;
  background: linear-gradient(90deg, transparent, var(--agent-border, #dfe3ea), transparent);
  content: "";
}

.agent-message__error {
  margin: 2px 0 0;
  padding: 8px 10px;
  border: 1px solid color-mix(in srgb, var(--agent-danger, #dc2626) 22%, transparent);
  border-radius: var(--agent-radius, 10px);
  background: var(--agent-danger-soft, rgba(220, 38, 38, 0.1));
  color: var(--agent-danger, #dc2626);
  font-size: 12px;
  line-height: 1.45;
  overflow-wrap: anywhere;
  animation: agent-message-enter 240ms ease both;
}

.agent-message__follow-ups {
  display: flex;
  flex-direction: column;
  gap: 8px;
  width: 100%;
  min-width: 0;
  margin-top: 10px;
  padding-top: 10px;
  border-top: 1px dashed color-mix(in srgb, var(--agent-border, #dfe3ea) 86%, transparent);
  animation: agent-message-follow-ups-in 220ms cubic-bezier(0.22, 1, 0.36, 1) both;
}

.agent-message__follow-ups-head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 12px;
  min-width: 0;
}

.agent-message__follow-ups-title {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  color: color-mix(in srgb, var(--agent-accent, #2563eb) 76%, var(--agent-text, #1c2430));
  font-size: 12.5px;
  font-weight: 650;
  line-height: 18px;
}

.agent-message__follow-ups-title svg {
  flex: none;
  width: 13px;
  height: 13px;
}

.agent-message__follow-ups-hint {
  flex: none;
  color: var(--agent-muted, #657083);
  font-size: 11.5px;
  line-height: 18px;
}

.agent-message__follow-up-list {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
}

.agent-message__follow-up {
  display: flex;
  align-items: flex-start;
  gap: 9px;
  width: 100%;
  min-width: 0;
  padding: 7px 9px;
  border: 1px solid transparent;
  border-radius: var(--agent-radius-sm, 8px);
  background: transparent;
  color: var(--agent-text, #1c2430);
  font: inherit;
  font-size: 13px;
  line-height: 1.55;
  text-align: left;
  cursor: pointer;
  transition: border-color 150ms ease, background 150ms ease, color 150ms ease;
}

.agent-message__follow-up:hover {
  border-color: color-mix(in srgb, var(--agent-accent, #2563eb) 20%, var(--agent-border, #dfe3ea));
  background: color-mix(in srgb, var(--agent-accent-soft, rgba(37, 99, 235, 0.1)) 34%, transparent);
}

.agent-message__follow-up:focus-visible {
  outline: 2px solid var(--agent-accent, #2563eb);
  outline-offset: 1px;
}

.agent-message__follow-up-index {
  display: grid;
  flex: none;
  place-items: center;
  width: 18px;
  height: 18px;
  margin-top: 1px;
  border-radius: 50%;
  background: var(--agent-accent-soft, rgba(37, 99, 235, 0.1));
  color: var(--agent-accent, #2563eb);
  font-size: 11px;
  font-weight: 650;
  font-variant-numeric: tabular-nums;
  line-height: 18px;
}

.agent-message__follow-up-text {
  flex: 1;
  min-width: 0;
  overflow-wrap: anywhere;
}

.agent-message__follow-up-arrow {
  flex: none;
  width: 14px;
  height: 14px;
  margin-top: 3px;
  color: var(--agent-muted, #657083);
  opacity: 0.72;
  transition: color 150ms ease, transform 150ms ease, opacity 150ms ease;
}

.agent-message__follow-up:hover .agent-message__follow-up-arrow {
  color: var(--agent-accent, #2563eb);
  opacity: 1;
  transform: translateX(2px);
}

.agent-message__footer {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
  width: 100%;
  min-width: 0;
  margin-top: 4px;
  color: var(--agent-muted, #657083);
  font-size: 11px;
  line-height: 16px;
  user-select: none;
}

.agent-message.is-user .agent-message__footer {
  justify-content: flex-end;
}

.agent-message.is-user .agent-message__actions {
  order: -1;
}

.agent-message__time,
.agent-message__duration {
  display: inline-flex;
  align-items: center;
  height: 28px;
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
}

.agent-message__actions {
  display: inline-flex;
  align-items: center;
  flex: none;
  height: 28px;
}

.agent-message__copy {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 28px;
  height: 28px;
  padding: 0;
  border: 0;
  border-radius: var(--agent-radius-sm, 6px);
  background: transparent;
  color: var(--agent-muted, #657083);
  cursor: pointer;
  transition: background 140ms ease, color 140ms ease;
}

.agent-message__copy svg {
  display: block;
  width: 15px;
  height: 15px;
}

.agent-message__copy:hover {
  background: var(--agent-surface-hover, #eef1f5);
  color: var(--agent-text, #1c2430);
}

.agent-message__copy:focus-visible {
  outline: 2px solid var(--agent-accent, #2563eb);
  outline-offset: 1px;
}

.agent-message__copy.is-copied {
  color: var(--agent-success, #15803d);
}

.agent-message__copy.is-failed {
  color: var(--agent-danger, #dc2626);
}

@media (hover: hover) {
  .agent-message__actions {
    opacity: 0;
    transition: opacity 140ms ease;
  }

  .agent-message:hover .agent-message__actions,
  .agent-message:focus-within .agent-message__actions {
    opacity: 1;
  }
}

.agent-image-lightbox {
  position: fixed;
  inset: 0;
  z-index: 250;
  display: grid;
  place-items: center;
  padding: 32px;
  overflow: hidden;
}

.agent-image-lightbox__scrim {
  position: absolute;
  inset: 0;
  padding: 0;
  border: 0;
  background: rgb(9 12 20 / 0.82);
  backdrop-filter: blur(6px);
  cursor: zoom-out;
}

.agent-image-lightbox__frame {
  position: relative;
  z-index: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  width: min(92vw, 1280px);
  max-height: 90vh;
  margin: 0;
}

.agent-image-lightbox__stage {
  display: flex;
  width: 100%;
  height: min(72vh, calc(100vh - 168px));
  min-width: 0;
  min-height: 0;
  overflow: auto;
  overscroll-behavior: contain;
  border-radius: 12px;
  scrollbar-color: rgb(255 255 255 / 0.3) transparent;
  scrollbar-width: thin;
}

.agent-image-lightbox__stage::-webkit-scrollbar {
  width: 6px;
  height: 6px;
}

.agent-image-lightbox__stage::-webkit-scrollbar-track {
  background: transparent;
}

.agent-image-lightbox__stage::-webkit-scrollbar-thumb {
  border-radius: 999px;
  background: rgb(255 255 255 / 0.3);
}

.agent-image-lightbox__stage::-webkit-scrollbar-thumb:hover {
  background: rgb(255 255 255 / 0.45);
}

.agent-image-lightbox__image {
  display: block;
  flex: none;
  margin: auto;
  max-width: none;
  max-height: none;
  border-radius: 12px;
  background: #ffffff;
  object-fit: contain;
  box-shadow: 0 24px 70px -24px rgb(0 0 0 / 0.7);
  cursor: default;
  user-select: none;
}

.agent-image-lightbox__image[data-pan="available"] {
  cursor: grab;
}

.agent-image-lightbox__image[data-pan="active"] {
  cursor: grabbing;
}

.agent-image-lightbox__close {
  position: absolute;
  top: -12px;
  right: -12px;
  z-index: 2;
  display: grid;
  place-items: center;
  width: 32px;
  height: 32px;
  padding: 0;
  border: 1px solid rgb(255 255 255 / 0.16);
  border-radius: 50%;
  background: rgb(15 23 42 / 0.72);
  color: #f8fafc;
  cursor: pointer;
  transition: background 150ms ease, transform 150ms ease;
}

.agent-image-lightbox__close:hover {
  background: rgb(15 23 42 / 0.9);
  transform: scale(1.06);
}

.agent-image-lightbox__close:focus-visible {
  outline: 2px solid #ffffff;
  outline-offset: 2px;
}

.agent-image-lightbox__close svg {
  width: 16px;
  height: 16px;
}

.agent-image-lightbox__caption {
  max-width: 80vw;
  padding: 3px 10px;
  border-radius: 999px;
  background: rgb(15 23 42 / 0.72);
  color: #f8fafc;
  font-size: 12px;
  line-height: 1.4;
  overflow-wrap: anywhere;
  text-align: center;
}

.agent-image-lightbox__controls {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  padding: 4px;
  border: 1px solid rgb(255 255 255 / 0.14);
  border-radius: 999px;
  background: rgb(15 23 42 / 0.72);
  color: #f8fafc;
  box-shadow: 0 8px 24px -14px rgb(0 0 0 / 0.7);
  backdrop-filter: blur(6px);
  -webkit-backdrop-filter: blur(6px);
}

.agent-image-lightbox__zoom-button,
.agent-image-lightbox__zoom-value {
  height: 28px;
  border: 0;
  border-radius: 999px;
  background: transparent;
  color: inherit;
  font: inherit;
  cursor: pointer;
  transition: background 140ms ease, opacity 140ms ease, transform 140ms ease;
}

.agent-image-lightbox__zoom-button {
  display: grid;
  place-items: center;
  width: 28px;
  padding: 0;
}

.agent-image-lightbox__zoom-button svg {
  width: 16px;
  height: 16px;
}

.agent-image-lightbox__zoom-value {
  min-width: 58px;
  padding: 0 8px;
  font-size: 12px;
  font-variant-numeric: tabular-nums;
  font-weight: 500;
  line-height: 28px;
}

.agent-image-lightbox__zoom-button:hover:not(:disabled),
.agent-image-lightbox__zoom-value:hover {
  background: rgb(255 255 255 / 0.14);
}

.agent-image-lightbox__zoom-button:active:not(:disabled),
.agent-image-lightbox__zoom-value:active {
  transform: scale(0.95);
}

.agent-image-lightbox__zoom-button:disabled {
  cursor: not-allowed;
  opacity: 0.38;
}

.agent-image-lightbox__zoom-button:focus-visible,
.agent-image-lightbox__zoom-value:focus-visible {
  outline: 2px solid #ffffff;
  outline-offset: 1px;
}

.agent-image-lightbox-enter-active,
.agent-image-lightbox-leave-active {
  transition: opacity 200ms ease;
}

.agent-image-lightbox-enter-active .agent-image-lightbox__frame,
.agent-image-lightbox-leave-active .agent-image-lightbox__frame {
  transition: opacity 200ms ease, transform 240ms cubic-bezier(0.22, 1, 0.36, 1);
}

.agent-image-lightbox-enter-from,
.agent-image-lightbox-leave-to {
  opacity: 0;
}

.agent-image-lightbox-enter-from .agent-image-lightbox__frame,
.agent-image-lightbox-leave-to .agent-image-lightbox__frame {
  opacity: 0;
  transform: scale(0.94);
}

@keyframes agent-message-enter {
  from {
    opacity: 0;
    transform: translateY(7px);
  }
  to {
    opacity: 1;
    transform: translateY(0);
  }
}

@keyframes agent-user-bubble-enter {
  from {
    opacity: 0;
    transform: translateX(8px) scale(0.98);
  }
  to {
    opacity: 1;
    transform: translateX(0) scale(1);
  }
}

@keyframes agent-ui-caret {
  0%, 45% {
    opacity: 1;
    transform: scaleY(1);
  }
  55%, 100% {
    opacity: 0.18;
    transform: scaleY(0.82);
  }
}

@keyframes agent-ui-shimmer {
  from {
    background-position: 200% 0;
  }
  to {
    background-position: -200% 0;
  }
}

@keyframes agent-reasoning-reveal {
  from {
    opacity: 0;
    transform: translateY(-4px);
  }
  to {
    opacity: 1;
    transform: translateY(0);
  }
}

@keyframes agent-message-follow-ups-in {
  from {
    opacity: 0;
    transform: translateY(5px);
  }
  to {
    opacity: 1;
    transform: translateY(0);
  }
}

@media (prefers-reduced-motion: reduce) {
  .agent-message,
  .agent-message.is-user .agent-message__parts,
  .agent-message__text.is-streaming .agent-message__plain::after,
  .agent-reasoning__preview.is-streaming .agent-reasoning__preview-text,
  .agent-reasoning__body,
  .agent-message__error,
  .agent-message__follow-ups {
    animation: none;
  }

  .agent-message__card,
  .agent-message__preview-button,
  .agent-message__source-main,
  .agent-message__source-jump,
  .agent-message__source-external,
  .agent-reasoning,
  .agent-reasoning__summary,
  .agent-reasoning__chevron,
  .agent-message__process-toggle,
  .agent-message__process-toggle svg,
  .agent-message__section-toggle,
  .agent-message__section-chevron,
  .agent-message__actions,
  .agent-message__copy,
  .agent-message__follow-up,
  .agent-message__follow-up-arrow {
    transition: none;
  }

  .agent-image-lightbox-enter-active,
  .agent-image-lightbox-leave-active,
  .agent-image-lightbox-enter-active .agent-image-lightbox__frame,
  .agent-image-lightbox-leave-active .agent-image-lightbox__frame,
  .agent-image-lightbox__close,
  .agent-image-lightbox__zoom-button,
  .agent-image-lightbox__zoom-value {
    transition: none;
  }
}
</style>
