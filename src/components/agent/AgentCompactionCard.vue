<script setup lang="ts">
import { computed, ref, useId } from "vue";
import "../../styles/agent-context.css";
import { currentLocale } from "../../i18n";
import {
  agentCompactionCoveredCount,
  agentCompactionCreatedAt,
  agentCompactionModel,
  agentCompactionSavedTokens,
  agentCompactionTokenAfter,
  agentCompactionTokenBefore,
  formatAgentContextCopy,
  formatAgentContextTime,
  formatAgentContextTokenCount,
  resolveAgentContextCopy,
  type AgentCompactionCheckpoint,
  type AgentContextCopy,
} from "../../types/agentContext";
import AppIcon from "../ui/AppIcon.vue";

const props = withDefaults(defineProps<{
  checkpoint: AgentCompactionCheckpoint;
  open?: boolean | null;
  defaultOpen?: boolean;
  labels?: Partial<AgentContextCopy>;
}>(), {
  open: null,
  defaultOpen: false,
  labels: () => ({}),
});

const emit = defineEmits<{
  (event: "toggle", open: boolean): void;
  (event: "update:open", open: boolean): void;
}>();

const locale = computed(() => currentLocale());
const copy = computed(() => resolveAgentContextCopy(locale.value, props.labels));
const localOpen = ref(props.defaultOpen);
const bodyId = `agent-compaction-${useId().replace(/[^\w-]/g, "")}`;

const isOpen = computed(() => props.open ?? localOpen.value);
const coveredCount = computed(() => agentCompactionCoveredCount(props.checkpoint));
const tokenBefore = computed(() => agentCompactionTokenBefore(props.checkpoint));
const tokenAfter = computed(() => agentCompactionTokenAfter(props.checkpoint));
const savedTokens = computed(() => agentCompactionSavedTokens(props.checkpoint));
const model = computed(() => agentCompactionModel(props.checkpoint));
const createdAt = computed(() => agentCompactionCreatedAt(props.checkpoint));
const summaryText = computed(() => props.checkpoint.summary?.trim() || copy.value.notAvailable);

const coveredLabel = computed(() => {
  const count = coveredCount.value;
  return count === undefined
    ? copy.value.checkpointCoveredUnknown
    : formatAgentContextCopy(copy.value.checkpointCovered, { count });
});

const tokenBeforeLabel = computed(() => {
  if (tokenBefore.value === undefined) return "";
  return formatAgentContextCopy(copy.value.tokenBefore, {
    tokens: formatAgentContextTokenCount(tokenBefore.value, locale.value),
  });
});

const tokenAfterLabel = computed(() => {
  if (tokenAfter.value === undefined) return "";
  return formatAgentContextCopy(copy.value.tokenAfter, {
    tokens: formatAgentContextTokenCount(tokenAfter.value, locale.value),
  });
});

const savedTokenLabel = computed(() => {
  if (savedTokens.value === undefined) return "";
  return formatAgentContextCopy(copy.value.tokenSaved, {
    tokens: formatAgentContextTokenCount(savedTokens.value, locale.value),
  });
});

const modelLabel = computed(() => (
  model.value ? formatAgentContextCopy(copy.value.modelLabel, { model: model.value }) : ""
));

const timeLabel = computed(() => (
  createdAt.value
    ? formatAgentContextCopy(copy.value.timeLabel, {
        time: formatAgentContextTime(createdAt.value, locale.value),
      })
    : ""
));

const toggleAriaLabel = computed(() => {
  const action = isOpen.value ? copy.value.collapseCheckpoint : copy.value.expandCheckpoint;
  return `${action}: ${copy.value.checkpointTitle}, ${coveredLabel.value}`;
});

function toggle(): void {
  const next = !isOpen.value;
  if (props.open === null) localOpen.value = next;
  emit("update:open", next);
  emit("toggle", next);
}
</script>

<template>
  <section class="agent-compaction-card" :class="{ 'is-open': isOpen }">
    <button
      type="button"
      class="agent-compaction-card__toggle"
      :aria-expanded="isOpen ? 'true' : 'false'"
      :aria-controls="bodyId"
      :aria-label="toggleAriaLabel"
      @click="toggle"
    >
      <AppIcon class="agent-compaction-card__chevron" name="chevron-down" />
      <span class="agent-compaction-card__heading">
        <span class="agent-compaction-card__title">{{ copy.checkpointTitle }}</span>
        <span class="agent-compaction-card__covered">{{ coveredLabel }}</span>
      </span>
      <span v-if="savedTokens !== undefined" class="agent-compaction-card__saved">
        {{ savedTokenLabel }}
      </span>
    </button>

    <div v-if="isOpen" :id="bodyId" class="agent-compaction-card__body">
      <div class="agent-compaction-card__summary">
        <span class="agent-compaction-card__label">{{ copy.summaryLabel }}</span>
        <p class="agent-compaction-card__summary-text">{{ summaryText }}</p>
      </div>

      <div class="agent-compaction-card__meta">
        <span v-if="tokenBeforeLabel">{{ tokenBeforeLabel }}</span>
        <span v-if="tokenAfterLabel">{{ tokenAfterLabel }}</span>
        <span v-if="modelLabel">{{ modelLabel }}</span>
        <span v-if="timeLabel">{{ timeLabel }}</span>
      </div>

      <p class="agent-compaction-card__note">
        <AppIcon class="agent-compaction-card__note-icon" name="info" />
        <span>{{ copy.originalMessagesPreserved }}</span>
      </p>
    </div>
  </section>
</template>
