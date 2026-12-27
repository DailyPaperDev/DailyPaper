<script setup lang="ts">
import type { AgentUIMessage } from "@dailypaper/agent-ui-core";
import {
  AgentConversation,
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
}>(), {
  busy: false,
  labels: () => ({}),
  toolTitles: () => ({}),
  columnWidth: null,
  resizable: false,
});

const emit = defineEmits<{
  (event: "approve", payload: AgentToolActionPayload): void;
  (event: "reject", payload: AgentToolActionPayload): void;
  (event: "keep", payload: AgentHighlightActionPayload): void;
  (event: "discard", payload: AgentHighlightActionPayload): void;
  (event: "focus-source", payload: AgentSourceFocusPayload): void;
  (event: "column-width-change", width: number): void;
  (event: "column-width-reset"): void;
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
    @approve="emit('approve', $event)"
    @reject="emit('reject', $event)"
    @keep="emit('keep', $event)"
    @discard="emit('discard', $event)"
    @focus-source="emit('focus-source', $event)"
    @column-width-change="emit('column-width-change', $event)"
    @column-width-reset="emit('column-width-reset')"
  >
    <template v-if="$slots.composer" #composer="scope">
      <slot name="composer" v-bind="scope" />
    </template>
  </AgentConversation>
</template>
