<script setup lang="ts">
import { computed, ref, useId, watch } from "vue";
import "../../styles/agent-context.css";
import { currentLocale } from "../../i18n";
import {
  agentMemorySourceCount,
  formatAgentContextCopy,
  formatAgentMemoryKind,
  formatAgentMemoryScope,
  resolveAgentContextCopy,
  type AgentContextCopy,
  type AgentMemoryRecord,
  type AgentMemoryScopeFilter,
  type AgentMemorySearchQuery,
} from "../../types/agentContext";
import AppIcon from "../ui/AppIcon.vue";
import AppSelect, { type AppSelectOption } from "../ui/AppSelect.vue";

const props = withDefaults(defineProps<{
  enabled?: boolean;
  memories?: AgentMemoryRecord[];
  usedMemories?: AgentMemoryRecord[];
  usedMemoryIds?: string[];
  loading?: boolean;
  error?: string | null;
  query?: string;
  scope?: AgentMemoryScopeFilter;
  paperId?: string | null;
  conversationId?: string | null;
  total?: number | null;
  deletingIds?: string[];
  resetting?: boolean;
  labels?: Partial<AgentContextCopy>;
}>(), {
  enabled: false,
  memories: () => [],
  usedMemories: () => [],
  usedMemoryIds: () => [],
  loading: false,
  error: null,
  query: "",
  scope: "all",
  paperId: null,
  conversationId: null,
  total: null,
  deletingIds: () => [],
  resetting: false,
  labels: () => ({}),
});

const emit = defineEmits<{
  (event: "update:query", value: string): void;
  (event: "update:scope", value: AgentMemoryScopeFilter): void;
  (event: "search", query: AgentMemorySearchQuery): void;
  (event: "delete", memory: AgentMemoryRecord): void;
  (event: "reset"): void;
}>();

const locale = computed(() => currentLocale());
const copy = computed(() => resolveAgentContextCopy(locale.value, props.labels));
const searchInputId = `agent-memory-search-${useId().replace(/[^\w-]/g, "")}`;
const localQuery = ref(props.query);
const localScope = ref<AgentMemoryScopeFilter>(props.scope);

watch(() => props.query, (value) => {
  localQuery.value = value ?? "";
});

watch(() => props.scope, (value) => {
  if (value) localScope.value = value;
});

const scopeOptions = computed<AppSelectOption[]>(() => [
  { value: "all", label: copy.value.scopeAll },
  { value: "paper", label: copy.value.scopePaper },
  { value: "conversation", label: copy.value.scopeConversation },
  { value: "user", label: copy.value.scopeUser },
]);

const usedIdSet = computed(() => {
  const ids = new Set<string>();
  for (const id of props.usedMemoryIds) {
    if (id) ids.add(id);
  }
  for (const memory of props.usedMemories) {
    if (memory.id) ids.add(memory.id);
  }
  return ids;
});

const displayedCount = computed(() => {
  if (props.total !== null && Number.isFinite(props.total) && props.total >= 0) {
    return Math.floor(props.total);
  }
  return props.memories.length;
});

const countLabel = computed(() => formatAgentContextCopy(copy.value.memoryCount, {
  count: displayedCount.value,
}));

const clearDisabled = computed(() => (
  props.loading || props.resetting || props.memories.length === 0
));

const paperLabel = computed(() => {
  const paperId = props.paperId?.trim();
  return paperId ? formatAgentContextCopy(copy.value.paperContext, { paper: paperId }) : "";
});

const hasQuery = computed(() => localQuery.value.trim().length > 0);
const emptyLabel = computed(() => (
  hasQuery.value ? copy.value.memoryNoResults : copy.value.memoryEmpty
));

function trimmedSnippet(value: string, max = 64): string {
  const text = value.trim().replace(/\s+/g, " ");
  if (text.length <= max) return text;
  return `${text.slice(0, Math.max(1, max - 1))}…`;
}

function isUsed(memory: AgentMemoryRecord): boolean {
  return usedIdSet.value.has(memory.id);
}

function isDeleting(memory: AgentMemoryRecord): boolean {
  return props.deletingIds.includes(memory.id);
}

function memoryText(memory: AgentMemoryRecord): string {
  return memory.text?.trim() || copy.value.notAvailable;
}

function memoryScopeLabel(memory: AgentMemoryRecord): string {
  return formatAgentMemoryScope(memory.scope, copy.value);
}

function memoryKindLabel(memory: AgentMemoryRecord): string {
  return formatAgentMemoryKind(memory.kind, copy.value);
}

function memorySourceLabel(memory: AgentMemoryRecord): string {
  const sourceCount = agentMemorySourceCount(memory);
  if (sourceCount <= 0) return copy.value.sourcesUnknown;
  return formatAgentContextCopy(copy.value.sourceCount, { count: sourceCount });
}

function deleteAriaLabel(memory: AgentMemoryRecord): string {
  return formatAgentContextCopy(copy.value.deleteMemoryAria, {
    text: trimmedSnippet(memoryText(memory)),
  });
}

function buildSearchQuery(): AgentMemorySearchQuery {
  const query = localQuery.value.trim();
  const payload: AgentMemorySearchQuery = {
    query,
    scopes: localScope.value === "all" ? [] : [localScope.value],
    includeInactive: false,
    limit: 50,
  };
  if (props.paperId?.trim()) payload.paperId = props.paperId.trim();
  if (props.conversationId?.trim()) payload.conversationId = props.conversationId.trim();
  return payload;
}

function onQueryInput(event: Event): void {
  const value = (event.target as HTMLInputElement).value;
  localQuery.value = value;
  emit("update:query", value);
}

function onScopeChange(value: string): void {
  const next: AgentMemoryScopeFilter = value === "paper" || value === "conversation" || value === "user"
    ? value
    : "all";
  localScope.value = next;
  emit("update:scope", next);
  emit("search", buildSearchQuery());
}

function submitSearch(): void {
  emit("search", buildSearchQuery());
}

function retrySearch(): void {
  emit("search", buildSearchQuery());
}

function deleteMemory(memory: AgentMemoryRecord): void {
  emit("delete", memory);
}

function resetMemories(): void {
  if (clearDisabled.value) return;
  emit("reset");
}
</script>

<template>
  <section
    v-if="enabled"
    class="agent-memory-panel"
    :aria-busy="loading ? 'true' : undefined"
  >
    <header class="agent-memory-panel__head">
      <div class="agent-memory-panel__title-group">
        <AppIcon class="agent-memory-panel__title-icon" name="database" />
        <h3 class="agent-memory-panel__title">{{ copy.memoryTitle }}</h3>
        <span class="agent-memory-panel__count">{{ countLabel }}</span>
      </div>
      <div class="agent-memory-panel__head-actions">
        <span v-if="paperLabel" class="agent-memory-panel__paper" :title="paperLabel">
          {{ paperLabel }}
        </span>
        <button
          type="button"
          class="agent-memory-panel__clear"
          :aria-label="copy.clearMemoryAria"
          :title="copy.clearMemoryAria"
          :disabled="clearDisabled"
          :aria-busy="resetting ? 'true' : undefined"
          @click="resetMemories"
        >
          <AppIcon name="trash-2" />
          <span>{{ resetting ? copy.clearingMemory : copy.clearMemory }}</span>
        </button>
      </div>
    </header>

    <form class="agent-memory-panel__search" role="search" @submit.prevent="submitSearch">
      <div class="agent-memory-panel__search-field">
        <label class="sr-only" :for="searchInputId">{{ copy.memorySearchLabel }}</label>
        <input
          :id="searchInputId"
          type="search"
          class="agent-memory-panel__input"
          :value="localQuery"
          :placeholder="copy.memorySearchPlaceholder"
          :aria-label="copy.memorySearchLabel"
          autocomplete="off"
          spellcheck="false"
          @input="onQueryInput"
        >
      </div>
      <AppSelect
        class="agent-memory-panel__scope"
        :model-value="localScope"
        :options="scopeOptions"
        :aria-label="copy.memoryScope"
        @update:model-value="onScopeChange"
      />
      <button
        type="submit"
        class="primary-btn agent-memory-panel__search-btn"
        :disabled="loading"
      >
        <AppIcon class="agent-memory-panel__search-icon" name="search" />
        <span>{{ copy.memorySearchButton }}</span>
      </button>
    </form>

    <p
      v-if="loading && memories.length === 0"
      class="agent-memory-panel__state"
      role="status"
      aria-live="polite"
    >{{ copy.memoryLoading }}</p>

    <div v-if="error" class="agent-memory-panel__error" role="alert">
      <span>{{ formatAgentContextCopy(copy.memoryError, { error }) }}</span>
      <button type="button" class="text-btn agent-memory-panel__retry" @click="retrySearch">
        {{ copy.retry }}
      </button>
    </div>

    <p
      v-if="loading && memories.length > 0"
      class="agent-memory-panel__loading-inline"
      role="status"
      aria-live="polite"
    >{{ copy.memoryLoading }}</p>

    <ul v-if="memories.length > 0" class="agent-memory-panel__list">
      <li v-for="memory in memories" :key="memory.id" class="agent-memory-panel__item">
        <div class="agent-memory-panel__badges">
          <span class="agent-memory-panel__badge" :class="`is-scope-${memory.scope}`">
            {{ memoryScopeLabel(memory) }}
          </span>
          <span class="agent-memory-panel__badge">{{ memoryKindLabel(memory) }}</span>
          <span v-if="isUsed(memory)" class="agent-memory-panel__badge is-used">
            {{ copy.used }}
          </span>
        </div>
        <p class="agent-memory-panel__text">{{ memoryText(memory) }}</p>
        <div class="agent-memory-panel__item-footer">
          <span class="agent-memory-panel__meta">{{ memorySourceLabel(memory) }}</span>
          <button
            type="button"
            class="agent-memory-panel__delete"
            :aria-label="deleteAriaLabel(memory)"
            :title="deleteAriaLabel(memory)"
            :disabled="isDeleting(memory)"
            @click="deleteMemory(memory)"
          >
            <AppIcon class="agent-memory-panel__delete-icon" name="trash-2" />
            <span>{{ copy.deleteMemory }}</span>
          </button>
        </div>
      </li>
    </ul>

    <p
      v-else-if="!loading && !error"
      class="agent-memory-panel__state"
    >{{ emptyLabel }}</p>
  </section>
</template>
