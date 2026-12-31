<script setup lang="ts">
import type { AgentUIMessage } from "@dailypaper/agent-ui-core";
import {
  AgentConversation,
  type AgentArtifactSaveHandler,
  type AgentHighlightActionPayload,
  type AgentSourceFocusPayload,
  type AgentToolActionPayload,
  type AgentUiLabels,
} from "@dailypaper/agent-ui-vue";

withDefaults(defineProps<{
  getMessages: () => AgentUIMessage[];
  busy?: boolean;
  labels?: Partial<AgentUiLabels>;
  toolTitles?: Record<string, string>;
  columnWidth?: number | null;
  resizable?: boolean;
  hasMore?: boolean;
  loadingOlder?: boolean;
  followUpQuestions?: string[];
  followUpLoading?: boolean;
  saveArtifact?: AgentArtifactSaveHandler;
}>(), {
  busy: false,
  labels: () => ({}),
  toolTitles: () => ({}),
  columnWidth: null,
  resizable: false,
  hasMore: false,
  loadingOlder: false,
  followUpQuestions: () => [],
  followUpLoading: false,
  saveArtifact: undefined,
});

const emit = defineEmits<{
  (event: "approve", payload: AgentToolActionPayload): void;
  (event: "reject", payload: AgentToolActionPayload): void;
  (event: "keep", payload: AgentHighlightActionPayload): void;
  (event: "discard", payload: AgentHighlightActionPayload): void;
  (event: "focus-source", payload: AgentSourceFocusPayload): void;
  (event: "column-width-change", width: number): void;
  (event: "column-width-reset"): void;
  (event: "load-older"): void;
  (event: "select-follow-up", question: string): void;
}>();
</script>

<template>
  <AgentConversation
    :messages="getMessages()"
    :busy="busy"
    :labels="labels"
    :tool-titles="toolTitles"
    :column-width="columnWidth"
    :resizable="resizable"
    :has-more="hasMore"
    :loading-older="loadingOlder"
    :follow-up-questions="followUpQuestions"
    :follow-up-loading="followUpLoading"
    :save-artifact="saveArtifact"
    @approve="emit('approve', $event)"
    @reject="emit('reject', $event)"
    @keep="emit('keep', $event)"
    @discard="emit('discard', $event)"
    @focus-source="emit('focus-source', $event)"
    @column-width-change="emit('column-width-change', $event)"
    @column-width-reset="emit('column-width-reset')"
    @load-older="emit('load-older')"
    @select-follow-up="emit('select-follow-up', $event)"
  >
    <template v-if="$slots['before-messages']" #before-messages>
      <slot name="before-messages" />
    </template>
    <template v-if="$slots.composer" #composer="scope">
      <slot name="composer" v-bind="scope" />
    </template>
  </AgentConversation>
</template>
