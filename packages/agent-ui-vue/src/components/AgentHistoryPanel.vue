<script setup lang="ts">
import { computed, ref, watch } from "vue";
import {
  formatAgentUiLabel,
  resolveAgentUiLabels,
  type AgentUiLabels,
} from "../labels";
import type { AgentConversationSummary } from "../types";

const props = withDefaults(defineProps<{
  conversations?: AgentConversationSummary[];
  activeConversationId?: string;
  loading?: boolean;
  labels?: Partial<AgentUiLabels>;
  searchQuery?: string;
  title?: string;
  locale?: string;
  filterLocally?: boolean;
}>(), {
  conversations: () => [],
  loading: false,
  filterLocally: true,
});

const emit = defineEmits<{
  (event: "select", id: string): void;
  (event: "new"): void;
  (event: "search", query: string): void;
  (event: "update:searchQuery", query: string): void;
}>();

const resolvedLabels = computed(() => resolveAgentUiLabels(props.labels));
const query = ref(props.searchQuery ?? "");

watch(() => props.searchQuery, (value) => {
  query.value = value ?? "";
});

const visibleConversations = computed(() => {
  const needle = query.value.trim().toLowerCase();
  if (!props.filterLocally || !needle) return props.conversations;
  return props.conversations.filter((conversation) => {
    const title = conversation.title?.toLowerCase() ?? "";
    const preview = conversation.preview?.toLowerCase() ?? "";
    return title.includes(needle) || preview.includes(needle);
  });
});

function onSearchInput(event: Event): void {
  const value = (event.target as HTMLInputElement).value;
  query.value = value;
  emit("update:searchQuery", value);
  emit("search", value);
}

function clearSearch(): void {
  query.value = "";
  emit("update:searchQuery", "");
  emit("search", "");
}

function selectConversation(id: string): void {
  emit("select", id);
}

function newConversation(): void {
  emit("new");
}

function formatTimestamp(value: string): string {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  try {
    return new Intl.DateTimeFormat(props.locale, {
      month: "short",
      day: "numeric",
    }).format(date);
  } catch {
    return value;
  }
}

function messageCountLabel(count: number): string {
  return formatAgentUiLabel(resolvedLabels.value.historyMessageCount, { count });
}
</script>

<template>
  <nav class="agent-history" :aria-label="resolvedLabels.historyLabel">
    <header class="agent-history__header">
      <h2 class="agent-history__title">{{ title ?? resolvedLabels.historyLabel }}</h2>
      <button
        type="button"
        class="agent-history__new"
        :aria-label="resolvedLabels.newConversation"
        :title="resolvedLabels.newConversation"
        @click="newConversation"
      >
        <svg viewBox="0 0 16 16" aria-hidden="true">
          <path d="M8 3.5v9M3.5 8h9" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
        </svg>
        <span>{{ resolvedLabels.newConversation }}</span>
      </button>
    </header>

    <label class="agent-history__search">
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <circle cx="7" cy="7" r="4" fill="none" stroke="currentColor" stroke-width="1.4" />
        <path d="m10.2 10.2 3 3" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
      </svg>
      <span class="agent-history__sr-only">{{ resolvedLabels.historySearchPlaceholder }}</span>
      <input
        type="search"
        :value="query"
        :placeholder="resolvedLabels.historySearchPlaceholder"
        :aria-label="resolvedLabels.historySearchPlaceholder"
        @input="onSearchInput"
      >
      <button
        v-if="query"
        type="button"
        class="agent-history__clear"
        :aria-label="resolvedLabels.historyClearSearch"
        :title="resolvedLabels.historyClearSearch"
        @click="clearSearch"
      >
        ×
      </button>
    </label>

    <div class="agent-history__body">
      <div v-if="loading" class="agent-history__status" role="status">
        {{ resolvedLabels.historyLoading }}
      </div>
      <p v-else-if="visibleConversations.length === 0" class="agent-history__status">
        {{ query.trim() ? resolvedLabels.historyNoResults : resolvedLabels.historyEmpty }}
      </p>
      <ul v-else class="agent-history__list">
        <li v-for="conversation in visibleConversations" :key="conversation.id">
          <button
            type="button"
            class="agent-history__item"
            :class="{ 'is-active': conversation.id === activeConversationId }"
            :aria-current="conversation.id === activeConversationId ? 'page' : undefined"
            @click="selectConversation(conversation.id)"
          >
            <span class="agent-history__item-title">
              {{ conversation.title || resolvedLabels.historyUntitled }}
            </span>
            <span v-if="conversation.preview" class="agent-history__item-preview">
              {{ conversation.preview }}
            </span>
            <span
              v-if="conversation.messageCount !== undefined || conversation.updatedAt"
              class="agent-history__item-meta"
            >
              <span v-if="conversation.messageCount !== undefined">
                {{ messageCountLabel(conversation.messageCount) }}
              </span>
              <time v-if="conversation.updatedAt" :datetime="conversation.updatedAt">
                {{ formatTimestamp(conversation.updatedAt) }}
              </time>
            </span>
          </button>
        </li>
      </ul>
    </div>
  </nav>
</template>

<style scoped>
.agent-history {
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
  height: 100%;
  background: var(--agent-bg, #ffffff);
  color: var(--agent-text, #1c2430);
  font-family: var(--agent-font, inherit);
}

.agent-history__header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 10px 11px 6px;
}

.agent-history__title {
  margin: 0;
  font-size: 13px;
  font-weight: 700;
}

.agent-history__new {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 5px 8px;
  border: 0;
  border-radius: 999px;
  background: var(--agent-accent-soft, rgba(37, 99, 235, 0.1));
  color: var(--agent-accent, #2563eb);
  font: inherit;
  font-size: 11px;
  font-weight: 600;
  cursor: pointer;
}

.agent-history__new:hover {
  background: var(--agent-accent-soft-strong, rgba(37, 99, 235, 0.18));
}

.agent-history__new:focus-visible,
.agent-history__item:focus-visible,
.agent-history__search:focus-within {
  outline: 2px solid var(--agent-accent, #2563eb);
  outline-offset: 1px;
}

.agent-history__new svg {
  width: 12px;
  height: 12px;
}

.agent-history__search {
  display: flex;
  align-items: center;
  gap: 6px;
  margin: 0 11px 8px;
  padding: 0 7px;
  height: 30px;
  border: 1px solid var(--agent-border, #dfe3ea);
  border-radius: var(--agent-radius-sm, 6px);
  background: var(--agent-surface, #f7f8fa);
  color: var(--agent-muted, #657083);
}

.agent-history__search svg {
  width: 14px;
  height: 14px;
  flex: none;
}

.agent-history__search input {
  min-width: 0;
  flex: 1;
  border: 0;
  outline: 0;
  background: transparent;
  color: var(--agent-text, #1c2430);
  font: inherit;
  font-size: 12px;
}

.agent-history__search input::placeholder {
  color: var(--agent-muted, #657083);
}

.agent-history__search input::-webkit-search-cancel-button {
  display: none;
}

.agent-history__clear {
  display: grid;
  place-items: center;
  width: 17px;
  height: 17px;
  padding: 0;
  border: 0;
  border-radius: 50%;
  background: transparent;
  color: var(--agent-muted, #657083);
  font-size: 13px;
  cursor: pointer;
}

.agent-history__clear:hover {
  background: var(--agent-surface-hover, #eef1f5);
  color: var(--agent-text, #1c2430);
}

.agent-history__body {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 0 7px 10px;
  scrollbar-color: var(--agent-scrollbar-thumb, rgba(100, 116, 139, 0.35)) transparent;
  scrollbar-width: thin;
}

.agent-history__body::-webkit-scrollbar {
  width: 6px;
}

.agent-history__body::-webkit-scrollbar-thumb {
  border-radius: 999px;
  background: var(--agent-scrollbar-thumb, rgba(100, 116, 139, 0.35));
}

.agent-history__status {
  margin: 18px 8px;
  color: var(--agent-muted, #657083);
  font-size: 12px;
  line-height: 1.5;
  text-align: center;
}

.agent-history__list {
  display: grid;
  gap: 3px;
  margin: 0;
  padding: 0;
  list-style: none;
}

.agent-history__item {
  display: grid;
  gap: 3px;
  width: 100%;
  padding: 7px 9px;
  border: 0;
  border-radius: var(--agent-radius-sm, 6px);
  background: transparent;
  color: inherit;
  font: inherit;
  text-align: left;
  cursor: pointer;
}

.agent-history__item:hover {
  background: var(--agent-surface-hover, #eef1f5);
}

.agent-history__item.is-active {
  background: var(--agent-accent-soft, rgba(37, 99, 235, 0.1));
}

.agent-history__item-title {
  overflow: hidden;
  font-size: 12.5px;
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent-history__item.is-active .agent-history__item-title {
  color: var(--agent-accent, #2563eb);
}

.agent-history__item-preview {
  display: -webkit-box;
  overflow: hidden;
  color: var(--agent-muted, #657083);
  font-size: 11px;
  line-height: 1.4;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
}

.agent-history__item-meta {
  display: flex;
  align-items: center;
  gap: 6px;
  color: var(--agent-muted, #657083);
  font-size: 10px;
}

.agent-history__item-meta time {
  margin-left: auto;
}

.agent-history__sr-only {
  position: absolute;
  width: 1px;
  height: 1px;
  padding: 0;
  margin: -1px;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
  border: 0;
}
</style>
