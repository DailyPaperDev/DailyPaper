<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from "vue";
import type { AgentUIMessage } from "@dailypaper/agent-ui-core";
import { resolveAgentUiLabels, type AgentUiLabels } from "../labels";
import type {
  AgentHighlightActionPayload,
  AgentToolActionPayload,
  AgentToolRendererRegistry,
} from "../types";
import AgentMessage from "./AgentMessage.vue";

const props = withDefaults(defineProps<{
  messages: AgentUIMessage[];
  busy?: boolean;
  labels?: Partial<AgentUiLabels>;
  toolRenderers?: AgentToolRendererRegistry;
  toolTitles?: Record<string, string>;
  autoScroll?: boolean;
}>(), {
  busy: false,
  autoScroll: true,
});

const emit = defineEmits<{
  (event: "approve", payload: AgentToolActionPayload): void;
  (event: "reject", payload: AgentToolActionPayload): void;
  (event: "keep", payload: AgentHighlightActionPayload): void;
  (event: "discard", payload: AgentHighlightActionPayload): void;
}>();

const resolvedLabels = computed(() => resolveAgentUiLabels(props.labels));
const scroller = ref<HTMLElement | null>(null);
let pinnedToBottom = true;

function updatePinnedState(): void {
  const element = scroller.value;
  if (!element) return;
  const distance = element.scrollHeight - element.scrollTop - element.clientHeight;
  pinnedToBottom = distance <= 80;
}

function scrollToBottom(force = false): void {
  if (!props.autoScroll) return;
  const element = scroller.value;
  if (!element) return;
  if (!force && !pinnedToBottom) return;
  if (typeof element.scrollTo === "function") {
    element.scrollTo({ top: element.scrollHeight, behavior: "smooth" });
  } else {
    element.scrollTop = element.scrollHeight;
  }
  pinnedToBottom = true;
}

watch(() => props.messages.length, (nextLength, previousLength) => {
  if (nextLength <= previousLength) return;
  pinnedToBottom = true;
  void nextTick(() => scrollToBottom(true));
});

watch(() => props.messages, () => {
  void nextTick(() => scrollToBottom());
}, { deep: true, flush: "post" });

watch(() => props.busy, (busy) => {
  if (busy) void nextTick(() => scrollToBottom());
});

onMounted(() => {
  void nextTick(() => scrollToBottom(true));
});

function forwardApprove(payload: AgentToolActionPayload): void {
  emit("approve", payload);
}

function forwardReject(payload: AgentToolActionPayload): void {
  emit("reject", payload);
}

function forwardKeep(payload: AgentHighlightActionPayload): void {
  emit("keep", payload);
}

function forwardDiscard(payload: AgentHighlightActionPayload): void {
  emit("discard", payload);
}

defineExpose({ scrollToBottom, updatePinnedState });
</script>

<template>
  <section class="agent-conversation" :aria-label="resolvedLabels.conversationLabel">
    <header v-if="$slots.header" class="agent-conversation__header">
      <slot name="header" />
    </header>

    <div
      ref="scroller"
      class="agent-conversation__scroller"
      @scroll.passive="updatePinnedState"
    >
      <div v-if="messages.length === 0" class="agent-conversation__empty">
        <slot name="empty" :labels="resolvedLabels">
          <div class="agent-conversation__empty-icon" aria-hidden="true">✦</div>
          <h3 class="agent-conversation__empty-title">{{ resolvedLabels.emptyTitle }}</h3>
          <p class="agent-conversation__empty-description">{{ resolvedLabels.emptyDescription }}</p>
        </slot>
      </div>

      <div
        v-else
        class="agent-conversation__messages"
        role="log"
        aria-live="polite"
        :aria-busy="busy ? 'true' : 'false'"
        :aria-label="resolvedLabels.conversationLabel"
      >
        <template v-for="message in messages" :key="message.id">
          <AgentMessage
            v-if="!$slots.tool"
            :message="message"
            :labels="resolvedLabels"
            :tool-renderers="toolRenderers"
            :tool-titles="toolTitles"
            @approve="forwardApprove"
            @reject="forwardReject"
            @keep="forwardKeep"
            @discard="forwardDiscard"
          />
          <AgentMessage
            v-else
            :message="message"
            :labels="resolvedLabels"
            :tool-renderers="toolRenderers"
            :tool-titles="toolTitles"
            @approve="forwardApprove"
            @reject="forwardReject"
            @keep="forwardKeep"
            @discard="forwardDiscard"
          >
            <template #tool="scope">
              <slot name="tool" v-bind="scope" />
            </template>
          </AgentMessage>
        </template>
      </div>

      <div v-if="busy" class="agent-conversation__busy" role="status" aria-live="polite">
        <span class="agent-conversation__dots" aria-hidden="true"><i /><i /><i /></span>
        <span>{{ resolvedLabels.streaming }}</span>
      </div>
    </div>

    <footer v-if="$slots.composer" class="agent-conversation__composer">
      <slot name="composer" />
    </footer>
  </section>
</template>

<style scoped>
.agent-conversation {
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
  height: 100%;
  background: var(--agent-bg, #ffffff);
  color: var(--agent-text, #1c2430);
  font-family: var(--agent-font, inherit);
}

.agent-conversation__header {
  flex: none;
  padding: 10px 12px;
  border-bottom: 1px solid var(--agent-border, #dfe3ea);
}

.agent-conversation__scroller {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 8px 12px 12px;
  scrollbar-color: var(--agent-scrollbar-thumb, rgba(100, 116, 139, 0.35)) transparent;
  scrollbar-width: thin;
}

.agent-conversation__scroller::-webkit-scrollbar {
  width: 6px;
}

.agent-conversation__scroller::-webkit-scrollbar-thumb {
  border-radius: 999px;
  background: var(--agent-scrollbar-thumb, rgba(100, 116, 139, 0.35));
}

.agent-conversation__messages {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.agent-conversation__empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  min-height: 100%;
  padding: 36px 20px;
  text-align: center;
}

.agent-conversation__empty-icon {
  display: grid;
  place-items: center;
  width: 34px;
  height: 34px;
  margin-bottom: 10px;
  border-radius: 10px;
  background: var(--agent-accent-soft, rgba(37, 99, 235, 0.1));
  color: var(--agent-accent, #2563eb);
  font-size: 16px;
}

.agent-conversation__empty-title {
  margin: 0 0 5px;
  font-size: 14px;
  font-weight: 700;
}

.agent-conversation__empty-description {
  max-width: 260px;
  margin: 0;
  color: var(--agent-muted, #657083);
  font-size: 12px;
  line-height: 1.5;
}

.agent-conversation__busy {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 8px 2px 2px;
  color: var(--agent-muted, #657083);
  font-size: 11.5px;
}

.agent-conversation__dots {
  display: inline-flex;
  gap: 3px;
}

.agent-conversation__dots i {
  width: 4px;
  height: 4px;
  border-radius: 50%;
  background: currentColor;
  animation: agent-conversation-pulse 1.1s ease-in-out infinite;
}

.agent-conversation__dots i:nth-child(2) {
  animation-delay: 0.15s;
}

.agent-conversation__dots i:nth-child(3) {
  animation-delay: 0.3s;
}

.agent-conversation__composer {
  flex: none;
  padding: 10px 12px 12px;
  border-top: 1px solid var(--agent-border, #dfe3ea);
  background: var(--agent-bg, #ffffff);
}

@keyframes agent-conversation-pulse {
  0%, 80%, 100% {
    opacity: 0.35;
    transform: translateY(0);
  }
  40% {
    opacity: 1;
    transform: translateY(-2px);
  }
}

@media (prefers-reduced-motion: reduce) {
  .agent-conversation__dots i {
    animation: none;
  }
}
</style>
