<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import {
  createUserMessage,
  normalizeAgentMessages,
  reduceAgentStream,
  serializeConversationForStorage,
  updateAgentToolPart,
  type AgentReasoningEffort,
  type AgentSnapshotRect,
  type AgentStreamChunk,
  type AgentUIMessage,
} from "@dailypaper/agent-ui-core";
import { AGENT_TOOL_DESCRIPTOR_LIST } from "@dailypaper/agent-ui-tools";
import {
  createTauriAgentTransport,
  type AgentTauriRunContext,
  type AgentTauriRunRequest,
  type AgentTauriSnapshotCapture,
  type AgentTauriSnapshotRequestChunk,
} from "@dailypaper/agent-ui-tauri";
import {
  AgentComposer,
  AgentConversation,
  AgentHistoryPanel,
  type AgentComposerContext,
  type AgentComposerSubmitPayload,
  type AgentConversationSummary,
  type AgentHighlightActionPayload,
  type AgentUiLabels,
} from "@dailypaper/agent-ui-vue";
import { errorMessage } from "../../domain";
import { useAgentStore } from "../../stores/agent";
import type { AgentResolveAction, AgentSearchHit } from "../../services/agent";
import AppIcon from "../ui/AppIcon.vue";
import IconButton from "../ui/IconButton.vue";

interface AgentPanelSelection {
  quote?: string;
  pageIndex?: number;
  rect?: AgentSnapshotRect;
}

interface FocusPdfPayload {
  pageIndex: number;
  rect?: AgentSnapshotRect;
  zoom?: number;
}

const props = withDefaults(defineProps<{
  paperId: string;
  attachmentId?: string | null;
  pageIndex: number;
  pageSize?: { width: number; height: number } | null;
  rotation?: number;
  viewport?: AgentSnapshotRect | null;
  selection?: AgentPanelSelection | null;
  focus?: unknown;
  captureSnapshot?: (
    request: AgentTauriSnapshotRequestChunk,
  ) => Promise<AgentTauriSnapshotCapture | null | undefined>;
  labels?: Partial<AgentUiLabels>;
}>(), {
  attachmentId: null,
  pageSize: null,
  rotation: 0,
  viewport: null,
  selection: null,
  focus: undefined,
  captureSnapshot: undefined,
  labels: () => ({}),
});

const emit = defineEmits<{
  (event: "close"): void;
  (event: "focus-pdf", payload: FocusPdfPayload): void;
  (event: "annotations-changed"): void;
}>();

const { t, locale } = useI18n();
const agentStore = useAgentStore();
const transport = createTauriAgentTransport();

const panelRoot = ref<HTMLElement | null>(null);
const messages = ref<AgentUIMessage[]>([]);
const activeConversationId = ref<string | null>(null);
const activeConversationPaperId = ref<string | null>(null);
const activeConversationAttachmentId = ref<string | null>(null);
const conversationLoading = ref(false);
const conversationError = ref("");
const draft = ref("");
const reasoning = ref<AgentReasoningEffort>("medium");
const busy = ref(false);
const runId = ref<string | null>(null);
const runError = ref("");
const snapshotError = ref("");
const toolActionError = ref("");
const historyOpen = ref(false);
const historySearch = ref("");
const searchHits = ref<AgentSearchHit[]>([]);
const searchLoading = ref(false);
const searchError = ref("");
const highlightedMessageId = ref<string | null>(null);
const pageContextDismissed = ref(false);
const selectionContextDismissed = ref(false);

let runCounter = 0;
let activeRunToken = 0;
let runController: AbortController | null = null;
let conversationSeq = 0;
let searchSeq = 0;
let searchTimer: number | null = null;
let highlightTimer: number | null = null;
let highlightedElement: HTMLElement | null = null;
const pendingAnnotationActions = new Set<string>();

const uiLabels = computed<Partial<AgentUiLabels>>(() => ({
  conversationLabel: t("agent.ui.conversationLabel"),
  emptyTitle: t("agent.ui.emptyTitle"),
  emptyDescription: t("agent.ui.emptyDescription"),
  streaming: t("agent.ui.streaming"),
  roleUser: t("agent.ui.roleUser"),
  roleAssistant: t("agent.ui.roleAssistant"),
  roleSystem: t("agent.ui.roleSystem"),
  reasoningTitle: t("agent.ui.reasoningTitle"),
  reasoningStreamingTitle: t("agent.ui.reasoningStreamingTitle"),
  fileLabel: t("agent.ui.fileLabel"),
  sourceLabel: t("agent.ui.sourceLabel"),
  sourcePage: t("agent.ui.sourcePage", { page: "{page}" }),
  toolShowDetails: t("agent.ui.toolShowDetails"),
  toolHideDetails: t("agent.ui.toolHideDetails"),
  toolArguments: t("agent.ui.toolArguments"),
  toolOutput: t("agent.ui.toolOutput"),
  toolError: t("agent.ui.toolError"),
  toolNoDetails: t("agent.ui.toolNoDetails"),
  toolApprove: t("agent.ui.toolApprove"),
  toolReject: t("agent.ui.toolReject"),
  toolApproved: t("agent.ui.toolApproved"),
  toolRejected: t("agent.ui.toolRejected"),
  toolKeep: t("agent.ui.toolKeep"),
  toolDiscard: t("agent.ui.toolDiscard"),
  toolPendingHighlight: t("agent.ui.toolPendingHighlight"),
  toolStateInputStreaming: t("agent.ui.toolStateInputStreaming"),
  toolStateInputAvailable: t("agent.ui.toolStateInputAvailable"),
  toolStateOutputAvailable: t("agent.ui.toolStateOutputAvailable"),
  toolStateOutputError: t("agent.ui.toolStateOutputError"),
  toolStateApprovalRequested: t("agent.ui.toolStateApprovalRequested"),
  toolStateApprovalResponded: t("agent.ui.toolStateApprovalResponded"),
  toolStateUnknown: t("agent.ui.toolStateUnknown"),
  composerPlaceholder: t("agent.ui.composerPlaceholder"),
  composerSend: t("agent.ui.composerSend"),
  composerStop: t("agent.ui.composerStop"),
  composerHint: t("agent.ui.composerHint"),
  reasoningLabel: t("agent.ui.reasoningLabel"),
  reasoningOff: t("agent.ui.reasoningOff"),
  reasoningLow: t("agent.ui.reasoningLow"),
  reasoningMedium: t("agent.ui.reasoningMedium"),
  reasoningHigh: t("agent.ui.reasoningHigh"),
  contextLabel: t("agent.ui.contextLabel"),
  removeContext: t("agent.ui.removeContext", { label: "{label}" }),
  historyLabel: t("agent.ui.historyLabel"),
  newConversation: t("agent.ui.newConversation"),
  historySearchPlaceholder: t("agent.ui.historySearchPlaceholder"),
  historyClearSearch: t("agent.ui.historyClearSearch"),
  historyEmpty: t("agent.ui.historyEmpty"),
  historyNoResults: t("agent.ui.historyNoResults"),
  historyLoading: t("agent.ui.historyLoading"),
  historyUntitled: t("agent.ui.historyUntitled"),
  historyMessageCount: t("agent.ui.historyMessageCount", { count: "{count}" }),
  sidebarLabel: t("agent.ui.sidebarLabel"),
  sidebarCollapse: t("agent.ui.sidebarCollapse"),
  sidebarExpand: t("agent.ui.sidebarExpand"),
  sidebarResize: t("agent.ui.sidebarResize"),
  ...(props.labels ?? {}),
}));

const toolTitles = computed<Record<string, string>>(() => Object.fromEntries(
  AGENT_TOOL_DESCRIPTOR_LIST.map((descriptor) => [descriptor.name, t(descriptor.labelKey)]),
));

const normalizedPageIndex = computed(() => {
  const value = Number.isFinite(props.pageIndex) ? Math.floor(props.pageIndex) : 0;
  return Math.max(0, value);
});

const pageChipLabel = computed(() => t("agent.context.page", { page: normalizedPageIndex.value + 1 }));

const selectionKey = computed(() => {
  const selection = props.selection;
  if (!selection) return "";
  const rect = selection.rect;
  return [
    selection.quote ?? "",
    selection.pageIndex ?? "",
    rect ? `${rect.x},${rect.y},${rect.width},${rect.height}` : "",
  ].join("|");
});

const hasSelectionContext = computed(() => {
  const selection = props.selection;
  if (!selection) return false;
  return Boolean(
    selection.quote?.trim()
    || selection.rect
    || selection.pageIndex !== undefined,
  );
});

const selectionChipLabel = computed(() => {
  const selection = props.selection;
  if (!selection) return "";
  const quote = compactText(selection.quote ?? "", 36);
  if (quote) return t("agent.context.selectionQuote", { quote });
  const page = (selection.pageIndex ?? normalizedPageIndex.value) + 1;
  return t("agent.context.selection", { page });
});

const contexts = computed<AgentComposerContext[]>(() => {
  const items: AgentComposerContext[] = [];
  if (!pageContextDismissed.value) {
    items.push({
      id: "page",
      label: pageChipLabel.value,
      kind: "page",
      removable: true,
    });
  }
  if (hasSelectionContext.value && !selectionContextDismissed.value) {
    items.push({
      id: "selection",
      label: selectionChipLabel.value,
      kind: "selection",
      removable: true,
    });
  }
  return items;
});

const panelAlert = computed(() => (
  conversationError.value
  || runError.value
  || toolActionError.value
  || snapshotError.value
));

function normalizeOptionalId(value: string | null | undefined): string | null {
  const trimmed = value?.trim();
  return trimmed ? trimmed : null;
}

const conversationMismatch = computed<"paper" | "attachment" | null>(() => {
  if (!activeConversationId.value) return null;
  const conversationPaperId = normalizeOptionalId(activeConversationPaperId.value);
  const currentPaperId = normalizeOptionalId(props.paperId);
  if (conversationPaperId && currentPaperId && conversationPaperId !== currentPaperId) {
    return "paper";
  }
  const conversationAttachmentId = normalizeOptionalId(activeConversationAttachmentId.value);
  const currentAttachmentId = normalizeOptionalId(props.attachmentId);
  if (
    conversationAttachmentId !== currentAttachmentId
    && (conversationAttachmentId || currentAttachmentId)
  ) {
    return "attachment";
  }
  return null;
});

const isForeignConversation = computed(() => conversationMismatch.value !== null);

const composerDisabled = computed(() => (
  !props.paperId
  || conversationLoading.value
  || isForeignConversation.value
));

const historyLoading = computed(() => (
  historySearch.value.trim()
    ? searchLoading.value
    : agentStore.conversationsLoading
));

const historyError = computed(() => (
  historySearch.value.trim()
    ? searchError.value
    : agentStore.conversationsError
));

function hitItemId(conversationId: string, messageId: string): string {
  return `hit:${conversationId}:${messageId}`;
}

const hitItemMap = computed(() => new Map(
  searchHits.value.map((hit) => [hitItemId(hit.conversationId, hit.messageId), hit]),
));

const summaryById = computed(() => new Map(
  agentStore.conversations.map((conversation) => [conversation.id, conversation]),
));

const historyItems = computed<AgentConversationSummary[]>(() => {
  if (!historySearch.value.trim()) return agentStore.conversations;
  return searchHits.value.map((hit) => {
    const summary = summaryById.value.get(hit.conversationId);
    return {
      id: hitItemId(hit.conversationId, hit.messageId),
      title: summary?.title || undefined,
      preview: hit.textSnippet,
      createdAt: hit.createdAt || undefined,
      updatedAt: hit.createdAt || summary?.updatedAt,
    };
  });
});

const activeHistoryItemId = computed(() => {
  const active = activeConversationId.value;
  if (!active) return undefined;
  if (!historySearch.value.trim()) return active;
  if (highlightedMessageId.value) {
    return hitItemId(active, highlightedMessageId.value);
  }
  return active;
});

function compactText(text: string, maxLength: number): string {
  const compact = text.replace(/\s+/g, " ").trim();
  if (compact.length <= maxLength) return compact;
  return `${compact.slice(0, Math.max(0, maxLength - 1)).trimEnd()}…`;
}

function asRecord(value: unknown): Record<string, unknown> | undefined {
  return typeof value === "object" && value !== null && !Array.isArray(value)
    ? value as Record<string, unknown>
    : undefined;
}

function parseJsonRecord(value: unknown): Record<string, unknown> | undefined {
  if (typeof value === "string") {
    try {
      return asRecord(JSON.parse(value));
    } catch {
      return undefined;
    }
  }
  return asRecord(value);
}

function finiteNumber(value: unknown): number | undefined {
  return typeof value === "number" && Number.isFinite(value) ? value : undefined;
}

function parseSnapshotRect(value: unknown): AgentSnapshotRect | undefined {
  const record = parseJsonRecord(value);
  if (!record) return undefined;
  const x = finiteNumber(record.x);
  const y = finiteNumber(record.y);
  const width = finiteNumber(record.width);
  const height = finiteNumber(record.height);
  if (x === undefined || y === undefined || width === undefined || height === undefined) return undefined;
  if (width < 0 || height < 0) return undefined;
  return { x, y, width, height };
}

function parseFocusPdfOutput(output: unknown): FocusPdfPayload | null {
  let record = parseJsonRecord(output);
  if (!record) return null;
  if (
    finiteNumber(record.pageIndex) === undefined
    && finiteNumber(record.page) === undefined
    && finiteNumber(record.pageNumber) === undefined
    && parseSnapshotRect(record.rect) === undefined
  ) {
    const nested = parseJsonRecord(record.result) ?? parseJsonRecord(record.output);
    if (nested) record = nested;
  }
  const rawPageIndex = finiteNumber(record.pageIndex);
  const rawPage = finiteNumber(record.page);
  const rawPageNumber = finiteNumber(record.pageNumber);
  const pageIndex = rawPageIndex !== undefined
    ? Math.max(0, Math.floor(rawPageIndex))
    : rawPage !== undefined
      ? Math.max(0, Math.floor(rawPage) - 1)
      : rawPageNumber !== undefined
        ? Math.max(0, Math.floor(rawPageNumber) - 1)
        : undefined;
  if (pageIndex === undefined) return null;
  const payload: FocusPdfPayload = { pageIndex };
  const rect = parseSnapshotRect(record.rect);
  if (rect) payload.rect = rect;
  const zoom = finiteNumber(record.zoom);
  if (zoom !== undefined && zoom > 0) payload.zoom = zoom;
  return payload;
}

function isAbortError(error: unknown): boolean {
  return typeof error === "object"
    && error !== null
    && "name" in error
    && (error as { name?: unknown }).name === "AbortError";
}

function buildContext(): AgentTauriRunContext {
  const context: AgentTauriRunContext = { paperId: props.paperId };
  if (props.attachmentId) context.attachmentId = props.attachmentId;
  if (!pageContextDismissed.value) {
    context.pageIndex = normalizedPageIndex.value;
    if (
      props.pageSize
      && Number.isFinite(props.pageSize.width)
      && Number.isFinite(props.pageSize.height)
      && props.pageSize.width > 0
      && props.pageSize.height > 0
    ) {
      context.pageSize = {
        width: props.pageSize.width,
        height: props.pageSize.height,
      };
    }
    if (typeof props.rotation === "number" && Number.isFinite(props.rotation)) {
      context.rotation = Math.round(props.rotation);
    }
    const viewport = parseSnapshotRect(props.viewport);
    if (viewport) context.viewport = viewport;
  }
  if (!selectionContextDismissed.value && hasSelectionContext.value && props.selection) {
    context.selection = {
      ...(props.selection.quote !== undefined ? { quote: props.selection.quote } : {}),
      ...(props.selection.pageIndex !== undefined ? { pageIndex: props.selection.pageIndex } : {}),
      ...(props.selection.rect ? { rect: { ...props.selection.rect } } : {}),
    };
  }
  if (props.focus !== undefined) context.focus = props.focus;
  return context;
}

function removeContext(id: string): void {
  if (id === "page") pageContextDismissed.value = true;
  if (id === "selection") selectionContextDismissed.value = true;
}

function dismissAlerts(): void {
  conversationError.value = "";
  runError.value = "";
  snapshotError.value = "";
  toolActionError.value = "";
}

function findMessageElement(messageId: string): HTMLElement | null {
  const elements = panelRoot.value?.querySelectorAll<HTMLElement>(".agent-message") ?? [];
  for (const element of elements) {
    if (element.dataset.messageId === messageId) return element;
  }
  return null;
}

function clearMessageHighlight(): void {
  if (highlightTimer !== null) {
    window.clearTimeout(highlightTimer);
    highlightTimer = null;
  }
  if (highlightedElement) {
    highlightedElement.classList.remove("is-search-highlight");
    highlightedElement = null;
  }
  highlightedMessageId.value = null;
}

async function focusMessage(messageId: string): Promise<void> {
  if (!messages.value.some((message) => message.id === messageId)) return;
  clearMessageHighlight();
  highlightedMessageId.value = messageId;
  await nextTick();
  const element = findMessageElement(messageId);
  if (!element) return;
  element.scrollIntoView?.({ block: "center", behavior: "smooth" });
  element.classList.add("is-search-highlight");
  highlightedElement = element;
  highlightTimer = window.setTimeout(() => {
    element.classList.remove("is-search-highlight");
    if (highlightedElement === element) highlightedElement = null;
    if (highlightedMessageId.value === messageId) highlightedMessageId.value = null;
    highlightTimer = null;
  }, 2800);
}

function finalizeLocalStreaming(reason: string): void {
  const last = messages.value[messages.value.length - 1];
  if (!last || last.role !== "assistant") return;
  const hasStreamingPart = last.parts.some((part) => (
    (part.type === "text" || part.type === "reasoning") && part.state === "streaming"
  ));
  const matchesRun = runId.value
    ? last.metadata?.runId === runId.value
    : !last.metadata?.runId;
  if (!hasStreamingPart && !matchesRun) return;
  messages.value = reduceAgentStream(messages.value, {
    type: "finish",
    finishReason: reason,
  });
}

function cancelActiveRun(refreshList = true): void {
  const hadActive = busy.value || runController !== null || activeRunToken !== 0;
  if (!hadActive) return;
  const wasStarted = Boolean(runId.value);
  activeRunToken = 0;
  const controller = runController;
  runController = null;
  controller?.abort();
  busy.value = false;
  if (wasStarted) finalizeLocalStreaming("cancelled");
  runId.value = null;
  if (refreshList && activeConversationId.value) {
    void agentStore.refreshConversations(true);
  }
}

function stopRun(): void {
  cancelActiveRun(true);
}

function resetHistorySearch(): void {
  if (searchTimer !== null) {
    window.clearTimeout(searchTimer);
    searchTimer = null;
  }
  searchSeq += 1;
  historySearch.value = "";
  searchHits.value = [];
  searchLoading.value = false;
  searchError.value = "";
}

function startNewConversation(): void {
  cancelActiveRun(true);
  conversationSeq += 1;
  activeConversationId.value = null;
  activeConversationPaperId.value = null;
  activeConversationAttachmentId.value = null;
  messages.value = [];
  conversationLoading.value = false;
  conversationError.value = "";
  runError.value = "";
  snapshotError.value = "";
  toolActionError.value = "";
  draft.value = "";
  historyOpen.value = false;
  resetHistorySearch();
  clearMessageHighlight();
}

async function openConversation(conversationId: string, focusMessageId?: string | null): Promise<void> {
  if (!conversationId) return;
  cancelActiveRun(true);
  const seq = ++conversationSeq;
  conversationLoading.value = true;
  conversationError.value = "";
  runError.value = "";
  snapshotError.value = "";
  toolActionError.value = "";
  try {
    const detail = await agentStore.loadConversation(conversationId);
    if (seq !== conversationSeq) return;
    activeConversationId.value = detail.meta.conversationId || detail.meta.id || conversationId;
    const summary = summaryById.value.get(conversationId);
    activeConversationPaperId.value = normalizeOptionalId(detail.meta.paperId)
      ?? normalizeOptionalId(summary?.paperId);
    activeConversationAttachmentId.value = normalizeOptionalId(detail.meta.attachmentId)
      ?? normalizeOptionalId(summary?.attachmentId);
    messages.value = normalizeAgentMessages(detail.messages);
    clearMessageHighlight();
    historyOpen.value = false;
    resetHistorySearch();
    await nextTick();
    await nextTick();
    if (focusMessageId) await focusMessage(focusMessageId);
  } catch (error) {
    if (seq !== conversationSeq) return;
    conversationError.value = t("agent.history.error", { error: errorMessage(error) });
  } finally {
    if (seq === conversationSeq) conversationLoading.value = false;
  }
}

function selectHistoryItem(id: string): void {
  const hit = hitItemMap.value.get(id);
  if (hit) {
    void openConversation(hit.conversationId, hit.messageId);
    return;
  }
  void openConversation(id, null);
}

async function performHistorySearch(query: string, seq: number): Promise<void> {
  try {
    const hits = await agentStore.searchConversations(query, 30);
    if (seq !== searchSeq) return;
    searchHits.value = Array.isArray(hits) ? hits : [];
  } catch (error) {
    if (seq !== searchSeq) return;
    searchHits.value = [];
    searchError.value = errorMessage(error);
  } finally {
    if (seq === searchSeq) searchLoading.value = false;
  }
}

function onHistorySearch(value: string): void {
  historySearch.value = value;
  if (searchTimer !== null) {
    window.clearTimeout(searchTimer);
    searchTimer = null;
  }
  const query = value.trim();
  if (!query) {
    searchSeq += 1;
    searchHits.value = [];
    searchLoading.value = false;
    searchError.value = "";
    return;
  }
  searchError.value = "";
  searchLoading.value = true;
  const seq = ++searchSeq;
  searchTimer = window.setTimeout(() => {
    searchTimer = null;
    void performHistorySearch(query, seq);
  }, 220);
}

function toggleHistory(): void {
  historyOpen.value = !historyOpen.value;
  if (!historyOpen.value) return;
  if (agentStore.conversationsLoaded) {
    void agentStore.refreshConversations(true);
  } else if (!agentStore.conversationsLoading) {
    void agentStore.ensureConversations();
  }
}

function closeHistory(): void {
  historyOpen.value = false;
}

function setToolOutputStatus(toolCallId: string, status: string): void {
  messages.value = messages.value.map((message) => {
    if (!message.parts.some((part) => part.type === "dynamic-tool" && part.toolCallId === toolCallId)) {
      return message;
    }
    return updateAgentToolPart(message, toolCallId, (part) => {
      const output = asRecord(part.output);
      if (!output) return { ...part, output: { status } };
      const annotation = asRecord(output.annotation);
      return {
        ...part,
        output: {
          ...output,
          status,
          ...(annotation ? { annotation: { ...annotation, status } } : {}),
        },
      };
    });
  });
}

async function resolveHighlight(
  payload: AgentHighlightActionPayload,
  action: AgentResolveAction,
): Promise<void> {
  const annotationId = payload.annotationId.trim();
  if (!annotationId) {
    toolActionError.value = t("agent.errors.missingAnnotation");
    return;
  }
  const key = `${payload.toolCallId}:${annotationId}`;
  if (pendingAnnotationActions.has(key)) return;
  pendingAnnotationActions.add(key);
  toolActionError.value = "";
  const sequence = conversationSeq;
  const paperId = props.paperId;
  const conversationId = activeConversationId.value;
  try {
    await agentStore.resolveAnnotations({
      paperId,
      action,
      annotationIds: [annotationId],
      conversationId,
    });
    if (paperId === props.paperId) {
      if (sequence === conversationSeq) {
        setToolOutputStatus(payload.toolCallId, action === "keep" ? "confirmed" : "discarded");
      }
      emit("annotations-changed");
    }
  } catch (error) {
    if (paperId === props.paperId && sequence === conversationSeq) {
      toolActionError.value = t("agent.errors.resolveAnnotation", { error: errorMessage(error) });
    }
  } finally {
    pendingAnnotationActions.delete(key);
  }
}

function onKeepHighlight(payload: AgentHighlightActionPayload): void {
  void resolveHighlight(payload, "keep");
}

function onDiscardHighlight(payload: AgentHighlightActionPayload): void {
  void resolveHighlight(payload, "discard");
}

function handleChunkSideEffects(chunk: AgentStreamChunk, seenToolOutputs: Set<string>): void {
  if (chunk.type !== "tool-output-available" || seenToolOutputs.has(chunk.toolCallId)) return;
  seenToolOutputs.add(chunk.toolCallId);
  if (chunk.toolName === "focus_pdf") {
    const target = parseFocusPdfOutput(chunk.output);
    if (target) emit("focus-pdf", target);
    return;
  }
  if (chunk.toolName === "highlight_passage") {
    emit("annotations-changed");
  }
}

function reconcileConversationAfterRun(expectedConversationId: string | null): void {
  if (!expectedConversationId) return;
  void agentStore.refreshConversations(true).then(() => {
    if (activeConversationId.value !== expectedConversationId) return;
    if (!agentStore.conversationsLoaded || agentStore.conversationsError) return;
    if (!agentStore.conversations.some((conversation) => conversation.id === expectedConversationId)) {
      activeConversationId.value = null;
      activeConversationPaperId.value = null;
      activeConversationAttachmentId.value = null;
    }
  });
}

async function onSend(payload: AgentComposerSubmitPayload): Promise<void> {
  const text = payload.text.trim();
  if (busy.value || conversationLoading.value || !text) return;
  if (!props.paperId) {
    runError.value = t("agent.errors.missingPaper");
    return;
  }
  if (isForeignConversation.value) {
    runError.value = t(
      conversationMismatch.value === "attachment"
        ? "agent.errors.foreignAttachment"
        : "agent.errors.foreignPaper",
    );
    return;
  }
  const runPaperId = props.paperId;
  const runAttachmentId = normalizeOptionalId(props.attachmentId);
  conversationError.value = "";
  runError.value = "";
  snapshotError.value = "";
  toolActionError.value = "";
  clearMessageHighlight();

  const userMessage = createUserMessage(text, [], { createdAt: new Date().toISOString() });
  const nextMessages = [...messages.value, userMessage];
  messages.value = nextMessages;
  draft.value = "";

  const controller = new AbortController();
  const token = ++runCounter;
  activeRunToken = token;
  runController = controller;
  busy.value = true;
  runId.value = null;
  let runStarted = false;
  let terminalReceived = false;
  const seenToolOutputs = new Set<string>();

  const request: AgentTauriRunRequest = {
    ...(activeConversationId.value ? { conversationId: activeConversationId.value } : {}),
    message: userMessage,
    messages: serializeConversationForStorage(nextMessages),
    reasoning: payload.reasoning,
    context: buildContext(),
  };

  try {
    await transport.startRun(request, {
      signal: controller.signal,
      onChunk: (chunk) => {
        if (token !== activeRunToken) return;
        if (chunk.type === "run-start") {
          runStarted = true;
          runId.value = chunk.runId;
          activeConversationId.value = chunk.conversationId;
          activeConversationPaperId.value = runPaperId;
          activeConversationAttachmentId.value = runAttachmentId;
          runError.value = "";
        }
        if (chunk.type === "finish" || chunk.type === "error") terminalReceived = true;
        messages.value = reduceAgentStream(messages.value, chunk);
        handleChunkSideEffects(chunk, seenToolOutputs);
      },
      onSnapshotRequest: (requestChunk) => {
        if (token !== activeRunToken) return null;
        snapshotError.value = "";
        return props.captureSnapshot ? props.captureSnapshot(requestChunk) : null;
      },
      onSnapshotError: (error) => {
        if (token !== activeRunToken) return;
        snapshotError.value = t("agent.errors.snapshotFailed", { error: errorMessage(error) });
      },
    });
    if (token !== activeRunToken) return;
    if (runStarted && !terminalReceived && !controller.signal.aborted) {
      finalizeLocalStreaming("stop");
    }
  } catch (error) {
    if (token !== activeRunToken) return;
    if (controller.signal.aborted || isAbortError(error)) {
      if (runStarted) finalizeLocalStreaming("cancelled");
      return;
    }
    const message = errorMessage(error);
    if (runStarted && !terminalReceived) {
      messages.value = reduceAgentStream(messages.value, {
        type: "error",
        errorText: message,
        category: "client",
      });
    } else if (!runStarted) {
      runError.value = t("agent.errors.runFailed", { error: message });
    }
  } finally {
    if (token === activeRunToken) {
      activeRunToken = 0;
      busy.value = false;
      runId.value = null;
      runController = null;
      if (runStarted || activeConversationId.value) {
        reconcileConversationAfterRun(activeConversationId.value);
      }
    }
  }
}

watch(() => props.pageIndex, () => {
  pageContextDismissed.value = false;
});

watch(selectionKey, () => {
  selectionContextDismissed.value = false;
});

onMounted(() => {
  void agentStore.ensureConversations();
});

onBeforeUnmount(() => {
  if (searchTimer !== null) window.clearTimeout(searchTimer);
  if (highlightTimer !== null) window.clearTimeout(highlightTimer);
  conversationSeq += 1;
  searchSeq += 1;
  clearMessageHighlight();
  cancelActiveRun(false);
});
</script>

<template>
  <section ref="panelRoot" class="agent-panel">
    <header class="agent-panel__header">
      <div class="agent-panel__heading">
        <span class="agent-panel__mark" aria-hidden="true">
          <AppIcon name="sparkles" />
        </span>
        <div class="agent-panel__title-group">
          <h2 class="agent-panel__title">{{ t("agent.panel.title") }}</h2>
          <span class="agent-panel__subtitle">{{ pageChipLabel }}</span>
        </div>
      </div>
      <div class="agent-panel__actions">
        <IconButton
          icon="plus"
          class="agent-panel__new"
          :label="uiLabels.newConversation"
          :tooltip="uiLabels.newConversation"
          @click="startNewConversation"
        />
        <IconButton
          class="agent-panel__history-toggle"
          :label="uiLabels.historyLabel"
          :tooltip="uiLabels.historyLabel"
          :active="historyOpen"
          :aria-expanded="historyOpen ? 'true' : 'false'"
          @click="toggleHistory"
        >
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <circle cx="12" cy="12" r="9" />
            <path d="M12 7v5l3.5 2" />
          </svg>
        </IconButton>
        <IconButton
          icon="x"
          class="agent-panel__close"
          :label="t('agent.panel.close')"
          :tooltip="t('agent.panel.close')"
          @click="emit('close')"
        />
      </div>
    </header>

    <div v-if="panelAlert" class="agent-panel__alert" role="alert">
      <span class="agent-panel__alert-text">{{ panelAlert }}</span>
      <button
        type="button"
        class="agent-panel__alert-close"
        :aria-label="t('agent.panel.dismissError')"
        :title="t('agent.panel.dismissError')"
        @click="dismissAlerts"
      >×</button>
    </div>

    <div class="agent-panel__body">
      <AgentConversation
        :messages="messages"
        :busy="busy"
        :labels="uiLabels"
        :tool-titles="toolTitles"
        @keep="onKeepHighlight"
        @discard="onDiscardHighlight"
      >
        <template #composer>
          <div v-if="isForeignConversation" class="agent-panel__foreign-note" role="status">
            <span class="agent-panel__foreign-note-text">
              {{ t(conversationMismatch === "attachment" ? "agent.errors.foreignAttachment" : "agent.errors.foreignPaper") }}
            </span>
            <button
              type="button"
              class="agent-panel__foreign-note-action"
              @click="startNewConversation"
            >
              {{ uiLabels.newConversation }}
            </button>
          </div>
          <AgentComposer
            v-model="draft"
            v-model:reasoning="reasoning"
            :contexts="contexts"
            :labels="uiLabels"
            :busy="busy"
            :disabled="composerDisabled"
            :max-rows="6"
            @send="onSend"
            @stop="stopRun"
            @remove-context="removeContext"
          />
        </template>
      </AgentConversation>

      <div v-if="conversationLoading" class="agent-panel__loading" role="status">
        {{ t("agent.panel.loadingConversation") }}
      </div>

      <Transition name="agent-history">
        <div v-if="historyOpen" class="agent-panel__history-layer">
          <button
            type="button"
            class="agent-panel__history-backdrop"
            :aria-label="uiLabels.historyLabel"
            @click="closeHistory"
          />
          <div class="agent-panel__history-drawer">
            <p v-if="historyError" class="agent-panel__history-error" role="alert">
              {{ historySearch.trim() ? t("agent.history.searchError", { error: historyError }) : t("agent.history.error", { error: historyError }) }}
            </p>
            <div class="agent-panel__history-content">
              <AgentHistoryPanel
                :conversations="historyItems"
                :active-conversation-id="activeHistoryItemId"
                :loading="historyLoading"
                :labels="uiLabels"
                :search-query="historySearch"
                :title="t('agent.history.title')"
                :locale="locale"
                :filter-locally="false"
                @select="selectHistoryItem"
                @new="startNewConversation"
                @search="onHistorySearch"
                @update:search-query="historySearch = $event"
              />
            </div>
          </div>
        </div>
      </Transition>
    </div>
  </section>
</template>

<style scoped>
.agent-panel {
  --agent-bg: var(--paper);
  --agent-surface: var(--surface-subtle);
  --agent-surface-hover: var(--surface-hover);
  --agent-text: var(--ink);
  --agent-muted: var(--muted);
  --agent-border: var(--line);
  --agent-accent: var(--accent);
  --agent-accent-hover: color-mix(in srgb, var(--accent) 84%, var(--bg));
  --agent-accent-contrast: var(--paper);
  --agent-accent-soft: var(--accent-soft);
  --agent-accent-soft-strong: color-mix(in srgb, var(--accent) 16%, transparent);
  --agent-warning: var(--amber);
  --agent-warning-soft: var(--amber-soft);
  --agent-danger: var(--red);
  --agent-danger-soft: var(--red-soft);
  --agent-success: #15803d;
  --agent-success-soft: rgba(21, 128, 61, 0.12);
  --agent-code-bg: var(--surface-subtle);
  --agent-radius: 10px;
  --agent-radius-sm: 6px;
  --agent-shadow: 0 12px 30px rgba(15, 23, 42, 0.18);
  --agent-scrollbar-thumb: var(--scrollbar-thumb);
  --agent-font: var(--sans);
  --agent-mono: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;

  position: relative;
  display: flex;
  flex-direction: column;
  width: 100%;
  height: 100%;
  min-width: 0;
  min-height: 0;
  overflow: hidden;
  border-left: 1px solid var(--line);
  background: var(--paper);
  color: var(--ink);
  font-family: var(--sans);
}

:global(:root[data-theme="dark"]) .agent-panel {
  --agent-success: #6ee7a8;
  --agent-success-soft: rgba(34, 197, 94, 0.16);
}

.agent-panel *,
.agent-panel *::before,
.agent-panel *::after {
  box-sizing: border-box;
}

.agent-panel__header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  flex: none;
  min-height: 44px;
  padding: 6px 8px 6px 12px;
  border-bottom: 1px solid var(--line);
  background: var(--paper);
}

.agent-panel__heading {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.agent-panel__mark {
  display: grid;
  place-items: center;
  width: 22px;
  height: 22px;
  flex: none;
  border-radius: 6px;
  background: var(--accent-soft);
  color: var(--blue);
  font-size: 13px;
}

.agent-panel__mark :deep(.icon-svg) {
  width: 14px;
  height: 14px;
}

.agent-panel__title-group {
  display: grid;
  gap: 1px;
  min-width: 0;
}

.agent-panel__title {
  margin: 0;
  overflow: hidden;
  font-size: 13px;
  font-weight: 700;
  line-height: 1.25;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent-panel__subtitle {
  color: var(--muted);
  font-size: 10.5px;
  line-height: 1.2;
  white-space: nowrap;
}

.agent-panel__actions {
  display: flex;
  align-items: center;
  gap: 2px;
  flex: none;
}

.agent-panel__history-toggle svg {
  width: 16px;
  height: 16px;
}

.agent-panel__alert {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  flex: none;
  padding: 7px 10px 7px 12px;
  border-bottom: 1px solid var(--line);
  background: var(--red-soft);
  color: var(--red);
  font-size: 11.5px;
  line-height: 1.45;
}

.agent-panel__alert-text {
  flex: 1;
  min-width: 0;
  overflow-wrap: anywhere;
}

.agent-panel__alert-close {
  display: grid;
  place-items: center;
  width: 20px;
  height: 20px;
  flex: none;
  padding: 0;
  border: 0;
  border-radius: 50%;
  background: transparent;
  color: inherit;
  font: inherit;
  font-size: 14px;
  line-height: 1;
  cursor: pointer;
}

.agent-panel__alert-close:hover {
  background: color-mix(in srgb, currentColor 14%, transparent);
}

.agent-panel__body {
  position: relative;
  flex: 1;
  min-width: 0;
  min-height: 0;
  overflow: hidden;
}

.agent-panel__body > :deep(.agent-conversation) {
  height: 100%;
}

.agent-panel__loading {
  position: absolute;
  inset: 0;
  z-index: 12;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 16px;
  background: color-mix(in srgb, var(--paper) 78%, transparent);
  color: var(--muted);
  font-size: 12px;
  backdrop-filter: blur(1px);
}

.agent-panel__foreign-note {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-bottom: 8px;
  padding: 7px 9px;
  border: 1px solid color-mix(in srgb, var(--amber) 34%, var(--line));
  border-radius: 8px;
  background: var(--amber-soft);
  color: var(--amber);
  font-size: 11.5px;
  line-height: 1.4;
}

.agent-panel__foreign-note-text {
  flex: 1;
  min-width: 0;
  overflow-wrap: anywhere;
}

.agent-panel__foreign-note-action {
  flex: none;
  padding: 3px 7px;
  border: 1px solid currentColor;
  border-radius: 6px;
  background: transparent;
  color: inherit;
  font: inherit;
  font-weight: 600;
  white-space: nowrap;
  cursor: pointer;
}

.agent-panel__foreign-note-action:hover {
  background: color-mix(in srgb, currentColor 12%, transparent);
}

.agent-panel__history-layer {
  position: absolute;
  inset: 0;
  z-index: 20;
  display: flex;
}

.agent-panel__history-backdrop {
  position: absolute;
  inset: 0;
  padding: 0;
  border: 0;
  background: rgba(15, 23, 42, 0.18);
  cursor: default;
}

.agent-panel__history-drawer {
  position: relative;
  z-index: 1;
  display: flex;
  flex-direction: column;
  width: min(300px, 90%);
  max-width: 100%;
  height: 100%;
  overflow: hidden;
  border-right: 1px solid var(--line);
  background: var(--paper);
  box-shadow: 10px 0 24px rgba(15, 23, 42, 0.12);
}

.agent-panel__history-error {
  flex: none;
  margin: 8px 10px 0;
  padding: 7px 9px;
  border-radius: 6px;
  background: var(--red-soft);
  color: var(--red);
  font-size: 11px;
  line-height: 1.4;
  overflow-wrap: anywhere;
}

.agent-panel__history-content {
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.agent-panel__history-content > :deep(.agent-history) {
  height: 100%;
}

.agent-panel :deep(.agent-message.is-search-highlight) {
  border-radius: 8px;
  background: var(--selection-bg);
  box-shadow: 0 0 0 1px color-mix(in srgb, var(--blue) 55%, transparent);
  transition: background 160ms ease, box-shadow 160ms ease;
}

.agent-history-enter-active,
.agent-history-leave-active {
  transition: opacity 140ms ease;
}

.agent-history-enter-active .agent-panel__history-drawer,
.agent-history-leave-active .agent-panel__history-drawer {
  transition: transform 160ms ease;
}

.agent-history-enter-from,
.agent-history-leave-to {
  opacity: 0;
}

.agent-history-enter-from .agent-panel__history-drawer,
.agent-history-leave-to .agent-panel__history-drawer {
  transform: translateX(-10px);
}

@media (prefers-reduced-motion: reduce) {
  .agent-history-enter-active,
  .agent-history-leave-active,
  .agent-history-enter-active .agent-panel__history-drawer,
  .agent-history-leave-active .agent-panel__history-drawer,
  .agent-panel :deep(.agent-message.is-search-highlight) {
    transition: none;
  }
}
</style>
