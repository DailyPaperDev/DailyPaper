<script setup lang="ts">
import { computed, useId } from "vue";
import "../../styles/agent-context.css";
import { currentLocale } from "../../i18n";
import {
  agentCompactionCoveredCount,
  agentCompactionCreatedAt,
  agentCompactionModel,
  agentCompactionTokenAfter,
  agentCompactionTokenBefore,
  agentContextInputBudget,
  agentContextIsCompressing,
  agentContextLayerId,
  agentContextLayerKind,
  agentContextLayerPercent,
  agentContextLayerTokens,
  agentContextLayers,
  agentContextLatestCheckpoint,
  agentContextMemoryCount,
  agentContextMemoryEnabled,
  agentContextOutputReservation,
  agentContextThreshold,
  agentContextUsagePercent,
  agentContextUsedTokens,
  agentContextWindowTokens,
  formatAgentContextCopy,
  formatAgentContextTime,
  formatAgentContextTokenCount,
  formatAgentMemoryKind,
  formatAgentMemoryScope,
  resolveAgentContextCopy,
  type AgentCompactionCheckpoint,
  type AgentContextCopy,
  type AgentContextLayer,
  type AgentContextStatus,
  type AgentMemoryRecord,
  type AgentMemoryScopeFilter,
  type AgentMemorySearchQuery,
} from "../../types/agentContext";
import AppIcon from "../ui/AppIcon.vue";
import AppModal from "../ui/AppModal.vue";
import AgentMemoryPanel from "./AgentMemoryPanel.vue";

const props = withDefaults(defineProps<{
  open?: boolean;
  status?: AgentContextStatus | null;
  loading?: boolean;
  error?: string | null;
  compressing?: boolean;
  compactDisabled?: boolean;
  memoryEnabled?: boolean;
  memories?: AgentMemoryRecord[];
  usedMemories?: AgentMemoryRecord[];
  usedMemoryIds?: string[];
  memoryLoading?: boolean;
  memoryError?: string | null;
  memoryQuery?: string;
  memoryScope?: AgentMemoryScopeFilter;
  memoryTotal?: number | null;
  deletingMemoryIds?: string[];
  memoryResetting?: boolean;
  paperId?: string | null;
  conversationId?: string | null;
  latestCheckpoint?: AgentCompactionCheckpoint | null;
  compactNotice?: string | null;
  labels?: Partial<AgentContextCopy>;
}>(), {
  open: true,
  status: null,
  loading: false,
  error: null,
  compressing: false,
  compactDisabled: false,
  memoryEnabled: true,
  memories: () => [],
  usedMemories: () => [],
  usedMemoryIds: () => [],
  memoryLoading: false,
  memoryError: null,
  memoryQuery: "",
  memoryScope: "all",
  memoryTotal: null,
  deletingMemoryIds: () => [],
  memoryResetting: false,
  paperId: null,
  conversationId: null,
  compactNotice: null,
  labels: () => ({}),
});

const emit = defineEmits<{
  (event: "close"): void;
  (event: "compact", mode: "manual"): void;
  (event: "retry-status"): void;
  (event: "search-memory", query: AgentMemorySearchQuery): void;
  (event: "delete-memory", memory: AgentMemoryRecord): void;
  (event: "reset-memory"): void;
}>();

interface LayerRow {
  key: string;
  label: string;
  tokensText: string;
  percentText: string;
  width: string;
}

interface UsedMemoryRow {
  id: string;
  scopeLabel: string;
  kindLabel: string;
  text: string;
}

const locale = computed(() => currentLocale());
const copy = computed(() => resolveAgentContextCopy(locale.value, props.labels));
const baseId = `agent-context-${useId().replace(/[^\w-]/g, "")}`;
const layersHeadingId = `${baseId}-layers`;
const compactionHeadingId = `${baseId}-compaction`;
const memoryHeadingId = `${baseId}-memory`;

const windowTokens = computed(() => agentContextWindowTokens(props.status));
const outputReservation = computed(() => agentContextOutputReservation(props.status));
const inputBudget = computed(() => agentContextInputBudget(props.status));
const thresholdTokens = computed(() => agentContextThreshold(props.status));
const usedTokens = computed(() => agentContextUsedTokens(props.status));
const usagePercent = computed(() => agentContextUsagePercent(props.status));
const isCompressing = computed(() => props.compressing || agentContextIsCompressing(props.status));
const isLoading = computed(() => props.loading && !props.status);

const progressPercent = computed(() => Math.min(100, Math.max(0, usagePercent.value ?? 0)));
const progressPercentRounded = computed(() => Math.round(progressPercent.value));
const progressWidth = computed(() => `${progressPercent.value}%`);
const thresholdPosition = computed(() => {
  const window = windowTokens.value;
  const threshold = thresholdTokens.value;
  if (!window || threshold === undefined) return null;
  return `${Math.min(100, Math.max(0, (threshold / window) * 100))}%`;
});

const toneClass = computed(() => {
  if (progressPercent.value >= 90) return "is-critical";
  if (
    progressPercent.value >= 75
    || (usedTokens.value !== undefined
      && thresholdTokens.value !== undefined
      && usedTokens.value >= thresholdTokens.value)
  ) {
    return "is-warn";
  }
  return "";
});

function tokenLabel(value: number | undefined): string {
  return value === undefined
    ? copy.value.notAvailable
    : formatAgentContextTokenCount(value, locale.value);
}

const windowText = computed(() => tokenLabel(windowTokens.value));
const outputText = computed(() => tokenLabel(outputReservation.value));
const inputText = computed(() => tokenLabel(inputBudget.value));
const thresholdText = computed(() => tokenLabel(thresholdTokens.value));
const usedText = computed(() => tokenLabel(usedTokens.value));
const remainingTokens = computed(() => {
  if (windowTokens.value === undefined || usedTokens.value === undefined) return undefined;
  return Math.max(0, windowTokens.value - usedTokens.value);
});
const remainingText = computed(() => tokenLabel(remainingTokens.value));
const percentText = computed(() => (
  usagePercent.value === undefined ? copy.value.notAvailable : `${Math.round(usagePercent.value)}%`
));

const compactionStatusState = computed<"idle" | "running" | "complete" | "failed" | "other">(() => {
  if (isCompressing.value) return "running";
  const raw = String(
    props.status?.compactionStatus
      ?? props.status?.compaction_status
      ?? resolvedCheckpoint.value?.status
      ?? "idle",
  ).toLowerCase();
  if (raw === "running" || raw === "compacting" || raw === "in_progress") return "running";
  if (raw === "complete" || raw === "completed" || raw === "done" || raw === "success") return "complete";
  if (raw === "failed" || raw === "error" || raw === "cancelled" || raw === "canceled") return "failed";
  if (!raw || raw === "idle") return "idle";
  return "other";
});

const compactionStatusText = computed(() => {
  switch (compactionStatusState.value) {
    case "running":
      return copy.value.compactionRunning;
    case "complete":
      return copy.value.compactionComplete;
    case "failed":
      return copy.value.compactionFailed;
    case "idle":
      return copy.value.compactionIdle;
    default:
      return String(props.status?.compactionStatus ?? props.status?.compaction_status ?? "");
  }
});

const compactionToneClass = computed(() => `is-${compactionStatusState.value}`);

function layerLabel(layer: AgentContextLayer): string {
  const explicit = layer.label?.trim() || layer.name?.trim();
  if (explicit) return explicit;
  const kind = agentContextLayerKind(layer).toLowerCase();
  switch (kind) {
    case "system":
      return copy.value.layerSystem;
    case "paper":
      return copy.value.layerPaper;
    case "pinned":
    case "pinned-state":
    case "pinned_state":
      return copy.value.layerPinned;
    case "memory":
      return copy.value.layerMemory;
    case "checkpoint":
    case "compaction":
      return copy.value.layerCheckpoint;
    case "history":
    case "recent-history":
    case "recent_history":
      return copy.value.layerHistory;
    case "current":
    case "current-turn":
    case "current_turn":
      return copy.value.layerCurrent;
    default:
      return kind || copy.value.context;
  }
}

const layerRows = computed<LayerRow[]>(() => {
  const layers = agentContextLayers(props.status);
  const window = windowTokens.value;
  const totalLayerTokens = layers.reduce((sum, layer) => sum + agentContextLayerTokens(layer), 0);
  return layers.map((layer, index) => {
    const hasTokenValue = [layer.tokens, layer.usage?.tokens, layer.tokenCount, layer.estimatedTokens]
      .some((value) => typeof value === "number" && Number.isFinite(value) && value >= 0);
    const tokens = agentContextLayerTokens(layer);
    const percent = hasTokenValue
      ? agentContextLayerPercent(layer, window, totalLayerTokens)
      : 0;
    return {
      key: `${agentContextLayerId(layer, index)}-${index}`,
      label: layerLabel(layer),
      tokensText: hasTokenValue ? formatAgentContextTokenCount(tokens, locale.value) : copy.value.notAvailable,
      percentText: `${Math.round(percent)}%`,
      width: `${Math.min(100, Math.max(0, percent))}%`,
    };
  });
});

const resolvedCheckpoint = computed<AgentCompactionCheckpoint | null>(() => {
  if (props.latestCheckpoint !== undefined) return props.latestCheckpoint;
  return agentContextLatestCheckpoint(props.status);
});

const checkpointCoveredLabel = computed(() => {
  const checkpoint = resolvedCheckpoint.value;
  if (!checkpoint) return "";
  const count = agentCompactionCoveredCount(checkpoint);
  return count === undefined
    ? copy.value.checkpointCoveredUnknown
    : formatAgentContextCopy(copy.value.checkpointCovered, { count });
});

const checkpointSummary = computed(() => (
  resolvedCheckpoint.value?.summary?.trim() || copy.value.notAvailable
));

const checkpointTokenBeforeLabel = computed(() => {
  const checkpoint = resolvedCheckpoint.value;
  const value = checkpoint ? agentCompactionTokenBefore(checkpoint) : undefined;
  return value === undefined
    ? ""
    : formatAgentContextCopy(copy.value.tokenBefore, {
        tokens: formatAgentContextTokenCount(value, locale.value),
      });
});

const checkpointTokenAfterLabel = computed(() => {
  const checkpoint = resolvedCheckpoint.value;
  const value = checkpoint ? agentCompactionTokenAfter(checkpoint) : undefined;
  return value === undefined
    ? ""
    : formatAgentContextCopy(copy.value.tokenAfter, {
        tokens: formatAgentContextTokenCount(value, locale.value),
      });
});

const checkpointModelLabel = computed(() => {
  const checkpoint = resolvedCheckpoint.value;
  const model = checkpoint ? agentCompactionModel(checkpoint) : undefined;
  return model ? formatAgentContextCopy(copy.value.modelLabel, { model }) : "";
});

const checkpointTimeLabel = computed(() => {
  const checkpoint = resolvedCheckpoint.value;
  const createdAt = checkpoint ? agentCompactionCreatedAt(checkpoint) : undefined;
  return createdAt
    ? formatAgentContextCopy(copy.value.timeLabel, {
        time: formatAgentContextTime(createdAt, locale.value),
      })
    : "";
});

const resolvedMemoryEnabled = computed(() => {
  const statusMemoryEnabled = agentContextMemoryEnabled(props.status);
  if (statusMemoryEnabled === false) return false;
  return props.memoryEnabled;
});

const resolvedUsedMemories = computed<AgentMemoryRecord[]>(() => {
  if (props.usedMemories.length > 0) return props.usedMemories;
  return props.status?.usedMemories ?? [];
});

const resolvedUsedMemoryIds = computed<string[]>(() => {
  if (props.usedMemoryIds.length > 0) return props.usedMemoryIds;
  return props.status?.usedMemoryIds ?? [];
});

const usedMemoryRows = computed<UsedMemoryRow[]>(() => {
  const rows: UsedMemoryRow[] = resolvedUsedMemories.value.map((memory) => ({
    id: memory.id,
    scopeLabel: formatAgentMemoryScope(memory.scope, copy.value),
    kindLabel: formatAgentMemoryKind(memory.kind, copy.value),
    text: memory.text?.trim() || copy.value.notAvailable,
  }));
  const seen = new Set(rows.map((row) => row.id));
  for (const id of resolvedUsedMemoryIds.value) {
    if (!id || seen.has(id)) continue;
    seen.add(id);
    rows.push({ id, scopeLabel: "", kindLabel: "", text: id });
  }
  return rows;
});

const memoryCount = computed(() => {
  const count = agentContextMemoryCount(props.status);
  if (count !== undefined) return count;
  return props.memories.length;
});

const memoryCountLabel = computed(() => formatAgentContextCopy(copy.value.memoryCount, {
  count: memoryCount.value,
}));

const compactButtonDisabled = computed(() => (
  props.compactDisabled
  || props.loading
  || isCompressing.value
  || !props.conversationId?.trim()
));

const errorText = computed(() => {
  if (!props.error) return "";
  return formatAgentContextCopy(copy.value.statusError, { error: props.error });
});

function compactNow(): void {
  if (compactButtonDisabled.value) return;
  emit("compact", "manual");
}

function onMemorySearch(query: AgentMemorySearchQuery): void {
  emit("search-memory", query);
}

function onMemoryDelete(memory: AgentMemoryRecord): void {
  emit("delete-memory", memory);
}

function onMemoryReset(): void {
  emit("reset-memory");
}
</script>

<template>
  <AppModal
    :open="open"
    :title="copy.panelTitle"
    width="min(780px, 100%)"
    dialog-class="agent-context-panel"
    overlay-class="agent-context-panel-overlay"
    @close="emit('close')"
  >
    <div
      class="agent-context-panel__body"
      :aria-busy="loading || isCompressing ? 'true' : undefined"
    >
      <div v-if="errorText" class="agent-context-panel__error" role="alert">
        <span>{{ errorText }}</span>
        <button type="button" class="text-btn agent-context-panel__retry" @click="emit('retry-status')">
          {{ copy.retry }}
        </button>
      </div>
      <p v-if="compactNotice" class="agent-context-panel__notice" role="status" aria-live="polite">
        {{ compactNotice }}
      </p>

      <div
        v-if="isLoading"
        class="agent-context-panel__state"
        role="status"
        aria-live="polite"
      >
        <AppIcon class="agent-context-panel__state-icon" name="loader-circle" spinning />
        <span>{{ copy.loadingStatus }}</span>
      </div>

      <template v-else-if="status">
        <section
          class="agent-context-panel__overview"
          :class="toneClass"
          :aria-label="copy.contextWindow"
        >
          <div class="agent-context-panel__overview-head">
            <div class="agent-context-panel__usage">
              <span class="agent-context-panel__eyebrow">{{ copy.currentUsage }}</span>
              <strong class="agent-context-panel__usage-value">{{ percentText }}</strong>
              <span class="agent-context-panel__usage-caption">
                {{ usedText }} / {{ windowText }}
              </span>
            </div>
            <span
              class="agent-context-panel__status-badge"
              :class="compactionToneClass"
            >{{ compactionStatusText }}</span>
          </div>

          <div
            class="agent-context-panel__track"
            role="progressbar"
            aria-valuemin="0"
            aria-valuemax="100"
            :aria-valuenow="progressPercentRounded"
            :aria-label="copy.currentUsage"
          >
            <span class="agent-context-panel__track-fill" :style="{ width: progressWidth }" />
            <span
              v-if="thresholdPosition"
              class="agent-context-panel__threshold-marker"
              :style="{ left: thresholdPosition }"
              aria-hidden="true"
            />
          </div>

          <p class="agent-context-panel__threshold-caption">
            <span>{{ copy.threshold }}: {{ thresholdText }}</span>
            <span>{{ copy.remaining }}: {{ remainingText }}</span>
          </p>

          <dl class="agent-context-panel__stats">
            <div>
              <dt>{{ copy.contextWindow }}</dt>
              <dd>{{ windowText }}</dd>
            </div>
            <div>
              <dt>{{ copy.outputReservation }}</dt>
              <dd>{{ outputText }}</dd>
            </div>
            <div>
              <dt>{{ copy.inputBudget }}</dt>
              <dd>{{ inputText }}</dd>
            </div>
            <div>
              <dt>{{ copy.threshold }}</dt>
              <dd>{{ thresholdText }}</dd>
            </div>
            <div>
              <dt>{{ copy.currentUsage }}</dt>
              <dd>{{ usedText }}</dd>
            </div>
            <div>
              <dt>{{ copy.remaining }}</dt>
              <dd>{{ remainingText }}</dd>
            </div>
          </dl>
        </section>

        <section class="agent-context-panel__section" :aria-labelledby="layersHeadingId">
          <h3 :id="layersHeadingId" class="agent-context-panel__section-title">
            {{ copy.layersTitle }}
          </h3>
          <ul v-if="layerRows.length > 0" class="agent-context-panel__layers">
            <li v-for="layer in layerRows" :key="layer.key" class="agent-context-panel__layer">
              <div class="agent-context-panel__layer-head">
                <span class="agent-context-panel__layer-name">{{ layer.label }}</span>
                <span class="agent-context-panel__layer-value">
                  {{ layer.tokensText }} · {{ layer.percentText }}
                </span>
              </div>
              <div class="agent-context-panel__layer-track" aria-hidden="true">
                <span class="agent-context-panel__layer-fill" :style="{ width: layer.width }" />
              </div>
            </li>
          </ul>
          <p v-else class="agent-context-panel__empty">{{ copy.layersEmpty }}</p>
        </section>

        <section class="agent-context-panel__section" :aria-labelledby="compactionHeadingId">
          <h3 :id="compactionHeadingId" class="agent-context-panel__section-title">
            {{ copy.compactionTitle }}
          </h3>
          <div v-if="resolvedCheckpoint" class="agent-context-panel__checkpoint">
            <div class="agent-context-panel__checkpoint-head">
              <span class="agent-context-panel__checkpoint-title">{{ copy.latestCheckpoint }}</span>
              <span class="agent-context-panel__checkpoint-meta">{{ checkpointCoveredLabel }}</span>
            </div>
            <p class="agent-context-panel__checkpoint-summary">{{ checkpointSummary }}</p>
            <div class="agent-context-panel__checkpoint-meta-row">
              <span v-if="checkpointTokenBeforeLabel">{{ checkpointTokenBeforeLabel }}</span>
              <span v-if="checkpointTokenAfterLabel">{{ checkpointTokenAfterLabel }}</span>
              <span v-if="checkpointModelLabel">{{ checkpointModelLabel }}</span>
              <span v-if="checkpointTimeLabel">{{ checkpointTimeLabel }}</span>
            </div>
          </div>
          <p v-else class="agent-context-panel__empty">{{ copy.noCheckpoint }}</p>
        </section>

        <section class="agent-context-panel__section" :aria-labelledby="memoryHeadingId">
          <div class="agent-context-panel__section-head">
            <h3 :id="memoryHeadingId" class="agent-context-panel__section-title">
              {{ copy.usedMemoriesTitle }}
            </h3>
            <span v-if="resolvedMemoryEnabled" class="agent-context-panel__memory-count">
              {{ memoryCountLabel }}
            </span>
          </div>

          <template v-if="resolvedMemoryEnabled">
            <ul v-if="usedMemoryRows.length > 0" class="agent-context-panel__used-memories">
              <li
                v-for="memory in usedMemoryRows"
                :key="memory.id"
                class="agent-context-panel__used-memory"
              >
                <div v-if="memory.scopeLabel || memory.kindLabel" class="agent-context-panel__badges">
                  <span v-if="memory.scopeLabel" class="agent-context-panel__badge">
                    {{ memory.scopeLabel }}
                  </span>
                  <span v-if="memory.kindLabel" class="agent-context-panel__badge">
                    {{ memory.kindLabel }}
                  </span>
                </div>
                <p class="agent-context-panel__used-memory-text">{{ memory.text }}</p>
              </li>
            </ul>
            <p v-else class="agent-context-panel__empty">{{ copy.usedMemoriesEmpty }}</p>
          </template>
          <p v-else class="agent-context-panel__memory-off">{{ copy.memoryOffNote }}</p>
        </section>

        <AgentMemoryPanel
          v-if="resolvedMemoryEnabled"
          class="agent-context-panel__memory-panel"
          :enabled="resolvedMemoryEnabled"
          :memories="memories"
          :used-memories="resolvedUsedMemories"
          :used-memory-ids="resolvedUsedMemoryIds"
          :loading="memoryLoading"
          :error="memoryError"
          :query="memoryQuery"
          :scope="memoryScope"
          :total="memoryTotal"
          :deleting-ids="deletingMemoryIds"
          :resetting="memoryResetting"
          :paper-id="paperId"
          :conversation-id="conversationId"
          :labels="labels"
          @search="onMemorySearch"
          @delete="onMemoryDelete"
          @reset="onMemoryReset"
        />
      </template>

      <p v-else-if="!errorText" class="agent-context-panel__state">{{ copy.noContextData }}</p>
    </div>

    <template #footer>
      <button type="button" class="text-btn" @click="emit('close')">
        {{ copy.close }}
      </button>
      <button
        type="button"
        class="primary-btn agent-context-panel__compact-btn"
        :disabled="compactButtonDisabled"
        :aria-busy="isCompressing ? 'true' : undefined"
        @click="compactNow"
      >
        <AppIcon
          v-if="isCompressing"
          class="agent-context-panel__compact-icon"
          name="loader-circle"
          spinning
        />
        <span>{{ isCompressing ? copy.compactingNow : copy.compactNow }}</span>
      </button>
    </template>
  </AppModal>
</template>
