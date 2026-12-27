<script setup lang="ts">
import { computed, nextTick, ref, watch, type ComponentPublicInstance } from "vue";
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
  (event: "rename", id: string, title: string): void;
  (event: "delete", id: string): void;
}>();

const resolvedLabels = computed(() => resolveAgentUiLabels(props.labels));
const query = ref(props.searchQuery ?? "");
const editingId = ref<string | null>(null);
const editingTitle = ref("");
const renameInput = ref<HTMLInputElement | null>(null);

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

function canRename(conversation: AgentConversationSummary): boolean {
  return !conversation.id.startsWith("hit:");
}

function setRenameInput(element: Element | ComponentPublicInstance | null): void {
  renameInput.value = element instanceof HTMLInputElement ? element : null;
}

function startRename(conversation: AgentConversationSummary, event?: Event): void {
  event?.stopPropagation();
  if (!canRename(conversation)) return;
  editingId.value = conversation.id;
  editingTitle.value = conversation.title ?? "";
  void nextTick(() => {
    renameInput.value?.focus();
    renameInput.value?.select();
  });
}

function cancelRename(): void {
  editingId.value = null;
  editingTitle.value = "";
}

function commitRename(conversation: AgentConversationSummary): void {
  if (editingId.value !== conversation.id) return;
  const title = editingTitle.value.trim();
  if (!title || title === (conversation.title ?? "").trim()) {
    cancelRename();
    return;
  }
  emit("rename", conversation.id, title);
  cancelRename();
}

function deleteConversation(conversation: AgentConversationSummary, event?: Event): void {
  event?.stopPropagation();
  if (!canRename(conversation)) return;
  emit("delete", conversation.id);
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
        <li
          v-for="(conversation, index) in visibleConversations"
          :key="conversation.id"
          class="agent-history__row"
          :style="{ '--agent-history-index': index }"
        >
          <div v-if="editingId === conversation.id" class="agent-history__rename">
            <input
              :ref="setRenameInput"
              v-model="editingTitle"
              type="text"
              class="agent-history__rename-input"
              :placeholder="resolvedLabels.renamePlaceholder"
              :aria-label="resolvedLabels.renameConversation"
              maxlength="120"
              @keydown.enter.prevent="commitRename(conversation)"
              @keydown.esc.prevent="cancelRename"
              @blur="commitRename(conversation)"
            >
            <button
              type="button"
              class="agent-history__rename-action is-save"
              :aria-label="resolvedLabels.renameSave"
              :title="resolvedLabels.renameSave"
              @mousedown.prevent
              @click="commitRename(conversation)"
            >
              <svg viewBox="0 0 16 16" aria-hidden="true">
                <path d="m3.5 8.5 3 3 6-7" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
              </svg>
            </button>
            <button
              type="button"
              class="agent-history__rename-action"
              :aria-label="resolvedLabels.renameCancel"
              :title="resolvedLabels.renameCancel"
              @mousedown.prevent
              @click="cancelRename"
            >
              <svg viewBox="0 0 16 16" aria-hidden="true">
                <path d="m4 4 8 8m0-8-8 8" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
              </svg>
            </button>
          </div>
          <div v-else class="agent-history__row-main">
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
            <button
              v-if="canRename(conversation)"
              type="button"
              class="agent-history__rename-trigger"
              :aria-label="resolvedLabels.renameConversation"
              :title="resolvedLabels.renameConversation"
              @click="startRename(conversation, $event)"
            >
              <svg viewBox="0 0 16 16" aria-hidden="true">
                <path d="m10.8 2.7 2.5 2.5-7.6 7.6-3.1.7.7-3.1 7.5-7.7Z" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" />
                <path d="m9.5 4 2.5 2.5" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" />
              </svg>
            </button>
            <button
              v-if="canRename(conversation)"
              type="button"
              class="agent-history__delete-trigger"
              :aria-label="resolvedLabels.deleteConversation"
              :title="resolvedLabels.deleteConversation"
              @click="deleteConversation(conversation, $event)"
            >
              <svg viewBox="0 0 16 16" aria-hidden="true">
                <path d="M3 4.5h10M6.5 4.5V3.2h3v1.3M5 4.5l.5 7.8h5l.5-7.8M6.8 6.8v3.8M9.2 6.8v3.8" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" />
              </svg>
            </button>
          </div>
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
  transition: background 150ms ease, transform 160ms cubic-bezier(0.34, 1.56, 0.64, 1), box-shadow 180ms ease;
}

.agent-history__new:hover {
  background: var(--agent-accent-soft-strong, rgba(37, 99, 235, 0.18));
  box-shadow: 0 6px 14px -10px color-mix(in srgb, var(--agent-accent, #2563eb) 72%, transparent);
  transform: translateY(-1px);
}

.agent-history__new:active {
  transform: scale(0.96);
}

.agent-history__new:focus-visible,
.agent-history__item:focus-visible,
.agent-history__rename-trigger:focus-visible,
.agent-history__delete-trigger:focus-visible,
.agent-history__rename-action:focus-visible,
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
  transition: border-color 160ms ease, background 160ms ease, box-shadow 180ms ease, color 160ms ease;
}

.agent-history__search:focus-within {
  border-color: color-mix(in srgb, var(--agent-accent, #2563eb) 46%, var(--agent-border, #dfe3ea));
  background: var(--agent-bg, #ffffff);
  color: var(--agent-accent, #2563eb);
  box-shadow: 0 0 0 3px color-mix(in srgb, var(--agent-accent-soft, rgba(37, 99, 235, 0.1)) 78%, transparent);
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
  transition: background 140ms ease, color 140ms ease, transform 140ms ease;
}

.agent-history__clear:hover {
  background: var(--agent-surface-hover, #eef1f5);
  color: var(--agent-text, #1c2430);
  transform: scale(1.08);
}

.agent-history__body {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 0 7px 10px;
  scrollbar-color: transparent transparent;
  scrollbar-width: thin;
  transition: scrollbar-color 160ms ease;
}

.agent-history__body:hover,
.agent-history__body:focus-within {
  scrollbar-color: var(--agent-scrollbar-thumb, rgba(100, 116, 139, 0.35)) transparent;
}

.agent-history__body::-webkit-scrollbar {
  width: 5px;
}

.agent-history__body::-webkit-scrollbar-thumb {
  border-radius: 999px;
  background: transparent;
}

.agent-history__body:hover::-webkit-scrollbar-thumb,
.agent-history__body:focus-within::-webkit-scrollbar-thumb {
  background: var(--agent-scrollbar-thumb, rgba(100, 116, 139, 0.35));
}

.agent-history__status {
  margin: 18px 8px;
  color: var(--agent-muted, #657083);
  font-size: 12px;
  line-height: 1.5;
  text-align: center;
  animation: agent-history-status-in 220ms ease both;
}

.agent-history__list {
  display: grid;
  gap: 3px;
  margin: 0;
  padding: 0;
  list-style: none;
}

.agent-history__row-main {
  position: relative;
}

.agent-history__rename-trigger,
.agent-history__delete-trigger {
  position: absolute;
  top: 7px;
  display: grid;
  place-items: center;
  width: 24px;
  height: 24px;
  padding: 0;
  border: 0;
  border-radius: 7px;
  background: color-mix(in srgb, var(--agent-bg, #ffffff) 88%, transparent);
  color: var(--agent-muted, #657083);
  opacity: 0;
  pointer-events: none;
  cursor: pointer;
  transition: opacity 150ms ease, background 140ms ease, color 140ms ease, transform 140ms ease;
}

.agent-history__rename-trigger {
  right: 32px;
}

.agent-history__delete-trigger {
  right: 6px;
}

.agent-history__rename-trigger svg,
.agent-history__delete-trigger svg {
  width: 13px;
  height: 13px;
}

.agent-history__row-main:hover .agent-history__rename-trigger,
.agent-history__row-main:focus-within .agent-history__rename-trigger,
.agent-history__row-main:hover .agent-history__delete-trigger,
.agent-history__row-main:focus-within .agent-history__delete-trigger {
  opacity: 1;
  pointer-events: auto;
}

.agent-history__rename-trigger:hover {
  background: var(--agent-accent-soft, rgba(37, 99, 235, 0.1));
  color: var(--agent-accent, #2563eb);
  transform: scale(1.05);
}

.agent-history__delete-trigger:hover {
  background: var(--agent-danger-soft, rgba(220, 38, 38, 0.12));
  color: var(--agent-danger, #dc2626);
  transform: scale(1.05);
}

.agent-history__rename {
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 5px 6px 5px 8px;
  border: 1px solid color-mix(in srgb, var(--agent-accent, #2563eb) 42%, var(--agent-border, #dfe3ea));
  border-radius: 9px;
  background: var(--agent-bg, #ffffff);
  box-shadow: 0 0 0 3px color-mix(in srgb, var(--agent-accent-soft, rgba(37, 99, 235, 0.1)) 75%, transparent);
  animation: agent-history-status-in 160ms ease both;
}

.agent-history__rename-input {
  min-width: 0;
  flex: 1;
  height: 26px;
  padding: 0 4px;
  border: 0;
  outline: 0;
  background: transparent;
  color: var(--agent-text, #1c2430);
  font: inherit;
  font-size: 12.5px;
  font-weight: 600;
}

.agent-history__rename-input::placeholder {
  color: var(--agent-muted, #657083);
  font-weight: 500;
}

.agent-history__rename-action {
  display: grid;
  place-items: center;
  width: 24px;
  height: 24px;
  flex: none;
  padding: 0;
  border: 0;
  border-radius: 7px;
  background: transparent;
  color: var(--agent-muted, #657083);
  cursor: pointer;
  transition: background 140ms ease, color 140ms ease, transform 140ms ease;
}

.agent-history__rename-action svg {
  width: 13px;
  height: 13px;
}

.agent-history__rename-action:hover {
  background: var(--agent-surface-hover, #eef1f5);
  color: var(--agent-text, #1c2430);
  transform: scale(1.05);
}

.agent-history__rename-action.is-save {
  color: var(--agent-accent, #2563eb);
}

.agent-history__rename-action.is-save:hover {
  background: var(--agent-accent-soft, rgba(37, 99, 235, 0.1));
}

.agent-history__item {
  position: relative;
  display: grid;
  gap: 3px;
  width: 100%;
  padding: 8px 58px 8px 10px;
  border: 0;
  border-radius: 9px;
  background: transparent;
  color: inherit;
  font: inherit;
  text-align: left;
  cursor: pointer;
  animation: agent-history-item-in 280ms cubic-bezier(0.22, 1, 0.36, 1) both;
  animation-delay: calc(var(--agent-history-index, 0) * 18ms);
  transition: background 150ms ease, transform 180ms cubic-bezier(0.22, 1, 0.36, 1), box-shadow 180ms ease;
}

.agent-history__item::before {
  position: absolute;
  top: 9px;
  bottom: 9px;
  left: 2px;
  width: 2px;
  border-radius: 2px;
  background: var(--agent-accent, #2563eb);
  content: "";
  opacity: 0;
  transform: scaleY(0.35);
  transition: opacity 160ms ease, transform 200ms cubic-bezier(0.22, 1, 0.36, 1);
}

.agent-history__item:hover {
  background: var(--agent-surface-hover, #eef1f5);
  transform: translateX(2px);
}

.agent-history__item.is-active {
  background: color-mix(in srgb, var(--agent-accent-soft, rgba(37, 99, 235, 0.1)) 88%, transparent);
  box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--agent-accent, #2563eb) 12%, transparent);
}

.agent-history__item.is-active::before {
  opacity: 1;
  transform: scaleY(1);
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

@keyframes agent-history-item-in {
  from {
    opacity: 0;
    transform: translateX(-6px);
  }
  to {
    opacity: 1;
    transform: translateX(0);
  }
}

@keyframes agent-history-status-in {
  from {
    opacity: 0;
  }
  to {
    opacity: 1;
  }
}

@media (prefers-reduced-motion: reduce) {
  .agent-history__item,
  .agent-history__status {
    animation: none;
  }

  .agent-history__new,
  .agent-history__search,
  .agent-history__clear,
  .agent-history__item,
  .agent-history__rename-trigger,
  .agent-history__delete-trigger,
  .agent-history__rename-action,
  .agent-history__item::before {
    transition: none;
  }
}
</style>
