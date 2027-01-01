<script lang="ts">
const settingsRefreshByStore = new WeakMap<object, Promise<void>>();
</script>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, watch } from "vue";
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
  AgentHistoryPanel,
  type AgentArtifactSavePayload,
  type AgentComposerContext,
  type AgentComposerModelOption,
  type AgentComposerSubmitPayload,
  type AgentConversationSummary,
  type AgentHighlightActionPayload,
  type AgentSourceFocusPayload,
  type AgentSourceFocusTarget,
  type AgentUiLabels,
  formatAgentMessageClock,
  resolveAgentUiLabels,
} from "@dailypaper/agent-ui-vue";
import { errorMessage } from "../../domain";
import { useAgentStore } from "../../stores/agent";
import { useConfirmStore } from "../../stores/confirm";
import { useContentStore } from "../../stores/content";
import { useSettingsStore } from "../../stores/settings";
import { useUiStore } from "../../stores/ui";
import {
  onAgentFollowUpQuestionsReady,
  saveAgentArtifactWithDialog,
  type AgentFollowUpQuestionsReadyEvent,
  type AgentConversationUserMessage,
  type AgentResolveAction,
  type AgentResetMemoriesParams,
  type AgentSearchHit,
} from "../../services/agent";
import {
  agentContextIsCompressing,
  agentContextMemoryEnabled,
  normalizeAgentCompaction,
  normalizeAgentCompactions,
  type AgentCompactionCheckpoint,
  type AgentMemoryRecord,
  type AgentMemoryScopeFilter,
  type AgentMemorySearchQuery,
} from "../../types/agentContext";
import type { AiProvider } from "../../types/api";
import IconButton from "../ui/IconButton.vue";
import AgentCompactionCard from "./AgentCompactionCard.vue";
import AgentContextMeter from "./AgentContextMeter.vue";
import AgentContextPanel from "./AgentContextPanel.vue";
import AgentMessageFeed from "./AgentMessageFeed.vue";

interface AgentPanelSelection {
  quote?: string;
  pageIndex?: number;
  rect?: AgentSnapshotRect;
}

interface FocusPdfPayload extends AgentSourceFocusTarget {
  zoom?: number;
  targets?: AgentSourceFocusTarget[];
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
  fullscreen?: boolean;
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
  fullscreen: false,
  captureSnapshot: undefined,
  labels: () => ({}),
});

const emit = defineEmits<{
  (event: "close"): void;
  (event: "toggle-fullscreen"): void;
  (event: "focus-pdf", payload: FocusPdfPayload): void;
  (event: "annotations-changed"): void;
}>();

const { t, locale } = useI18n();
const agentStore = useAgentStore();
const confirmDialog = useConfirmStore();
const content = useContentStore();
const settingsStore = useSettingsStore();
const ui = useUiStore();
const transport = createTauriAgentTransport();
const AGENT_MODEL_STORAGE_KEY = "dailypaper.agentModel";
const AGENT_PROVIDER_STORAGE_KEY = "dailypaper.agentProviderId";
const AGENT_FULLSCREEN_COLUMN_STORAGE_KEY = "dailypaper.agentFullscreenColumnWidth";
const AGENT_FULLSCREEN_COLUMN_DEFAULT_WIDTH = 748;
const AGENT_FULLSCREEN_COLUMN_MIN_WIDTH = 320;
const AGENT_FULLSCREEN_COLUMN_MAX_WIDTH = 1200;
const AGENT_CONVERSATION_PAGE_SIZE = 40;

function storedAgentModel(): string {
  try {
    return window.localStorage.getItem(AGENT_MODEL_STORAGE_KEY)?.trim() ?? "";
  } catch {
    return "";
  }
}

function storedAgentProviderId(): string {
  try {
    return window.localStorage.getItem(AGENT_PROVIDER_STORAGE_KEY)?.trim() ?? "";
  } catch {
    return "";
  }
}

function clampFullscreenColumnWidth(value: number): number {
  return Math.min(
    AGENT_FULLSCREEN_COLUMN_MAX_WIDTH,
    Math.max(AGENT_FULLSCREEN_COLUMN_MIN_WIDTH, Math.round(value)),
  );
}

function storedFullscreenColumnWidth(): number {
  try {
    const raw = window.localStorage.getItem(AGENT_FULLSCREEN_COLUMN_STORAGE_KEY);
    if (!raw?.trim()) return AGENT_FULLSCREEN_COLUMN_DEFAULT_WIDTH;
    const stored = Number(raw);
    if (Number.isFinite(stored)) return clampFullscreenColumnWidth(stored);
  } catch {
    return AGENT_FULLSCREEN_COLUMN_DEFAULT_WIDTH;
  }
  return AGENT_FULLSCREEN_COLUMN_DEFAULT_WIDTH;
}

const panelRoot = ref<HTMLElement | null>(null);
const messages = shallowRef<AgentUIMessage[]>([]);
const getMessages = (): AgentUIMessage[] => messages.value;
const activeConversationId = ref<string | null>(null);
const activeConversationPaperId = ref<string | null>(null);
const activeConversationTitle = ref("");
const titleRenaming = ref(false);
const titleDraft = ref("");
const titleSaving = ref(false);
const titleRenameError = ref("");
const historyActionError = ref("");
const titleInput = ref<HTMLInputElement | null>(null);
const conversationLoading = ref(false);
const conversationLoadingOlder = ref(false);
const conversationHasMore = ref(false);
const conversationError = ref("");
const draft = ref("");
const selectedProviderId = ref(storedAgentProviderId());
const selectedModel = ref(storedAgentModel());
const fullscreenColumnWidth = ref(storedFullscreenColumnWidth());
const reasoning = ref<AgentReasoningEffort>("medium");
const busy = ref(false);
const runId = ref<string | null>(null);
const runError = ref("");
const snapshotError = ref("");
const toolActionError = ref("");
const historyOpen = ref(false);
const outlineOpen = ref(false);
const outlineItems = ref<AgentConversationUserMessage[]>([]);
const outlineLoading = ref(false);
const outlineError = ref("");
const historySearch = ref("");
const searchHits = ref<AgentSearchHit[]>([]);
const searchLoading = ref(false);
const searchError = ref("");
const highlightedMessageId = ref<string | null>(null);
const pageContextDismissed = ref(false);
const selectionContextDismissed = ref(false);
const composerRef = ref<{ focusInput: () => void } | null>(null);
const pendingFollowUpEvents = new Map<string, string[]>();
const contextPanelOpen = ref(false);
const compactNotice = ref<string | null>(null);
const memoryResetting = ref(false);
const compactions = ref<AgentCompactionCheckpoint[]>([]);
const compactionOpenMap = ref<Record<string, boolean>>({});
const streamCompacting = ref(false);

let runCounter = 0;
let activeRunToken = 0;
let runController: AbortController | null = null;
let streamCompactionSetStore = false;
let conversationSeq = 0;
let searchSeq = 0;
let outlineSeq = 0;
let searchTimer: number | null = null;
let highlightTimer: number | null = null;
let highlightedElement: HTMLElement | null = null;
const pendingAnnotationActions = new Set<string>();
const MAX_PENDING_FOLLOW_UP_EVENTS = 32;

const STREAM_FLUSH_INTERVAL_MS = 32;
let pendingStreamChunks: AgentStreamChunk[] = [];
let pendingStreamToken = 0;
let streamFlushTimer: number | null = null;

function persistFullscreenColumnWidth(): void {
  try {
    window.localStorage.setItem(
      AGENT_FULLSCREEN_COLUMN_STORAGE_KEY,
      String(fullscreenColumnWidth.value),
    );
  } catch {
    return;
  }
}

function onFullscreenColumnWidthChange(width: number): void {
  if (!Number.isFinite(width)) return;
  fullscreenColumnWidth.value = clampFullscreenColumnWidth(width);
  persistFullscreenColumnWidth();
}

function resetFullscreenColumnWidth(): void {
  fullscreenColumnWidth.value = AGENT_FULLSCREEN_COLUMN_DEFAULT_WIDTH;
  persistFullscreenColumnWidth();
}

function isDeltaStreamChunk(chunk: AgentStreamChunk): boolean {
  return chunk.type === "text-delta"
    || chunk.type === "reasoning-delta"
    || chunk.type === "tool-input-delta";
}

function appendPendingStreamChunk(chunk: AgentStreamChunk): void {
  const last = pendingStreamChunks[pendingStreamChunks.length - 1];
  if (last?.type === "text-delta" && chunk.type === "text-delta" && last.id === chunk.id) {
    pendingStreamChunks[pendingStreamChunks.length - 1] = {
      type: "text-delta",
      id: chunk.id,
      delta: (last.delta ?? last.text ?? "") + (chunk.delta ?? chunk.text ?? ""),
    };
    return;
  }
  if (last?.type === "reasoning-delta" && chunk.type === "reasoning-delta" && last.id === chunk.id) {
    pendingStreamChunks[pendingStreamChunks.length - 1] = {
      type: "reasoning-delta",
      id: chunk.id,
      delta: (last.delta ?? last.text ?? "") + (chunk.delta ?? chunk.text ?? ""),
    };
    return;
  }
  if (
    last?.type === "tool-input-delta"
    && chunk.type === "tool-input-delta"
    && last.toolCallId === chunk.toolCallId
  ) {
    pendingStreamChunks[pendingStreamChunks.length - 1] = {
      type: "tool-input-delta",
      toolCallId: chunk.toolCallId,
      delta: last.delta + chunk.delta,
    };
    return;
  }
  pendingStreamChunks.push(chunk);
}

function flushPendingStreamChunks(token?: number): void {
  if (streamFlushTimer !== null) {
    window.clearTimeout(streamFlushTimer);
    streamFlushTimer = null;
  }
  if (!pendingStreamChunks.length) return;
  if (token !== undefined && pendingStreamToken !== token) {
    pendingStreamChunks = [];
    return;
  }
  const chunks = pendingStreamChunks;
  pendingStreamChunks = [];
  let next = messages.value;
  for (const chunk of chunks) next = reduceAgentStream(next, chunk);
  messages.value = next;
}

function enqueueStreamChunk(chunk: AgentStreamChunk, token: number): void {
  if (!isDeltaStreamChunk(chunk)) {
    flushPendingStreamChunks(token);
    messages.value = reduceAgentStream(messages.value, chunk);
    return;
  }
  if (pendingStreamToken !== token) {
    if (streamFlushTimer !== null) {
      window.clearTimeout(streamFlushTimer);
      streamFlushTimer = null;
    }
    pendingStreamChunks = [];
    pendingStreamToken = token;
  }
  appendPendingStreamChunk(chunk);
  if (streamFlushTimer === null) {
    streamFlushTimer = window.setTimeout(() => {
      streamFlushTimer = null;
      if (pendingStreamToken !== activeRunToken) {
        pendingStreamChunks = [];
        return;
      }
      flushPendingStreamChunks(token);
    }, STREAM_FLUSH_INTERVAL_MS);
  }
}

const uiLabels = computed<Partial<AgentUiLabels>>(() => ({
  conversationLabel: t("agent.ui.conversationLabel"),
  emptyTitle: t("agent.ui.emptyTitle"),
  emptyDescription: t("agent.ui.emptyDescription"),
  streaming: t("agent.ui.streaming"),
  running: t("agent.ui.running"),
  runningWithDuration: t("agent.ui.runningWithDuration", { duration: "{duration}" }),
  roleUser: t("agent.ui.roleUser"),
  roleAssistant: t("agent.ui.roleAssistant"),
  roleSystem: t("agent.ui.roleSystem"),
  clockMonthDay: t("agent.ui.clockMonthDay", { month: "{month}", day: "{day}" }),
  clockYearMonthDay: t("agent.ui.clockYearMonthDay", {
    year: "{year}",
    month: "{month}",
    day: "{day}",
  }),
  durationLabel: t("agent.ui.durationLabel", { duration: "{duration}" }),
  durationSeconds: t("agent.ui.durationSeconds", { seconds: "{seconds}" }),
  durationMinutes: t("agent.ui.durationMinutes", { minutes: "{minutes}", seconds: "{seconds}" }),
  durationHours: t("agent.ui.durationHours", {
    hours: "{hours}",
    minutes: "{minutes}",
    seconds: "{seconds}",
  }),
  usageLabel: t("agent.ui.usageLabel", { tokens: "{tokens}" }),
  tokenCount: t("agent.ui.tokenCount", { count: "{count}" }),
  usageInput: t("agent.ui.usageInput", { tokens: "{tokens}" }),
  usageOutput: t("agent.ui.usageOutput", { tokens: "{tokens}" }),
  usageReasoning: t("agent.ui.usageReasoning", { tokens: "{tokens}" }),
  usageCacheRead: t("agent.ui.usageCacheRead", { tokens: "{tokens}" }),
  usageCacheWrite: t("agent.ui.usageCacheWrite", { tokens: "{tokens}" }),
  usageModel: t("agent.ui.usageModel", { model: "{model}" }),
  usageDialogTitle: t("agent.ui.usageDialogTitle"),
  usageModelLabel: t("agent.ui.usageModelLabel"),
  usageCacheHitLabel: t("agent.ui.usageCacheHitLabel"),
  usageCacheHitRate: t("agent.ui.usageCacheHitRate", { percent: "{percent}" }),
  usageUncachedInputLabel: t("agent.ui.usageUncachedInputLabel"),
  usageCachedInputLabel: t("agent.ui.usageCachedInputLabel"),
  usageCacheWriteLabel: t("agent.ui.usageCacheWriteLabel"),
  usageOutputLabel: t("agent.ui.usageOutputLabel"),
  usageReasoningInline: t("agent.ui.usageReasoningInline", { tokens: "{tokens}" }),
  reasoningTitle: t("agent.ui.reasoningTitle"),
  reasoningStreamingTitle: t("agent.ui.reasoningStreamingTitle"),
  fileLabel: t("agent.ui.fileLabel"),
  sourceLabel: t("agent.ui.sourceLabel"),
  sourceKindPage: t("agent.ui.sourceKindPage"),
  sourceKindPassage: t("agent.ui.sourceKindPassage"),
  sourceKindFigure: t("agent.ui.sourceKindFigure"),
  sourceKindSnapshot: t("agent.ui.sourceKindSnapshot"),
  sourceKindCitation: t("agent.ui.sourceKindCitation"),
  sourcePage: t("agent.ui.sourcePage", { page: "{page}" }),
  sourceJump: t("agent.ui.sourceJump", { page: "{page}" }),
  sourceJumpFigure: t("agent.ui.sourceJumpFigure", { page: "{page}" }),
  sourceJumpPassage: t("agent.ui.sourceJumpPassage", { page: "{page}" }),
  sourceOpenExternal: t("agent.ui.sourceOpenExternal"),
  citationJump: t("agent.ui.citationJump", { page: "{page}" }),
  citationJumpFigure: t("agent.ui.citationJumpFigure", { figure: "{figure}", page: "{page}" }),
  citationJumpFigureNoPage: t("agent.ui.citationJumpFigureNoPage", { figure: "{figure}" }),
  citationJumpPassage: t("agent.ui.citationJumpPassage", { page: "{page}" }),
  citationJumpMultiple: t("agent.ui.citationJumpMultiple", { count: "{count}" }),
  svgPreview: t("agent.ui.svgPreview"),
  svgSource: t("agent.ui.svgSource"),
  svgGenerating: t("agent.ui.svgGenerating"),
  svgFullscreen: t("agent.ui.svgFullscreen"),
  htmlPreview: t("agent.ui.htmlPreview"),
  htmlSource: t("agent.ui.htmlSource"),
  htmlGenerating: t("agent.ui.htmlGenerating"),
  htmlFullscreen: t("agent.ui.htmlFullscreen"),
  htmlFullscreenClose: t("agent.ui.htmlFullscreenClose"),
  artifactFitHeight: t("agent.ui.artifactFitHeight"),
  artifactRestoreHeight: t("agent.ui.artifactRestoreHeight"),
  artifactResizeHeight: t("agent.ui.artifactResizeHeight"),
  blockCollapse: t("agent.ui.blockCollapse"),
  blockExpand: t("agent.ui.blockExpand"),
  processCompleted: t("agent.ui.processCompleted"),
  processStepCount: t("agent.ui.processStepCount", { count: "{count}" }),
  processShow: t("agent.ui.processShow"),
  processHide: t("agent.ui.processHide"),
  sectionReading: t("agent.ui.sectionReading", { section: "{section}" }),
  sectionRead: t("agent.ui.sectionRead", { section: "{section}" }),
  sectionPages: t("agent.ui.sectionPages", { pages: "{pages}" }),
  sectionReadMeta: t("agent.ui.sectionReadMeta", { pages: "{pages}", count: "{count}" }),
  sectionShowDetails: t("agent.ui.sectionShowDetails"),
  sectionHideDetails: t("agent.ui.sectionHideDetails"),
  sectionUntitled: t("agent.ui.sectionUntitled"),
  imageZoom: t("agent.ui.imageZoom"),
  imageZoomClose: t("agent.ui.imageZoomClose"),
  imageZoomIn: t("agent.ui.imageZoomIn"),
  imageZoomOut: t("agent.ui.imageZoomOut"),
  imageZoomReset: t("agent.ui.imageZoomReset"),
  copy: t("agent.ui.copy"),
  copied: t("agent.ui.copied"),
  copyFailed: t("agent.ui.copyFailed"),
  downloadSvg: t("agent.ui.downloadSvg"),
  downloadHtml: t("agent.ui.downloadHtml"),
  conversationResize: t("agent.ui.conversationResize"),
  followUpTitle: t("agent.ui.followUpTitle"),
  followUpHint: t("agent.ui.followUpHint"),
  scrollToBottom: t("agent.ui.scrollToBottom"),
  loadOlder: t("agent.ui.loadOlder"),
  loadingOlder: t("agent.ui.loadingOlder"),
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
  toolPendingHighlightJump: t("agent.ui.toolPendingHighlightJump"),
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
  modelLabel: t("agent.ui.modelLabel"),
  modelSelect: t("agent.ui.modelSelect", { model: "{model}" }),
  modelSearchPlaceholder: t("agent.ui.modelSearchPlaceholder"),
  modelSearchClear: t("agent.ui.modelSearchClear"),
  modelSearchNoResults: t("agent.ui.modelSearchNoResults"),
  reasoningLabel: t("agent.ui.reasoningLabel"),
  reasoningOff: t("agent.ui.reasoningOff"),
  reasoningLow: t("agent.ui.reasoningLow"),
  reasoningMedium: t("agent.ui.reasoningMedium"),
  reasoningHigh: t("agent.ui.reasoningHigh"),
  contextLabel: t("agent.ui.contextLabel"),
  removeContext: t("agent.ui.removeContext", { label: "{label}" }),
  historyLabel: t("agent.ui.historyLabel"),
  newConversation: t("agent.ui.newConversation"),
  outlineLabel: t("agent.ui.outlineLabel"),
  outlineTitle: t("agent.ui.outlineTitle"),
  outlineEmpty: t("agent.ui.outlineEmpty"),
  outlineLoading: t("agent.ui.outlineLoading"),
  outlineError: t("agent.ui.outlineError", { error: "{error}" }),
  outlineJump: t("agent.ui.outlineJump"),
  historySearchPlaceholder: t("agent.ui.historySearchPlaceholder"),
  historyClearSearch: t("agent.ui.historyClearSearch"),
  historyEmpty: t("agent.ui.historyEmpty"),
  historyNoResults: t("agent.ui.historyNoResults"),
  historyLoading: t("agent.ui.historyLoading"),
  historyUntitled: t("agent.ui.historyUntitled"),
  historyMessageCount: t("agent.ui.historyMessageCount", { count: "{count}" }),
  renameConversation: t("agent.ui.renameConversation"),
  renamePlaceholder: t("agent.ui.renamePlaceholder"),
  renameSave: t("agent.ui.renameSave"),
  renameCancel: t("agent.ui.renameCancel"),
  deleteConversation: t("agent.ui.deleteConversation"),
  sidebarLabel: t("agent.ui.sidebarLabel"),
  sidebarCollapse: t("agent.ui.sidebarCollapse"),
  sidebarExpand: t("agent.ui.sidebarExpand"),
  sidebarResize: t("agent.ui.sidebarResize"),
  ...(props.labels ?? {}),
}));

async function onSaveArtifact(payload: AgentArtifactSavePayload): Promise<void> {
  const isSvg = payload.mediaType.toLowerCase().includes("svg");
  try {
    const saved = await saveAgentArtifactWithDialog(payload, {
      title: isSvg ? t("agent.ui.saveSvgTitle") : t("agent.ui.saveHtmlTitle"),
      filterName: isSvg ? "SVG" : "HTML",
    });
    if (saved) ui.showToast(t("agent.ui.artifactSaved"));
  } catch (error) {
    ui.showToast(t("agent.ui.artifactSaveFailed", { error: errorMessage(error) }), true);
  }
}

const toolTitles = computed<Record<string, string>>(() => Object.fromEntries(
  AGENT_TOOL_DESCRIPTOR_LIST.map((descriptor) => [descriptor.name, t(descriptor.labelKey)]),
));

const normalizedPageIndex = computed(() => {
  const value = Number.isFinite(props.pageIndex) ? Math.floor(props.pageIndex) : 0;
  return Math.max(0, value);
});

const pageChipLabel = computed(() => t("agent.context.page", { page: normalizedPageIndex.value + 1 }));

function providerModels(provider: AiProvider): string[] {
  const values = provider.models?.length
    ? provider.models
    : provider.model
      ? [provider.model]
      : [];
  const models: string[] = [];
  for (const value of values) {
    const model = value.trim();
    if (!model || models.includes(model)) continue;
    models.push(model);
  }
  return models;
}

const routableProviders = computed<AiProvider[]>(() => {
  const configured = settingsStore.providers.filter(
    (provider) => provider.configured && providerModels(provider).length > 0,
  );
  if (configured.length > 0) return configured;
  const active = settingsStore.activeProvider;
  return active && providerModels(active).length > 0 ? [active] : [];
});

const agentModelOptions = computed<AgentComposerModelOption[]>(() => {
  const options: AgentComposerModelOption[] = [];
  const seen = new Set<string>();
  for (const provider of routableProviders.value) {
    const providerId = provider.id.trim();
    if (!providerId) continue;
    const providerName = provider.name.trim() || providerId;
    for (const model of providerModels(provider)) {
      const key = `${providerId}\u0000${model}`;
      if (seen.has(key)) continue;
      seen.add(key);
      options.push({ providerId, providerName, model });
    }
  }
  return options;
});

function defaultAgentModelOption(): AgentComposerModelOption | undefined {
  const options = agentModelOptions.value;
  if (!options.length) return undefined;
  const activeProvider = settingsStore.activeProvider;
  if (activeProvider) {
    const activeOptions = options.filter((option) => option.providerId === activeProvider.id);
    if (activeOptions.length > 0) {
      const preferred = activeProvider.model.trim();
      return activeOptions.find((option) => option.model === preferred) ?? activeOptions[0];
    }
  }
  return options[0];
}

function syncSelectedModel(): void {
  const options = agentModelOptions.value;
  if (!options.length) return;
  const providerId = selectedProviderId.value.trim();
  const model = selectedModel.value.trim();
  let selected: AgentComposerModelOption | undefined;
  if (providerId) {
    selected = options.find((option) => (
      option.providerId === providerId && option.model === model
    ));
  } else if (model) {
    const activeProvider = settingsStore.activeProvider;
    if (activeProvider) {
      selected = options.find((option) => (
        option.providerId === activeProvider.id && option.model === model
      ));
    }
    if (!selected) selected = options.find((option) => option.model === model);
  }
  if (!selected) selected = defaultAgentModelOption();
  if (!selected) return;
  if (selectedProviderId.value !== selected.providerId) {
    selectedProviderId.value = selected.providerId;
  }
  if (selectedModel.value !== selected.model) {
    selectedModel.value = selected.model;
  }
}

watch(agentModelOptions, syncSelectedModel, { immediate: true });

watch([selectedProviderId, selectedModel], ([providerId, model]) => {
  try {
    const nextProvider = providerId.trim();
    if (nextProvider) window.localStorage.setItem(AGENT_PROVIDER_STORAGE_KEY, nextProvider);
    else window.localStorage.removeItem(AGENT_PROVIDER_STORAGE_KEY);
    const nextModel = model.trim();
    if (nextModel) window.localStorage.setItem(AGENT_MODEL_STORAGE_KEY, nextModel);
    else window.localStorage.removeItem(AGENT_MODEL_STORAGE_KEY);
  } catch {
    // Ignore unavailable persistence in restricted webview contexts.
  }
});

function onSelectModel(option: AgentComposerModelOption): void {
  selectedProviderId.value = option.providerId.trim();
  selectedModel.value = option.model.trim();
}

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
  || titleRenameError.value
  || historyActionError.value
));

function normalizeOptionalId(value: string | null | undefined): string | null {
  const trimmed = value?.trim();
  return trimmed ? trimmed : null;
}

const conversationMismatch = computed<"paper" | null>(() => {
  if (!activeConversationId.value) return null;
  const conversationPaperId = normalizeOptionalId(activeConversationPaperId.value);
  const currentPaperId = normalizeOptionalId(props.paperId);
  if (conversationPaperId && currentPaperId && conversationPaperId !== currentPaperId) {
    return "paper";
  }
  return null;
});

const isForeignConversation = computed(() => conversationMismatch.value !== null);

const composerDisabled = computed(() => (
  !props.paperId
  || conversationLoading.value
  || isForeignConversation.value
));

const memoryFeatureEnabled = computed(() => content.aiFeatures.agentMemory);
const memoryAccessEnabled = computed(() => (
  memoryFeatureEnabled.value
  && agentContextMemoryEnabled(agentStore.contextStatus) !== false
));

const contextCompressing = computed(() => (
  agentStore.compacting
  || streamCompacting.value
  || agentContextIsCompressing(agentStore.contextStatus)
));

const contextMeterVisible = computed(() => Boolean(
  activeConversationId.value || agentStore.contextStatus,
));

const contextMeterDisabled = computed(() => (
  conversationLoading.value
  || agentStore.contextStatusLoading
  || isForeignConversation.value
  || !activeConversationId.value
  || contextCompressing.value
));

const manualCompactDisabled = computed(() => (
  !activeConversationId.value
  || busy.value
  || conversationLoading.value
  || isForeignConversation.value
  || contextCompressing.value
));

const latestCompaction = computed<AgentCompactionCheckpoint | undefined>(() => (
  compactions.value.length > 0
    ? compactions.value[compactions.value.length - 1]
    : undefined
));

function sortCompactions(items: AgentCompactionCheckpoint[]): AgentCompactionCheckpoint[] {
  return items.slice().sort((a, b) => {
    const aIndex = typeof a.upToIndex === "number" ? a.upToIndex : Number.MAX_SAFE_INTEGER;
    const bIndex = typeof b.upToIndex === "number" ? b.upToIndex : Number.MAX_SAFE_INTEGER;
    if (aIndex !== bIndex) return aIndex - bIndex;
    return (a.createdAt ?? "").localeCompare(b.createdAt ?? "");
  });
}

function mergeCompactions(raw: unknown): void {
  const incoming = Array.isArray(raw)
    ? normalizeAgentCompactions(raw)
    : [normalizeAgentCompaction(raw)].filter(
      (item): item is AgentCompactionCheckpoint => item !== null,
    );
  if (!incoming.length) return;
  const next = compactions.value.slice();
  for (const checkpoint of incoming) {
    const index = next.findIndex((item) => item.id === checkpoint.id);
    if (index >= 0) next[index] = checkpoint;
    else next.push(checkpoint);
  }
  compactions.value = sortCompactions(next);
}

function replaceCompactions(raw: unknown): void {
  compactions.value = sortCompactions(normalizeAgentCompactions(raw));
  compactionOpenMap.value = {};
}

function clearCompactions(): void {
  compactions.value = [];
  compactionOpenMap.value = {};
}

function compactionOpenState(id: string): boolean | null {
  return compactionOpenMap.value[id] ?? null;
}

function onCompactionToggle(id: string, open: boolean): void {
  compactionOpenMap.value = { ...compactionOpenMap.value, [id]: open };
}

function beginStreamCompaction(): void {
  streamCompacting.value = true;
  streamCompactionSetStore = true;
  agentStore.compacting = true;
}

function endStreamCompaction(): void {
  streamCompacting.value = false;
  if (streamCompactionSetStore) {
    streamCompactionSetStore = false;
    agentStore.clearCompactionState();
  }
}

function clearStreamCompaction(): void {
  endStreamCompaction();
}

function handleContextStreamChunk(
  chunk: AgentStreamChunk,
  runProviderId: string,
  runModel: string,
): void {
  if (chunk.type === "context-status") {
    const activeId = activeConversationId.value?.trim() || null;
    const statusId = typeof chunk.status.conversationId === "string"
      ? chunk.status.conversationId.trim() || null
      : null;
    if (activeId && statusId && statusId !== activeId) return;
    const boundId = agentStore.contextStatusConversationId?.trim() || null;
    if (!activeId && boundId && statusId && statusId !== boundId) return;
    const status = agentStore.applyContextStatus(chunk.status, activeId ?? statusId);
    if (status && !agentContextIsCompressing(status)) endStreamCompaction();
    return;
  }
  if (chunk.type === "compaction-start") {
    if (
      activeConversationId.value
      && chunk.conversationId
      && chunk.conversationId !== activeConversationId.value
    ) {
      return;
    }
    beginStreamCompaction();
    return;
  }
  if (chunk.type === "compaction-end") {
    if (
      activeConversationId.value
      && chunk.conversationId
      && chunk.conversationId !== activeConversationId.value
    ) {
      return;
    }
    endStreamCompaction();
    agentStore.clearCompactionState();
    if (chunk.compaction) mergeCompactions(chunk.compaction);
    if (chunk.conversationId) {
      void agentStore.loadContextStatus(
        chunk.conversationId,
        runProviderId || undefined,
        runModel || undefined,
      );
    }
  }
}

function loadPanelMemories(conversationId: string | null): void {
  if (
    !memoryAccessEnabled.value
    || !contextPanelOpen.value
    || agentStore.memoriesLoading
  ) {
    return;
  }
  void agentStore.loadMemories(props.paperId, conversationId);
}

function openContextPanel(): void {
  if (contextMeterDisabled.value) return;
  contextPanelOpen.value = true;
  const conversationId = activeConversationId.value?.trim() || null;
  let statusPromise: Promise<unknown> | null = null;
  if (
    conversationId
    && !(agentStore.contextStatusLoading && agentStore.contextStatusConversationId === conversationId)
  ) {
    statusPromise = agentStore.loadContextStatus(
      conversationId,
      selectedProviderId.value.trim() || undefined,
      selectedModel.value.trim() || undefined,
    );
  }
  if (!memoryFeatureEnabled.value) return;
  if (agentStore.contextStatus || !statusPromise) {
    loadPanelMemories(conversationId);
    return;
  }
  void statusPromise.then(() => {
    if ((activeConversationId.value?.trim() || null) !== conversationId) return;
    loadPanelMemories(conversationId);
  });
}

async function onManualCompact(): Promise<void> {
  const conversationId = activeConversationId.value?.trim();
  if (!conversationId || manualCompactDisabled.value) return;
  const sequence = conversationSeq;
  compactNotice.value = null;
  const providerId = selectedProviderId.value.trim() || undefined;
  const model = selectedModel.value.trim() || undefined;
  const response = await agentStore.compactConversation(conversationId, providerId, model);
  if (!response || sequence !== conversationSeq || activeConversationId.value !== conversationId) {
    if (sequence === conversationSeq && activeConversationId.value === conversationId) {
      const failureDetail = agentStore.contextStatusError;
      agentStore.contextStatusError = "";
      compactNotice.value = failureDetail || t("agent.context.compactFailed");
    }
    return;
  }
  agentStore.contextStatusError = "";
  if (response.compaction) mergeCompactions(response.compaction);
  if (!response.ok || response.outcome !== "compacted") {
    compactNotice.value = compactionOutcomeNotice(response);
    return;
  }
  try {
    const detail = await agentStore.loadConversation(conversationId);
    if (sequence !== conversationSeq || activeConversationId.value !== conversationId) return;
    if (detail.compactions?.length) mergeCompactions(detail.compactions);
  } catch {
    // The compaction response already updated local state; reconciliation can retry later.
  }
}

function compactionOutcomeNotice(response: {
  outcome: string;
  message?: string;
  reason?: string;
}): string {
  const message = response.message?.trim();
  if (message) return message;
  const reason = response.reason?.trim().toLowerCase() || "";
  switch (reason) {
    case "below_threshold":
    case "skipped":
      return t("agent.context.compactSkipped");
    case "no_eligible_messages":
    case "noeligiblemessages":
      return t("agent.context.compactNoEligible");
    case "busy":
      return t("agent.context.compactBusy");
    case "cancelled":
    case "canceled":
      return t("agent.context.compactCancelled");
    case "failed":
      return t("agent.context.compactFailed");
  }
  switch (response.outcome) {
    case "busy":
      return t("agent.context.compactBusy");
    case "skipped":
      return t("agent.context.compactSkipped");
    case "noEligibleMessages":
      return t("agent.context.compactNoEligible");
    case "cancelled":
      return t("agent.context.compactCancelled");
    case "failed":
      return t("agent.context.compactFailed");
    default:
      return reason || t("agent.context.compactFailed");
  }
}

function onRetryContextStatus(): void {
  const conversationId = activeConversationId.value?.trim();
  if (!conversationId) return;
  const pending = agentStore.loadContextStatus(
    conversationId,
    selectedProviderId.value.trim() || undefined,
    selectedModel.value.trim() || undefined,
  );
  if (!memoryFeatureEnabled.value) return;
  void pending.then(() => {
    if ((activeConversationId.value?.trim() || null) !== conversationId) return;
    loadPanelMemories(conversationId);
  });
}

function memoryResetParams(conversationId: string | null): AgentResetMemoriesParams {
  const paperId = props.paperId.trim();
  const scope = agentStore.memoryScope;
  if (scope === "paper") {
    return { scope, scopeId: paperId, paperId };
  }
  if (scope === "conversation" && conversationId) {
    return { scope, scopeId: conversationId, conversationId };
  }
  if (scope === "user") {
    return { scope };
  }
  return {
    ...(paperId ? { paperId } : {}),
    ...(conversationId ? { conversationId } : {}),
  };
}

async function onResetMemory(): Promise<void> {
  if (!memoryAccessEnabled.value || memoryResetting.value) return;
  const conversationId = activeConversationId.value?.trim() || null;
  const sequence = conversationSeq;
  const confirmed = await confirmDialog.ask({
    title: t("agent.context.resetMemoryTitle"),
    message: t("agent.context.resetMemoryMessage"),
    confirmLabel: t("agent.context.resetMemoryConfirm"),
    danger: true,
  });
  if (!confirmed || sequence !== conversationSeq) return;
  memoryResetting.value = true;
  try {
    await agentStore.resetMemories(memoryResetParams(conversationId));
    if (sequence !== conversationSeq) return;
    if (agentStore.memoriesError) return;
    await agentStore.loadMemories(props.paperId, conversationId);
    if (conversationId && activeConversationId.value === conversationId) {
      await agentStore.loadContextStatus(
        conversationId,
        selectedProviderId.value.trim() || undefined,
        selectedModel.value.trim() || undefined,
      );
    }
  } finally {
    memoryResetting.value = false;
  }
}

function onSearchMemory(query: AgentMemorySearchQuery): void {
  if (!memoryAccessEnabled.value) return;
  const scopes = query.scopes ?? (query.scope && query.scope !== "all" ? [query.scope] : []);
  const rawScope = scopes[0];
  const nextScope: AgentMemoryScopeFilter = rawScope === "paper"
    || rawScope === "conversation"
    || rawScope === "user"
    ? rawScope
    : "all";
  agentStore.memoryScope = nextScope;
  const queryText = query.query?.trim() ?? "";
  agentStore.memoryQuery = queryText;
  if (queryText) {
    void agentStore.searchMemories(query, props.paperId, activeConversationId.value);
  } else {
    void agentStore.loadMemories(props.paperId, activeConversationId.value);
  }
}

function onDeleteMemory(memory: AgentMemoryRecord): void {
  if (!memoryAccessEnabled.value || agentStore.deletingMemoryIds.includes(memory.id)) return;
  void agentStore.deleteMemory(memory.id);
}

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

const currentHistoryPaperId = computed(() => normalizeOptionalId(props.paperId));

const scopedConversations = computed<AgentConversationSummary[]>(() => {
  const paperId = currentHistoryPaperId.value;
  if (!paperId) return [];
  return agentStore.conversations.filter(
    (conversation) => normalizeOptionalId(conversation.paperId) === paperId,
  );
});

const summaryById = computed(() => new Map(
  scopedConversations.value.map((conversation) => [conversation.id, conversation]),
));

const scopedSearchHits = computed(() => {
  const paperId = currentHistoryPaperId.value;
  if (!paperId) return [];
  return searchHits.value.filter((hit) => {
    const summary = agentStore.conversations.find(
      (conversation) => conversation.id === hit.conversationId,
    );
    return !summary || normalizeOptionalId(summary.paperId) === paperId;
  });
});

const historyItems = computed<AgentConversationSummary[]>(() => {
  if (!historySearch.value.trim()) return scopedConversations.value;
  return scopedSearchHits.value.map((hit) => {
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

const activeConversationSummary = computed(() => {
  const id = activeConversationId.value;
  return id ? summaryById.value.get(id) : undefined;
});

const panelTitle = computed(() => {
  if (!activeConversationId.value) return uiLabels.value.newConversation || t("agent.ui.newConversation");
  return activeConversationTitle.value.trim()
    || activeConversationSummary.value?.title?.trim()
    || t("agent.ui.historyUntitled");
});

function compactText(text: string, maxLength: number): string {
  const compact = text.replace(/\s+/g, " ").trim();
  if (compact.length <= maxLength) return compact;
  return `${compact.slice(0, Math.max(0, maxLength - 1)).trimEnd()}…`;
}

function storedMessageId(message: AgentUIMessage): string {
  const metadataId = typeof message.metadata?.messageId === "string"
    ? message.metadata.messageId.trim()
    : "";
  return metadataId || message.id;
}

function followUpKey(conversationId: string, messageId: string): string {
  return `${conversationId}\u0000${messageId}`;
}

const latestAssistantMessage = computed<AgentUIMessage | null>(() => {
  const last = messages.value[messages.value.length - 1];
  return last?.role === "assistant" ? last : null;
});

const latestAssistantMessageId = computed(() => {
  const message = latestAssistantMessage.value;
  return message ? storedMessageId(message) : "";
});

watch(
  () => latestAssistantMessage.value?.metadata,
  (metadata) => {
    if (!metadata) return;
    agentStore.applyMemoryUsageMetadata(metadata);
  },
);

function normalizeFollowUpQuestions(raw: unknown): string[] {
  if (!Array.isArray(raw)) return [];
  const seen = new Set<string>();
  const questions: string[] = [];
  for (const value of raw) {
    if (typeof value !== "string") continue;
    const question = value.trim();
    if (!question) continue;
    const normalized = question.toLowerCase();
    if (seen.has(normalized)) continue;
    seen.add(normalized);
    questions.push(question);
    if (questions.length >= 3) break;
  }
  return questions;
}

const followUpQuestions = computed<string[]>(() => {
  if (!content.aiFeatures.agentFollowUps || busy.value || conversationLoading.value) return [];
  return normalizeFollowUpQuestions(latestAssistantMessage.value?.metadata?.followUpQuestions);
});

function withFollowUpQuestions(message: AgentUIMessage, questions: string[]): AgentUIMessage {
  const existing = normalizeFollowUpQuestions(message.metadata?.followUpQuestions);
  if (existing.length === questions.length && existing.every((item, index) => item === questions[index])) {
    return message;
  }
  return {
    ...message,
    metadata: {
      ...(message.metadata ?? {}),
      followUpQuestions: questions,
    },
  };
}

function rememberPendingFollowUpQuestions(key: string, questions: string[]): void {
  pendingFollowUpEvents.set(key, questions);
  while (pendingFollowUpEvents.size > MAX_PENDING_FOLLOW_UP_EVENTS) {
    const oldest = pendingFollowUpEvents.keys().next().value;
    if (oldest === undefined) break;
    pendingFollowUpEvents.delete(oldest);
  }
}

function drainPendingFollowUpQuestions(): void {
  if (pendingFollowUpEvents.size === 0) return;
  const conversationId = activeConversationId.value?.trim() || "";
  if (!conversationId) return;
  let changed = false;
  const nextMessages = messages.value.map((message) => {
    if (message.role !== "assistant") return message;
    const key = followUpKey(conversationId, storedMessageId(message));
    const pending = pendingFollowUpEvents.get(key);
    if (!pending?.length) return message;
    pendingFollowUpEvents.delete(key);
    const next = withFollowUpQuestions(message, pending);
    if (next !== message) changed = true;
    return next;
  });
  if (changed) messages.value = nextMessages;
}

function applyFollowUpQuestionsReady(event: AgentFollowUpQuestionsReadyEvent): void {
  if (!content.aiFeatures.agentFollowUps) return;
  const conversationId = typeof event?.conversationId === "string"
    ? event.conversationId.trim()
    : "";
  const messageId = typeof event?.messageId === "string" ? event.messageId.trim() : "";
  const questions = normalizeFollowUpQuestions(event?.questions);
  if (!conversationId || !messageId || questions.length === 0) return;
  const activeId = activeConversationId.value?.trim() || "";
  if (!activeId || activeId === conversationId) {
    rememberPendingFollowUpQuestions(followUpKey(conversationId, messageId), questions);
  }
  if (activeId === conversationId && content.aiFeatures.agentMemory && contextPanelOpen.value) {
    void agentStore.loadMemories(props.paperId, conversationId);
  }
  drainPendingFollowUpQuestions();
}

watch(
  () => [activeConversationId.value, latestAssistantMessageId.value, messages.value.length] as const,
  () => {
    drainPendingFollowUpQuestions();
  },
);

function onSelectFollowUp(question: string): void {
  const next = question.trim();
  if (!next) return;
  draft.value = next;
  void nextTick(() => composerRef.value?.focusInput());
}

function mergeOlderMessages(
  olderMessages: readonly AgentUIMessage[],
  currentMessages: readonly AgentUIMessage[],
): AgentUIMessage[] {
  if (olderMessages.length === 0) return currentMessages.slice();
  const existingIds = new Set(currentMessages.map((message) => message.id));
  return [
    ...olderMessages.filter((message) => !existingIds.has(message.id)),
    ...currentMessages,
  ];
}

function startTitleRename(): void {
  if (!activeConversationId.value || titleSaving.value) return;
  titleRenaming.value = true;
  titleDraft.value = activeConversationTitle.value.trim()
    || activeConversationSummary.value?.title?.trim()
    || "";
  titleRenameError.value = "";
  void nextTick(() => {
    titleInput.value?.focus();
    titleInput.value?.select();
  });
}

function cancelTitleRename(): void {
  if (titleSaving.value) return;
  titleRenaming.value = false;
  titleDraft.value = "";
}

async function commitTitleRename(): Promise<void> {
  if (!titleRenaming.value || titleSaving.value) return;
  const conversationId = activeConversationId.value;
  if (!conversationId) {
    cancelTitleRename();
    return;
  }
  const title = titleDraft.value.trim();
  const currentTitle = activeConversationTitle.value.trim()
    || activeConversationSummary.value?.title?.trim()
    || "";
  if (!title || title === currentTitle) {
    cancelTitleRename();
    return;
  }
  titleSaving.value = true;
  titleRenameError.value = "";
  try {
    const detail = await agentStore.renameConversation(conversationId, title);
    if (activeConversationId.value === conversationId) {
      activeConversationTitle.value = detail.meta.title?.trim() || title;
    }
    titleRenaming.value = false;
    titleDraft.value = "";
  } catch (error) {
    titleRenameError.value = t("agent.errors.renameFailed", { error: errorMessage(error) });
  } finally {
    titleSaving.value = false;
  }
}

function onTitleInputKeydown(event: KeyboardEvent): void {
  if (event.key === "Enter") {
    event.preventDefault();
    void commitTitleRename();
  } else if (event.key === "Escape") {
    event.preventDefault();
    cancelTitleRename();
  }
}

function onHistoryRename(conversationId: string, title: string): void {
  void agentStore.renameConversation(conversationId, title)
    .then((detail) => {
      if (activeConversationId.value === conversationId) {
        activeConversationTitle.value = detail.meta.title?.trim() || title;
      }
      titleRenameError.value = "";
    })
    .catch((error) => {
      titleRenameError.value = t("agent.errors.renameFailed", { error: errorMessage(error) });
    });
}

async function onHistoryDelete(conversationId: string): Promise<void> {
  const normalizedId = conversationId.trim();
  if (!normalizedId) return;
  const conversation = summaryById.value.get(normalizedId);
  const title = conversation?.title?.trim() || t("agent.ui.historyUntitled");
  const confirmed = await confirmDialog.ask({
    title: t("agent.history.deleteTitle"),
    message: t("agent.history.deleteMessage", { title }),
    confirmLabel: t("agent.history.deleteConfirm"),
    danger: true,
  });
  if (!confirmed) return;
  historyActionError.value = "";
  const deletingActive = activeConversationId.value === normalizedId;
  if (deletingActive) cancelActiveRun(false);
  try {
    await agentStore.deleteConversation(normalizedId);
    searchHits.value = searchHits.value.filter((hit) => hit.conversationId !== normalizedId);
    emit("annotations-changed");
    if (deletingActive && activeConversationId.value === normalizedId) {
      startNewConversation();
    }
  } catch (error) {
    historyActionError.value = t("agent.errors.deleteFailed", { error: errorMessage(error) });
  }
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

function nonEmptyString(value: unknown): string | undefined {
  return typeof value === "string" && value.trim() ? value.trim() : undefined;
}

function scalarSelector(value: unknown): string | number | undefined {
  if (typeof value === "number" && Number.isFinite(value)) return value;
  return nonEmptyString(value);
}

function parseFocusFigure(record: Record<string, unknown>): string | number | undefined {
  const figureNumber = scalarSelector(record.figureNumber);
  if (figureNumber !== undefined) return figureNumber;
  const figure = scalarSelector(record.figure);
  if (figure !== undefined) return figure;
  const figureLabel = nonEmptyString(record.figureLabel);
  if (!figureLabel) return undefined;
  const match = /(?:figure|fig\.?|图)\s*([0-9]+[a-z]?(?:[.-][0-9a-z]+)*)/i.exec(figureLabel);
  return match?.[1] ?? figureLabel;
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
  const quote = nonEmptyString(record.quote);
  if (quote) payload.quote = quote;
  const figure = parseFocusFigure(record);
  if (figure !== undefined) payload.figure = figure;
  const kind = nonEmptyString(record.kind)
    ?? (figure !== undefined ? "figure" : quote ? "passage" : undefined);
  if (kind) payload.kind = kind;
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
  const context: AgentTauriRunContext = {
    paperId: props.paperId,
    language: locale.value === "en-US" ? "en-US" : "zh-CN",
  };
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
  titleRenameError.value = "";
  historyActionError.value = "";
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
  flushPendingStreamChunks();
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
  flushPendingStreamChunks();
  const wasStarted = Boolean(runId.value);
  activeRunToken = 0;
  const controller = runController;
  runController = null;
  controller?.abort();
  busy.value = false;
  clearStreamCompaction();
  agentStore.clearCompactionState();
  if (wasStarted) finalizeLocalStreaming("cancelled");
  runId.value = null;
  if (refreshList && activeConversationId.value) {
    void agentStore.refreshConversations(props.paperId, true);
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

function derivedOutlineItems(): AgentConversationUserMessage[] {
  return messages.value
    .filter((message) => message.role === "user")
    .map((message) => {
      const text = message.parts
        .flatMap((part) => (part.type === "text" ? [part.text.trim()] : []))
        .filter(Boolean)
        .join("\n\n");
      return {
        id: message.id,
        text: (text || "[Attachment]").slice(0, 240),
        ...(message.createdAt ? { createdAt: message.createdAt } : {}),
      };
    });
}

function outlineItemTime(item: AgentConversationUserMessage): string | undefined {
  if (!item.createdAt) return undefined;
  const date = new Date(item.createdAt);
  if (Number.isNaN(date.getTime())) return undefined;
  return formatAgentMessageClock(date, resolveAgentUiLabels(uiLabels.value));
}

async function refreshOutline(): Promise<void> {
  const seq = ++outlineSeq;
  outlineError.value = "";
  const conversationId = activeConversationId.value;
  if (!conversationId) {
    outlineItems.value = derivedOutlineItems();
    outlineLoading.value = false;
    return;
  }
  outlineLoading.value = true;
  try {
    const stored = await agentStore.listConversationUserMessages(conversationId);
    if (seq !== outlineSeq || conversationId !== activeConversationId.value) return;
    const merged = [...stored];
    for (const local of derivedOutlineItems()) {
      if (!merged.some((item) => item.id === local.id)) merged.push(local);
    }
    outlineItems.value = merged;
  } catch (error) {
    if (seq !== outlineSeq) return;
    outlineError.value = errorMessage(error);
    outlineItems.value = derivedOutlineItems();
  } finally {
    if (seq === outlineSeq) outlineLoading.value = false;
  }
}

function resetOutline(): void {
  outlineSeq += 1;
  outlineOpen.value = false;
  outlineItems.value = [];
  outlineLoading.value = false;
  outlineError.value = "";
}

function closeOutline(): void {
  outlineSeq += 1;
  outlineOpen.value = false;
  outlineLoading.value = false;
}

function toggleOutline(): void {
  outlineOpen.value = !outlineOpen.value;
  if (!outlineOpen.value) {
    closeOutline();
    return;
  }
  historyOpen.value = false;
  void refreshOutline();
}

async function jumpToOutlineItem(item: AgentConversationUserMessage): Promise<void> {
  const targetId = item.id;
  if (!targetId) return;
  closeOutline();
  const seq = conversationSeq;
  if (!messages.value.some((message) => message.id === targetId)) {
    if (!activeConversationId.value) return;
    let guard = 0;
    while (
      seq === conversationSeq
      && conversationHasMore.value
      && !messages.value.some((message) => message.id === targetId)
      && guard < 200
    ) {
      guard += 1;
      const loaded = await loadOlderMessagesForSequence(seq);
      if (!loaded) break;
    }
  }
  if (seq !== conversationSeq) return;
  await nextTick();
  await focusMessage(targetId);
}

function startNewConversation(): void {
  cancelActiveRun(true);
  conversationSeq += 1;
  pendingFollowUpEvents.clear();
  activeConversationId.value = null;
  activeConversationPaperId.value = null;
  activeConversationTitle.value = "";
  titleRenaming.value = false;
  titleDraft.value = "";
  titleSaving.value = false;
  titleRenameError.value = "";
  historyActionError.value = "";
  messages.value = [];
  conversationLoading.value = false;
  conversationLoadingOlder.value = false;
  conversationHasMore.value = false;
  conversationError.value = "";
  runError.value = "";
  snapshotError.value = "";
  toolActionError.value = "";
  draft.value = "";
  historyOpen.value = false;
  contextPanelOpen.value = false;
  compactNotice.value = null;
  agentStore.resetConversationContextState();
  clearCompactions();
  clearStreamCompaction();
  resetOutline();
  resetHistorySearch();
  clearMessageHighlight();
}

async function openConversation(conversationId: string, focusMessageId?: string | null): Promise<void> {
  if (!conversationId) return;
  cancelActiveRun(true);
  const seq = ++conversationSeq;
  conversationLoading.value = true;
  conversationLoadingOlder.value = false;
  conversationHasMore.value = false;
  conversationError.value = "";
  runError.value = "";
  resetOutline();
  snapshotError.value = "";
  toolActionError.value = "";
  contextPanelOpen.value = false;
  compactNotice.value = null;
  agentStore.resetConversationContextState();
  clearCompactions();
  clearStreamCompaction();
  try {
    const page = await agentStore.loadConversationWindow(conversationId, {
      limit: AGENT_CONVERSATION_PAGE_SIZE,
    });
    const detail = page.detail;
    if (seq !== conversationSeq) return;
    activeConversationId.value = detail.meta.conversationId || detail.meta.id || conversationId;
    const summary = summaryById.value.get(conversationId);
    activeConversationPaperId.value = normalizeOptionalId(detail.meta.paperId)
      ?? normalizeOptionalId(summary?.paperId);
    activeConversationTitle.value = detail.meta.title?.trim() || summary?.title?.trim() || "";
    titleRenaming.value = false;
    titleDraft.value = "";
    titleRenameError.value = "";
    historyActionError.value = "";
    messages.value = normalizeAgentMessages(detail.messages);
    replaceCompactions(detail.compactions);
    conversationHasMore.value = page.hasMore;
    if (activeConversationId.value) {
      void agentStore.loadContextStatus(
        activeConversationId.value,
        selectedProviderId.value.trim() || undefined,
        selectedModel.value.trim() || undefined,
      );
    }
    clearMessageHighlight();
    historyOpen.value = false;
    resetHistorySearch();
    await nextTick();
    await nextTick();
    if (focusMessageId) {
      while (
        seq === conversationSeq
        && conversationHasMore.value
        && !messages.value.some((message) => message.id === focusMessageId)
      ) {
        const loaded = await loadOlderMessagesForSequence(seq);
        if (!loaded) break;
      }
      if (seq === conversationSeq) {
        await nextTick();
        await focusMessage(focusMessageId);
      }
    }
  } catch (error) {
    if (seq !== conversationSeq) return;
    conversationError.value = t("agent.history.error", { error: errorMessage(error) });
  } finally {
    if (seq === conversationSeq) conversationLoading.value = false;
  }
}

async function loadOlderMessagesForSequence(sequence: number): Promise<boolean> {
  if (conversationLoadingOlder.value || !conversationHasMore.value) return false;
  const conversationId = activeConversationId.value;
  const beforeMessageId = messages.value[0]?.id;
  if (!conversationId || !beforeMessageId) {
    conversationHasMore.value = false;
    return false;
  }
  conversationLoadingOlder.value = true;
  try {
    const page = await agentStore.loadConversationWindow(conversationId, {
      beforeMessageId,
      limit: AGENT_CONVERSATION_PAGE_SIZE,
    });
    if (sequence !== conversationSeq) return false;
    const olderMessages = normalizeAgentMessages(page.detail.messages);
    if (olderMessages.length > 0) {
      messages.value = mergeOlderMessages(olderMessages, messages.value);
    }
    conversationHasMore.value = page.hasMore;
    return olderMessages.length > 0;
  } catch (error) {
    if (sequence === conversationSeq) {
      conversationError.value = t("agent.history.error", { error: errorMessage(error) });
    }
    return false;
  } finally {
    if (sequence === conversationSeq) conversationLoadingOlder.value = false;
  }
}

function loadOlderMessages(): void {
  if (conversationLoadingOlder.value || !conversationHasMore.value) return;
  void loadOlderMessagesForSequence(conversationSeq);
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
    const hits = await agentStore.searchConversations(query, props.paperId, 30);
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
  closeOutline();
  if (agentStore.conversationsLoaded) {
    void agentStore.refreshConversations(props.paperId, true);
  } else if (!agentStore.conversationsLoading) {
    void agentStore.ensureConversations(props.paperId);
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

function currentAgentSourceId(): string {
  const attachmentId = normalizeOptionalId(props.attachmentId);
  return attachmentId ? `attachment:${attachmentId}` : props.paperId;
}

function normalizeFocusTarget(payload: AgentSourceFocusTarget): AgentSourceFocusTarget | null {
  if (!Number.isFinite(payload.pageIndex)) return null;
  const target: AgentSourceFocusTarget = {
    pageIndex: Math.max(0, Math.floor(payload.pageIndex)),
  };
  const rect = payload.rect;
  if (
    rect
    && [rect.x, rect.y, rect.width, rect.height].every(Number.isFinite)
    && rect.width >= 0
    && rect.height >= 0
  ) {
    target.rect = { x: rect.x, y: rect.y, width: rect.width, height: rect.height };
  }
  const quote = payload.quote?.trim();
  if (quote) target.quote = quote.slice(0, 4000);
  if (payload.kind) target.kind = payload.kind;
  if (typeof payload.figure === "number" && Number.isFinite(payload.figure)) {
    target.figure = payload.figure;
  } else if (typeof payload.figure === "string" && payload.figure.trim()) {
    target.figure = payload.figure.trim();
  }
  return target;
}

function onFocusSource(payload: AgentSourceFocusPayload): void {
  if (!Number.isFinite(payload.pageIndex)) return;
  if (payload.kind === "citation") return;
  if (payload.sourceId) {
    if (payload.sourceId.startsWith("citation:")) return;
    const sourceBase = payload.sourceId.split("#")[0];
    if (sourceBase !== currentAgentSourceId()) return;
  }
  const candidates = payload.targets?.length ? payload.targets : [payload];
  const targets = candidates
    .map(normalizeFocusTarget)
    .filter((item): item is AgentSourceFocusTarget => item !== null);
  const primary = targets[0];
  if (!primary) return;
  const target: FocusPdfPayload = { ...primary };
  if (targets.length > 1) target.targets = targets;
  emit("focus-pdf", target);
}

function handleChunkSideEffects(chunk: AgentStreamChunk, seenToolOutputs: Set<string>): void {
  if (chunk.type !== "tool-output-available" || seenToolOutputs.has(chunk.toolCallId)) return;
  seenToolOutputs.add(chunk.toolCallId);
  if (chunk.toolName === "focus_pdf") {
    const target = parseFocusPdfOutput(chunk.output);
    if (target) emit("focus-pdf", target);
    return;
  }
  if (
    chunk.toolName === "highlight_passage"
    || chunk.toolName === "update_annotation"
    || chunk.toolName === "delete_annotation"
  ) {
    emit("annotations-changed");
  }
}

function reconcileConversationAfterRun(expectedConversationId: string | null): void {
  if (!expectedConversationId) return;
  void agentStore.refreshConversations(props.paperId, true).then(() => {
    if (activeConversationId.value !== expectedConversationId) return;
    if (!agentStore.conversationsLoaded || agentStore.conversationsError) return;
    const summary = scopedConversations.value.find(
      (conversation) => conversation.id === expectedConversationId,
    );
    if (!summary) {
      activeConversationId.value = null;
      activeConversationPaperId.value = null;
      activeConversationTitle.value = "";
      return;
    }
    if (!titleRenaming.value && !titleSaving.value && summary.title?.trim()) {
      activeConversationTitle.value = summary.title.trim();
    }
    if (outlineOpen.value) void refreshOutline();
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
    runError.value = t("agent.errors.foreignPaper");
    return;
  }
  const runPaperId = props.paperId;
  conversationError.value = "";
  runError.value = "";
  snapshotError.value = "";
  toolActionError.value = "";
  compactNotice.value = null;
  agentStore.clearUsedMemories();
  closeOutline();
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
  let completedConversationId: string | null = null;
  const seenToolOutputs = new Set<string>();
  const runProviderId = payload.providerId?.trim() || selectedProviderId.value.trim();
  const runModel = payload.model?.trim() || selectedModel.value.trim();

  const request: AgentTauriRunRequest = {
    ...(activeConversationId.value ? { conversationId: activeConversationId.value } : {}),
    message: userMessage,
    messages: serializeConversationForStorage(nextMessages),
    reasoning: payload.reasoning,
    ...(runProviderId ? { providerId: runProviderId } : {}),
    ...(runModel ? { model: runModel } : {}),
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
          const startedNewConversation = !activeConversationId.value;
          activeConversationId.value = chunk.conversationId;
          activeConversationPaperId.value = runPaperId;
          if (startedNewConversation && !activeConversationTitle.value.trim()) {
            activeConversationTitle.value = compactText(text, 48);
          }
          runError.value = "";
        }
        if (
          chunk.type === "context-status"
          || chunk.type === "compaction-start"
          || chunk.type === "compaction-end"
        ) {
          handleContextStreamChunk(chunk, runProviderId, runModel);
          return;
        }
        if (chunk.type === "finish" || chunk.type === "error") {
          terminalReceived = true;
          endStreamCompaction();
          agentStore.clearCompactionState();
        }
        if (chunk.type === "finish") {
          completedConversationId = activeConversationId.value;
        }
        enqueueStreamChunk(chunk, token);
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
    flushPendingStreamChunks(token);
    if (runStarted && !terminalReceived && !controller.signal.aborted) {
      finalizeLocalStreaming("stop");
    }
  } catch (error) {
    if (token !== activeRunToken) return;
    flushPendingStreamChunks(token);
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
      flushPendingStreamChunks(token);
      activeRunToken = 0;
      busy.value = false;
      runId.value = null;
      runController = null;
      clearStreamCompaction();
      agentStore.clearCompactionState();
      const statusConversationId = completedConversationId ?? activeConversationId.value;
      if (runStarted && statusConversationId) {
        void agentStore.loadContextStatus(
          statusConversationId,
          runProviderId || undefined,
          runModel || undefined,
        );
      }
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

watch(() => props.paperId, (paperId, previous) => {
  if (paperId === previous) return;
  startNewConversation();
  void agentStore.ensureConversations(paperId);
});

watch(memoryAccessEnabled, (enabled, previous) => {
  if (!enabled || previous || !contextPanelOpen.value) return;
  loadPanelMemories(activeConversationId.value?.trim() || null);
});

watch(memoryFeatureEnabled, (enabled, previous) => {
  if (!enabled || previous || !contextPanelOpen.value) return;
  const conversationId = activeConversationId.value?.trim();
  if (!conversationId || agentContextMemoryEnabled(agentStore.contextStatus) !== false) return;
  void agentStore.loadContextStatus(
    conversationId,
    selectedProviderId.value.trim() || undefined,
    selectedModel.value.trim() || undefined,
  );
});

function refreshSettingsProviders(): void {
  if (settingsRefreshByStore.has(settingsStore)) return;
  const pending = settingsStore.refresh();
  settingsRefreshByStore.set(settingsStore, pending);
  const clear = (): void => {
    if (settingsRefreshByStore.get(settingsStore) === pending) {
      settingsRefreshByStore.delete(settingsStore);
    }
  };
  void pending.then(clear, clear);
}

function onWindowFocus(): void {
  refreshSettingsProviders();
}

let followUpsDisposed = false;
let unlistenFollowUps: (() => void) | null = null;

onMounted(() => {
  refreshSettingsProviders();
  window.addEventListener("focus", onWindowFocus);
  void agentStore.ensureConversations(props.paperId);
  void onAgentFollowUpQuestionsReady((event) => {
    if (followUpsDisposed) return;
    applyFollowUpQuestionsReady(event);
  }).then((unlisten) => {
    if (followUpsDisposed) {
      unlisten();
      return;
    }
    unlistenFollowUps = unlisten;
  }).catch(() => {
    // Persisted metadata still restores questions when a conversation is reopened.
  });
});

onBeforeUnmount(() => {
  followUpsDisposed = true;
  unlistenFollowUps?.();
  unlistenFollowUps = null;
  pendingFollowUpEvents.clear();
  window.removeEventListener("focus", onWindowFocus);
  if (searchTimer !== null) window.clearTimeout(searchTimer);
  if (highlightTimer !== null) window.clearTimeout(highlightTimer);
  if (streamFlushTimer !== null) {
    window.clearTimeout(streamFlushTimer);
    streamFlushTimer = null;
  }
  pendingStreamChunks = [];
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
        <div class="agent-panel__title-group">
          <div v-if="titleRenaming" class="agent-panel__title-edit">
            <input
              ref="titleInput"
              v-model="titleDraft"
              type="text"
              class="agent-panel__title-input"
              :placeholder="uiLabels.renamePlaceholder"
              :aria-label="uiLabels.renameConversation"
              maxlength="120"
              @keydown="onTitleInputKeydown"
              @blur="commitTitleRename"
            >
            <button
              type="button"
              class="agent-panel__title-action is-save"
              :aria-label="uiLabels.renameSave"
              :title="uiLabels.renameSave"
              :disabled="titleSaving"
              @mousedown.prevent
              @click="commitTitleRename"
            >
              <svg viewBox="0 0 16 16" aria-hidden="true">
                <path d="m3.5 8.5 3 3 6-7" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
              </svg>
            </button>
            <button
              type="button"
              class="agent-panel__title-action"
              :aria-label="uiLabels.renameCancel"
              :title="uiLabels.renameCancel"
              :disabled="titleSaving"
              @mousedown.prevent
              @click="cancelTitleRename"
            >
              <svg viewBox="0 0 16 16" aria-hidden="true">
                <path d="m4 4 8 8m0-8-8 8" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
              </svg>
            </button>
          </div>
          <div v-else class="agent-panel__title-row">
            <h2 class="agent-panel__title" :title="panelTitle">{{ panelTitle }}</h2>
            <button
              v-if="activeConversationId"
              type="button"
              class="agent-panel__title-rename"
              :aria-label="uiLabels.renameConversation"
              :title="uiLabels.renameConversation"
              @click="startTitleRename"
            >
              <svg viewBox="0 0 16 16" aria-hidden="true">
                <path d="m10.8 2.7 2.5 2.5-7.6 7.6-3.1.7.7-3.1 7.5-7.7Z" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" />
                <path d="m9.5 4 2.5 2.5" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" />
              </svg>
            </button>
          </div>
        </div>
      </div>
      <div class="agent-panel__actions">
        <AgentContextMeter
          v-if="contextMeterVisible"
          class="agent-panel__context-meter"
          :status="agentStore.contextStatus"
          :loading="agentStore.contextStatusLoading"
          :compressing="contextCompressing"
          :disabled="contextMeterDisabled"
          @open="openContextPanel"
        />
        <IconButton
          icon="plus"
          class="agent-panel__new"
          :label="uiLabels.newConversation"
          :tooltip="uiLabels.newConversation"
          @click="startNewConversation"
        />
        <IconButton
          :icon="fullscreen ? 'minimize' : 'maximize'"
          class="agent-panel__fullscreen"
          :label="fullscreen ? t('agent.panel.exitFullscreen') : t('agent.panel.enterFullscreen')"
          :tooltip="fullscreen ? t('agent.panel.exitFullscreen') : t('agent.panel.enterFullscreen')"
          :aria-pressed="fullscreen ? 'true' : 'false'"
          @click="emit('toggle-fullscreen')"
        />
        <IconButton
          class="agent-panel__outline-toggle"
          :label="uiLabels.outlineLabel"
          :tooltip="uiLabels.outlineLabel"
          :active="outlineOpen"
          :aria-expanded="outlineOpen ? 'true' : 'false'"
          @click="toggleOutline"
        >
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="M8 6h12M8 12h12M8 18h12" />
            <circle cx="4" cy="6" r="1" fill="currentColor" stroke="none" />
            <circle cx="4" cy="12" r="1" fill="currentColor" stroke="none" />
            <circle cx="4" cy="18" r="1" fill="currentColor" stroke="none" />
          </svg>
        </IconButton>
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
      <AgentMessageFeed
        :get-messages="getMessages"
        :busy="busy"
        :labels="uiLabels"
        :tool-titles="toolTitles"
        :column-width="fullscreen ? fullscreenColumnWidth : null"
        :resizable="fullscreen"
        :has-more="conversationHasMore"
        :loading-older="conversationLoadingOlder"
        :follow-up-questions="followUpQuestions"
        :save-artifact="onSaveArtifact"
        @keep="onKeepHighlight"
        @discard="onDiscardHighlight"
        @focus-source="onFocusSource"
        @column-width-change="onFullscreenColumnWidthChange"
        @column-width-reset="resetFullscreenColumnWidth"
        @load-older="loadOlderMessages"
        @select-follow-up="onSelectFollowUp"
      >
        <template #before-messages>
          <AgentCompactionCard
            v-for="compaction in compactions"
            :key="compaction.id"
            :checkpoint="compaction"
            :open="compactionOpenState(compaction.id)"
            @update:open="onCompactionToggle(compaction.id, $event)"
          />
        </template>
        <template #composer="{ hero }">
          <div v-if="isForeignConversation" class="agent-panel__foreign-note" role="status">
            <span class="agent-panel__foreign-note-text">
              {{ t("agent.errors.foreignPaper") }}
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
            ref="composerRef"
            v-model="draft"
            v-model:model="selectedModel"
            v-model:reasoning="reasoning"
            :provider-id="selectedProviderId"
            :grouped-model-options="agentModelOptions"
            :contexts="contexts"
            :labels="uiLabels"
            :busy="busy"
            :disabled="composerDisabled"
            :hero="hero"
            :max-rows="14"
            @send="onSend"
            @select-model="onSelectModel"
            @stop="stopRun"
            @remove-context="removeContext"
          />
        </template>
      </AgentMessageFeed>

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
                @rename="onHistoryRename"
                @delete="onHistoryDelete"
                @search="onHistorySearch"
                @update:search-query="historySearch = $event"
              />
            </div>
          </div>
        </div>
      </Transition>

      <Transition name="agent-outline">
        <div v-if="outlineOpen" class="agent-panel__outline-layer">
          <button
            type="button"
            class="agent-panel__outline-backdrop"
            :aria-label="uiLabels.outlineLabel"
            @click="closeOutline"
          />
          <aside
            class="agent-panel__outline"
            role="dialog"
            :aria-label="uiLabels.outlineTitle"
          >
            <header class="agent-panel__outline-head">
              <span class="agent-panel__outline-title">{{ uiLabels.outlineTitle }}</span>
              <span v-if="outlineItems.length" class="agent-panel__outline-count">
                {{ outlineItems.length }}
              </span>
            </header>
            <p v-if="outlineError" class="agent-panel__outline-state is-error" role="alert">
              {{ t("agent.ui.outlineError", { error: outlineError }) }}
            </p>
            <p
              v-if="outlineLoading && outlineItems.length === 0"
              class="agent-panel__outline-state"
            >{{ uiLabels.outlineLoading }}</p>
            <p
              v-else-if="outlineItems.length === 0 && !outlineError"
              class="agent-panel__outline-state"
            >{{ uiLabels.outlineEmpty }}</p>
            <ol v-if="outlineItems.length > 0" class="agent-panel__outline-list">
              <li v-for="(item, itemIndex) in outlineItems" :key="item.id">
                <button
                  type="button"
                  class="agent-panel__outline-item"
                  :title="uiLabels.outlineJump"
                  @click="jumpToOutlineItem(item)"
                >
                  <span class="agent-panel__outline-index">{{ itemIndex + 1 }}</span>
                  <span class="agent-panel__outline-text">{{ item.text }}</span>
                  <time v-if="outlineItemTime(item)" class="agent-panel__outline-time">
                    {{ outlineItemTime(item) }}
                  </time>
                </button>
              </li>
            </ol>
          </aside>
        </div>
      </Transition>
    </div>

    <AgentContextPanel
      v-if="contextMeterVisible"
      :open="contextPanelOpen"
      :status="agentStore.contextStatus"
      :loading="agentStore.contextStatusLoading"
      :error="agentStore.contextStatusError || null"
      :compressing="contextCompressing"
      :compact-disabled="manualCompactDisabled"
      :memory-enabled="memoryAccessEnabled"
      :memories="agentStore.memories"
      :used-memories="agentStore.usedMemories"
      :used-memory-ids="agentStore.usedMemoryIds"
      :memory-loading="agentStore.memoriesLoading"
      :memory-error="agentStore.memoriesError || null"
      :memory-query="agentStore.memoryQuery"
      :memory-scope="agentStore.memoryScope"
      :memory-total="agentStore.memoriesTotal"
      :deleting-memory-ids="agentStore.deletingMemoryIds"
      :memory-resetting="memoryResetting"
      :paper-id="props.paperId"
      :conversation-id="activeConversationId"
      :latest-checkpoint="latestCompaction"
      :compact-notice="compactNotice"
      @close="contextPanelOpen = false"
      @compact="onManualCompact"
      @retry-status="onRetryContextStatus"
      @search-memory="onSearchMemory"
      @delete-memory="onDeleteMemory"
      @reset-memory="onResetMemory"
    />
  </section>
</template>

<style scoped>
.agent-panel {
  --agent-bg: var(--paper);
  --agent-surface: var(--surface-subtle);
  --agent-surface-hover: var(--surface-hover);
  --agent-input-bg: var(--paper);
  --agent-user-bg: color-mix(in srgb, var(--blue) 9%, var(--paper));
  --agent-composer-bg: color-mix(in srgb, var(--surface-subtle) 62%, var(--paper));
  --agent-text: var(--ink);
  --agent-muted: var(--muted);
  --agent-border: var(--line);
  --agent-accent: var(--blue);
  --agent-accent-hover: color-mix(in srgb, var(--blue) 86%, var(--ink));
  --agent-accent-contrast: #ffffff;
  --agent-accent-soft: color-mix(in srgb, var(--blue) 12%, transparent);
  --agent-accent-soft-strong: color-mix(in srgb, var(--blue) 18%, transparent);
  --agent-warning: var(--amber);
  --agent-warning-soft: var(--amber-soft);
  --agent-danger: var(--red);
  --agent-danger-soft: var(--red-soft);
  --agent-success: #15803d;
  --agent-success-soft: rgba(21, 128, 61, 0.12);
  --agent-code-bg: var(--surface-subtle);
  --agent-radius: 13px;
  --agent-radius-sm: 8px;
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
  animation: agent-panel-enter 280ms cubic-bezier(0.22, 1, 0.36, 1) both;
}

:global(:root[data-theme="dark"]) .agent-panel {
  --agent-input-bg: #2c2c2e;
  --agent-user-bg: var(--surface-hover);
  --agent-accent-contrast: var(--paper);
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
  background: color-mix(in srgb, var(--paper) 94%, transparent);
}

.agent-panel__heading {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.agent-panel__title-group {
  display: flex;
  align-items: center;
  min-width: 0;
}

.agent-panel__title-row,
.agent-panel__title-edit {
  display: flex;
  align-items: center;
  gap: 3px;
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

.agent-panel__title-rename,
.agent-panel__title-action {
  display: grid;
  place-items: center;
  width: 22px;
  height: 22px;
  flex: none;
  padding: 0;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  transition: background 140ms ease, color 140ms ease, opacity 140ms ease, transform 140ms ease;
}

.agent-panel__title-rename {
  opacity: 0;
  pointer-events: none;
  transform: translateX(-2px);
}

.agent-panel__title-rename svg,
.agent-panel__title-action svg {
  width: 12px;
  height: 12px;
}

.agent-panel__title-row:hover .agent-panel__title-rename,
.agent-panel__title-row:focus-within .agent-panel__title-rename,
.agent-panel__title-rename:focus-visible {
  opacity: 1;
  pointer-events: auto;
  transform: translateX(0);
}

.agent-panel__title-rename:hover,
.agent-panel__title-rename:focus-visible {
  background: var(--surface-hover);
  color: var(--blue);
  transform: translateX(0) scale(1.05);
}

.agent-panel__title-edit {
  width: min(190px, 46vw);
  padding: 2px 3px 2px 7px;
  border: 1px solid color-mix(in srgb, var(--blue) 42%, var(--line));
  border-radius: 8px;
  background: var(--paper);
  box-shadow: 0 0 0 3px var(--accent-soft);
}

.agent-panel__title-input {
  min-width: 0;
  flex: 1;
  height: 22px;
  padding: 0;
  border: 0;
  outline: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: 12.5px;
  font-weight: 650;
}

.agent-panel__title-input::placeholder {
  color: var(--muted);
  font-weight: 500;
}

.agent-panel__title-action:hover {
  background: var(--surface-hover);
  color: var(--ink);
  transform: scale(1.05);
}

.agent-panel__title-action.is-save {
  color: var(--blue);
}

.agent-panel__title-action.is-save:hover {
  background: var(--accent-soft);
}

.agent-panel__title-action:disabled {
  cursor: default;
  opacity: 0.5;
}

.agent-panel__actions {
  display: flex;
  align-items: center;
  gap: 2px;
  flex: none;
}

.agent-panel__context-meter {
  margin-right: 4px;
  max-width: min(220px, 32vw);
}

@media (max-width: 720px) {
  .agent-panel__context-meter :deep(.agent-context-meter__tokens) {
    display: none;
  }

  .agent-panel__context-meter {
    max-width: 140px;
  }
}

@media (max-width: 520px) {
  .agent-panel__context-meter :deep(.agent-context-meter__state) {
    display: none;
  }
}

.agent-panel__history-toggle svg {
  width: 16px;
  height: 16px;
}

.agent-panel__outline-toggle svg {
  width: 16px;
  height: 16px;
}

.agent-panel__fullscreen :deep(.icon-svg) {
  width: 15px;
  height: 15px;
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
  animation: agent-panel-alert-in 240ms cubic-bezier(0.22, 1, 0.36, 1) both;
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
  animation: agent-panel-fade-in 200ms ease both;
}

.agent-panel__foreign-note {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-bottom: 8px;
  padding: 7px 9px;
  border: 1px solid color-mix(in srgb, var(--amber) 34%, var(--line));
  border-radius: 10px;
  background: var(--amber-soft);
  color: var(--amber);
  font-size: 11.5px;
  line-height: 1.4;
  animation: agent-panel-alert-in 240ms cubic-bezier(0.22, 1, 0.36, 1) both;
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
  transition: background 150ms ease, transform 150ms ease;
}

.agent-panel__foreign-note-action:hover {
  background: color-mix(in srgb, currentColor 12%, transparent);
  transform: translateY(-1px);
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
  background: rgba(15, 23, 42, 0.22);
  backdrop-filter: blur(2px);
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
  box-shadow: 12px 0 32px rgba(15, 23, 42, 0.16);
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
  border-radius: 12px;
  background: var(--selection-bg);
  box-shadow: 0 0 0 1px color-mix(in srgb, var(--blue) 55%, transparent);
  animation: agent-panel-highlight-pulse 1.4s ease-out both;
  transition: background 160ms ease, box-shadow 160ms ease;
}

.agent-history-enter-active,
.agent-history-leave-active {
  transition: opacity 180ms ease;
}

.agent-history-enter-active .agent-panel__history-drawer,
.agent-history-leave-active .agent-panel__history-drawer {
  transition: transform 240ms cubic-bezier(0.22, 1, 0.36, 1), opacity 180ms ease;
}

.agent-history-enter-from,
.agent-history-leave-to {
  opacity: 0;
}

.agent-history-enter-from .agent-panel__history-drawer,
.agent-history-leave-to .agent-panel__history-drawer {
  opacity: 0.65;
  transform: translateX(-16px) scale(0.985);
}

.agent-panel__outline-layer {
  position: absolute;
  inset: 0;
  z-index: 18;
  pointer-events: none;
}

.agent-panel__outline-backdrop {
  position: absolute;
  inset: 0;
  padding: 0;
  border: 0;
  background: transparent;
  pointer-events: auto;
  cursor: default;
}

.agent-panel__outline {
  position: absolute;
  top: 8px;
  right: 8px;
  z-index: 1;
  display: flex;
  flex-direction: column;
  width: min(340px, calc(100% - 16px));
  max-height: min(60vh, 460px);
  overflow: hidden;
  border: 1px solid var(--line);
  border-radius: 12px;
  background: var(--paper);
  box-shadow: 0 12px 30px rgba(15, 23, 42, 0.18);
  pointer-events: auto;
}

.agent-panel__outline-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  flex: none;
  padding: 10px 12px;
  border-bottom: 1px solid var(--line);
}

.agent-panel__outline-title {
  min-width: 0;
  color: var(--ink);
  font-size: 12.5px;
  font-weight: 600;
}

.agent-panel__outline-count {
  flex: none;
  padding: 1px 6px;
  border-radius: 999px;
  background: var(--surface-subtle);
  color: var(--muted);
  font-size: 11px;
  font-variant-numeric: tabular-nums;
}

.agent-panel__outline-state {
  margin: 0;
  padding: 14px 12px;
  color: var(--muted);
  font-size: 12px;
  line-height: 1.5;
}

.agent-panel__outline-state.is-error {
  background: var(--red-soft);
  color: var(--red);
}

.agent-panel__outline-list {
  display: flex;
  flex-direction: column;
  gap: 2px;
  margin: 0;
  padding: 6px;
  overflow-y: auto;
  list-style: none;
}

.agent-panel__outline-item {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  width: 100%;
  padding: 7px 8px;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--ink);
  font: inherit;
  text-align: left;
  cursor: pointer;
  transition: background 140ms ease;
}

.agent-panel__outline-item:hover,
.agent-panel__outline-item:focus-visible {
  background: var(--surface-hover);
  outline: none;
}

.agent-panel__outline-index {
  display: grid;
  place-items: center;
  flex: none;
  min-width: 20px;
  height: 20px;
  border-radius: 6px;
  background: var(--surface-subtle);
  color: var(--muted);
  font-size: 10.5px;
  font-variant-numeric: tabular-nums;
}

.agent-panel__outline-text {
  display: -webkit-box;
  flex: 1;
  min-width: 0;
  overflow: hidden;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  font-size: 12.5px;
  line-height: 1.45;
  overflow-wrap: anywhere;
}

.agent-panel__outline-time {
  flex: none;
  color: var(--muted);
  font-size: 10.5px;
  line-height: 20px;
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
}

.agent-outline-enter-active,
.agent-outline-leave-active {
  transition: opacity 160ms ease;
}

.agent-outline-enter-active .agent-panel__outline,
.agent-outline-leave-active .agent-panel__outline {
  transition: transform 180ms cubic-bezier(0.22, 1, 0.36, 1), opacity 160ms ease;
}

.agent-outline-enter-from,
.agent-outline-leave-to {
  opacity: 0;
}

.agent-outline-enter-from .agent-panel__outline,
.agent-outline-leave-to .agent-panel__outline {
  opacity: 0;
  transform: translateY(-6px) scale(0.985);
}

@keyframes agent-panel-enter {
  from {
    opacity: 0;
    transform: translateX(14px) scale(0.992);
  }
  to {
    opacity: 1;
    transform: translateX(0) scale(1);
  }
}

@keyframes agent-panel-alert-in {
  from {
    opacity: 0;
    transform: translateY(-5px);
  }
  to {
    opacity: 1;
    transform: translateY(0);
  }
}

@keyframes agent-panel-fade-in {
  from {
    opacity: 0;
  }
  to {
    opacity: 1;
  }
}

@keyframes agent-panel-highlight-pulse {
  0% {
    box-shadow: 0 0 0 0 color-mix(in srgb, var(--blue) 38%, transparent);
  }
  45% {
    box-shadow: 0 0 0 4px color-mix(in srgb, var(--blue) 16%, transparent), 0 0 0 1px color-mix(in srgb, var(--blue) 55%, transparent);
  }
  100% {
    box-shadow: 0 0 0 1px color-mix(in srgb, var(--blue) 55%, transparent);
  }
}

@media (prefers-reduced-motion: reduce) {
  .agent-panel,
  .agent-panel__alert,
  .agent-panel__loading,
  .agent-panel__foreign-note,
  .agent-panel :deep(.agent-message.is-search-highlight) {
    animation: none;
  }

  .agent-history-enter-active,
  .agent-history-leave-active,
  .agent-history-enter-active .agent-panel__history-drawer,
  .agent-history-leave-active .agent-panel__history-drawer,
  .agent-outline-enter-active,
  .agent-outline-leave-active,
  .agent-outline-enter-active .agent-panel__outline,
  .agent-outline-leave-active .agent-panel__outline,
  .agent-panel :deep(.agent-message.is-search-highlight),
  .agent-panel__foreign-note-action {
    transition: none;
  }
}

@media (hover: none) {
  .agent-panel__title-rename {
    opacity: 1;
    pointer-events: auto;
    transform: none;
  }
}
</style>
