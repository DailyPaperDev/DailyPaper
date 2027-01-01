import { defineStore } from "pinia";
import { ref, watch } from "vue";
import { normalizeAgentMessages } from "@dailypaper/agent-ui-core";
import type { AgentUIMessage } from "@dailypaper/agent-ui-core";
import { errorMessage } from "../domain";
import { useContentStore } from "./content";
import {
  compactAgentConversationApi,
  deleteAgentConversationApi,
  deleteAgentMemoryApi,
  generateAgentFollowUpQuestionsApi,
  getAgentContextStatusApi,
  getAgentConversationApi,
  listAgentConversationsApi,
  listAgentConversationUserMessagesApi,
  listAgentMemoriesApi,
  renameAgentConversationApi,
  resetAgentMemoriesApi,
  resolveAgentAnnotationsApi,
  searchAgentConversationsApi,
  searchAgentMemoriesApi,
  type AgentAnnotation,
  type AgentCompactConversationResponse,
  type AgentCompaction,
  type AgentConversationDetail,
  type AgentConversationMeta,
  type AgentConversationPageOptions,
  type AgentConversationSummary,
  type AgentConversationUserMessage,
  type AgentFollowUpQuestionsParams,
  type AgentListMemoriesParams,
  type AgentResetMemoriesParams,
  type AgentResolveAnnotationsParams,
  type AgentSearchHit,
} from "../services/agent";
import {
  agentContextIsCompressing,
  agentContextMemoryEnabled,
  normalizeAgentCompaction,
  normalizeAgentCompactions,
  normalizeAgentContextStatus,
  normalizeAgentMemoryRecords,
  normalizeAgentMemorySearchHits,
  type AgentCompactionCheckpoint,
  type AgentContextStatus,
  type AgentMemoryRecord,
  type AgentMemoryScopeFilter,
  type AgentMemorySearchHit,
  type AgentMemorySearchQuery,
} from "../types/agentContext";

function normalizeConversationMeta(
  raw: AgentConversationMeta | undefined,
  fallbackId: string,
): AgentConversationMeta {
  const conversationId = raw?.conversationId?.trim() || raw?.id?.trim() || fallbackId;
  const createdAt = raw?.createdAt ?? "";
  return {
    ...(raw ?? {}),
    conversationId,
    id: raw?.id ?? conversationId,
    title: raw?.title ?? "",
    createdAt,
    updatedAt: raw?.updatedAt ?? createdAt,
    messageCount: raw?.messageCount ?? 0,
  };
}

function normalizeConversationDetail(
  raw: AgentConversationDetail | null | undefined,
  fallbackId: string,
): AgentConversationDetail {
  const messages: AgentUIMessage[] = normalizeAgentMessages(
    Array.isArray(raw?.messages) ? raw.messages : [],
  );
  const compactions: AgentCompaction[] = normalizeAgentCompactions(raw?.compactions)
    .map((checkpoint) => ({
      ...checkpoint,
      id: checkpoint.id,
      summary: checkpoint.summary ?? "",
      upToIndex: checkpoint.upToIndex ?? 0,
      createdAt: checkpoint.createdAt ?? "",
    }));
  return {
    meta: normalizeConversationMeta(raw?.meta, fallbackId),
    messages,
    compactions,
  };
}

function normalizePaperId(value: string | null | undefined): string | null {
  const trimmed = value?.trim();
  return trimmed ? trimmed : null;
}

export interface AgentConversationWindow {
  detail: AgentConversationDetail;
  hasMore: boolean;
}

export const useAgentStore = defineStore("agent", () => {
  const content = useContentStore();
  const conversations = ref<AgentConversationSummary[]>([]);
  const conversationsPaperId = ref<string | null>(null);
  const conversationsLoading = ref(false);
  const conversationsLoaded = ref(false);
  const conversationsError = ref("");
  const contextStatus = ref<AgentContextStatus | null>(null);
  const contextStatusLoading = ref(false);
  const contextStatusError = ref("");
  const contextStatusConversationId = ref<string | null>(null);
  const compacting = ref(false);
  const memories = ref<AgentMemoryRecord[]>([]);
  const memoriesLoading = ref(false);
  const memoriesError = ref("");
  const memoriesTotal = ref(0);
  const usedMemories = ref<AgentMemoryRecord[]>([]);
  const usedMemoryIds = ref<string[]>([]);
  const memoryQuery = ref("");
  const memoryScope = ref<AgentMemoryScopeFilter>("all");
  const deletingMemoryIds = ref<string[]>([]);
  let listSeq = 0;
  let contextStatusSeq = 0;
  let memorySeq = 0;
  let compactInFlight = false;

  function resetContextState(): void {
    contextStatusSeq += 1;
    contextStatusConversationId.value = null;
    contextStatus.value = null;
    contextStatusLoading.value = false;
    contextStatusError.value = "";
    compacting.value = false;
    usedMemories.value = [];
    usedMemoryIds.value = [];
  }

  function resetMemoryState(): void {
    memorySeq += 1;
    memories.value = [];
    memoriesLoading.value = false;
    memoriesError.value = "";
    memoriesTotal.value = 0;
    memoryQuery.value = "";
    memoryScope.value = "all";
    usedMemories.value = [];
    usedMemoryIds.value = [];
    deletingMemoryIds.value = [];
  }

  function resetConversationContextState(): void {
    resetContextState();
    resetMemoryState();
  }

  function switchConversationsPaper(paperId: string | null): void {
    if (conversationsPaperId.value === paperId) return;
    listSeq += 1;
    conversationsPaperId.value = paperId;
    conversations.value = [];
    conversationsLoading.value = false;
    conversationsLoaded.value = false;
    conversationsError.value = "";
    resetConversationContextState();
  }

  async function refreshConversations(
    paperId?: string,
    silent = false,
  ): Promise<AgentConversationSummary[]> {
    const requestedPaperId = normalizePaperId(paperId);
    if (requestedPaperId && conversationsPaperId.value !== requestedPaperId) {
      switchConversationsPaper(requestedPaperId);
    }
    const targetPaperId = requestedPaperId ?? conversationsPaperId.value;
    if (!targetPaperId) {
      switchConversationsPaper(null);
      return conversations.value;
    }
    const seq = ++listSeq;
    if (!silent) conversationsLoading.value = true;
    conversationsError.value = "";
    try {
      const response = await listAgentConversationsApi(targetPaperId);
      if (seq !== listSeq || conversationsPaperId.value !== targetPaperId) {
        return conversations.value;
      }
      if (!response || response.ok === false) {
        throw new Error("Failed to load conversations");
      }
      const items = Array.isArray(response.conversations)
        ? response.conversations.filter((item): item is AgentConversationSummary => Boolean(item?.id))
        : [];
      conversations.value = items.filter(
        (item) => normalizePaperId(item.paperId) === targetPaperId,
      );
      conversationsLoaded.value = true;
      return conversations.value;
    } catch (error) {
      if (seq !== listSeq || conversationsPaperId.value !== targetPaperId) {
        return conversations.value;
      }
      conversationsError.value = errorMessage(error);
      return conversations.value;
    } finally {
      if (seq === listSeq) conversationsLoading.value = false;
    }
  }

  async function ensureConversations(paperId?: string): Promise<void> {
    const requestedPaperId = normalizePaperId(paperId);
    if (requestedPaperId && conversationsPaperId.value !== requestedPaperId) {
      switchConversationsPaper(requestedPaperId);
    }
    const targetPaperId = requestedPaperId ?? conversationsPaperId.value;
    if (!targetPaperId) return;
    if (conversationsPaperId.value !== targetPaperId) return;
    if (conversationsLoaded.value || conversationsLoading.value) return;
    await refreshConversations(targetPaperId);
  }

  async function loadConversation(conversationId: string): Promise<AgentConversationDetail> {
    resetContextForConversation(conversationId);
    const response = await getAgentConversationApi(conversationId);
    if (!response || response.ok === false || !response.conversation) {
      throw new Error("Failed to load conversation");
    }
    return normalizeConversationDetail(response.conversation, conversationId);
  }

  async function loadConversationWindow(
    conversationId: string,
    options?: AgentConversationPageOptions,
  ): Promise<AgentConversationWindow> {
    resetContextForConversation(conversationId);
    const response = await getAgentConversationApi(conversationId, options);
    if (!response || response.ok === false || !response.conversation) {
      throw new Error("Failed to load conversation");
    }
    return {
      detail: normalizeConversationDetail(response.conversation, conversationId),
      hasMore: response.hasMore === true,
    };
  }

  async function listConversationUserMessages(
    conversationId: string,
  ): Promise<AgentConversationUserMessage[]> {
    const normalizedId = conversationId.trim();
    if (!normalizedId) return [];
    const response = await listAgentConversationUserMessagesApi(normalizedId);
    if (!response || response.ok === false) {
      throw new Error("Failed to load conversation outline");
    }
    return Array.isArray(response.messages)
      ? response.messages.filter((message) => (
        Boolean(message?.id) && typeof message.text === "string"
      ))
      : [];
  }

  async function renameConversation(
    conversationId: string,
    title: string,
  ): Promise<AgentConversationDetail> {
    const normalizedId = conversationId.trim();
    const normalizedTitle = title.trim();
    if (!normalizedId) throw new Error("Conversation id is required");
    if (!normalizedTitle) throw new Error("Conversation title is required");
    const response = await renameAgentConversationApi(normalizedId, normalizedTitle);
    if (!response || response.ok === false || !response.conversation) {
      throw new Error("Failed to rename conversation");
    }
    const detail = normalizeConversationDetail(response.conversation, normalizedId);
    const nextTitle = detail.meta.title?.trim() || normalizedTitle;
    const existing = conversations.value.find((item) => item.id === normalizedId);
    const updated: AgentConversationSummary = {
      ...(existing ?? { id: normalizedId }),
      title: nextTitle,
      ...(detail.meta.paperId ? { paperId: detail.meta.paperId } : {}),
      ...(detail.meta.attachmentId ? { attachmentId: detail.meta.attachmentId } : {}),
      ...(detail.meta.createdAt ? { createdAt: detail.meta.createdAt } : {}),
      ...(detail.meta.updatedAt ? { updatedAt: detail.meta.updatedAt } : {}),
      ...(detail.meta.messageCount !== undefined ? { messageCount: detail.meta.messageCount } : {}),
      ...(detail.meta.compactedAt ? { compactedAt: detail.meta.compactedAt } : {}),
    };
    conversations.value = existing
      ? conversations.value.map((item) => (item.id === normalizedId ? updated : item))
      : [updated, ...conversations.value];
    return detail;
  }

  async function deleteConversation(conversationId: string): Promise<void> {
    const normalizedId = conversationId.trim();
    if (!normalizedId) throw new Error("Conversation id is required");
    const response = await deleteAgentConversationApi(normalizedId);
    if (!response || response.ok === false) {
      throw new Error("Failed to delete conversation");
    }
    conversations.value = conversations.value.filter((item) => item.id !== normalizedId);
    if (contextStatusConversationId.value === normalizedId) {
      resetConversationContextState();
    }
  }

  function applyContextStatus(
    raw: unknown,
    expectedConversationId?: string | null,
  ): AgentContextStatus | null {
    const status = normalizeAgentContextStatus(raw);
    if (!status) return contextStatus.value;
    const expected = normalizePaperId(expectedConversationId);
    const boundId = contextStatusConversationId.value;
    const incomingId = status.conversationId;
    if (expected) {
      if (incomingId && incomingId !== expected) return contextStatus.value;
      if (boundId && boundId !== expected) return contextStatus.value;
    } else if (incomingId && boundId && incomingId !== boundId) {
      return contextStatus.value;
    }
    const currentId = expected ?? incomingId ?? boundId;
    if (currentId) contextStatusConversationId.value = currentId;
    contextStatus.value = status;
    if (agentContextIsCompressing(status)) {
      compacting.value = true;
    } else if (!compactInFlight) {
      compacting.value = false;
    }
    if (status.memoryEnabled === false) {
      resetMemoryState();
    } else {
      const incomingMemories = status.usedMemories;
      const incomingMemoryIds = status.usedMemoryIds;
      if (incomingMemories?.length) {
        usedMemories.value = normalizeAgentMemoryRecords(status.usedMemories);
      }
      if (incomingMemoryIds?.length) {
        usedMemoryIds.value = incomingMemoryIds;
        if (!incomingMemories?.length) {
          const ids = new Set(incomingMemoryIds);
          usedMemories.value = usedMemories.value.filter((memory) => ids.has(memory.id));
        }
      } else if (incomingMemories?.length) {
        usedMemoryIds.value = usedMemories.value.map((memory) => memory.id);
      }
    }
    return status;
  }

  function applyMemoryUsageMetadata(metadata: Record<string, unknown> | null | undefined): void {
    if (!metadata) return;
    const contextRecord = typeof metadata.context === "object"
      && metadata.context !== null
      && !Array.isArray(metadata.context)
      ? metadata.context as Record<string, unknown>
      : null;
    if (!memoryAccessEnabled()) {
      resetMemoryState();
    } else {
      const rawMemories = metadata.usedMemories ?? metadata.used_memories;
      const rawIds = metadata.usedMemoryIds
        ?? metadata.used_memory_ids
        ?? contextRecord?.usedMemoryIds
        ?? contextRecord?.used_memory_ids;
      if (rawMemories !== undefined) {
        usedMemories.value = normalizeAgentMemoryRecords(rawMemories);
      }
      if (rawIds !== undefined) {
        usedMemoryIds.value = Array.isArray(rawIds)
          ? rawIds
            .map((id) => (typeof id === "string" ? id.trim() : ""))
            .filter(Boolean)
          : [];
        if (rawMemories === undefined) {
          const ids = new Set(usedMemoryIds.value);
          usedMemories.value = usedMemories.value.filter((memory) => ids.has(memory.id));
        }
      } else if (rawMemories !== undefined) {
        usedMemoryIds.value = usedMemories.value.map((memory) => memory.id);
      }
    }
    if (!contextRecord) return;
    const estimatedInput = contextRecord.estimatedInputTokens
      ?? contextRecord.estimated_input_tokens;
    const actualPrompt = contextRecord.actualPromptTokens
      ?? contextRecord.actual_prompt_tokens;
    const latestCheckpointId = contextRecord.latestCheckpointId
      ?? contextRecord.latest_checkpoint_id;
    if (
      typeof estimatedInput !== "number"
      && typeof actualPrompt !== "number"
      && typeof latestCheckpointId !== "string"
    ) {
      return;
    }
    const base: Record<string, unknown> = {
      ...(contextStatus.value ?? {}),
    };
    if (!base.conversationId && contextStatusConversationId.value) {
      base.conversationId = contextStatusConversationId.value;
    }
    if (typeof estimatedInput === "number" && Number.isFinite(estimatedInput)) {
      base.estimatedInputTokens = estimatedInput;
    }
    if (typeof actualPrompt === "number" && Number.isFinite(actualPrompt)) {
      base.actualPromptTokens = actualPrompt;
    }
    if (typeof latestCheckpointId === "string" && latestCheckpointId.trim()) {
      base.latestCheckpointId = latestCheckpointId.trim();
    }
    const normalized = normalizeAgentContextStatus(base);
    if (normalized) contextStatus.value = normalized;
  }

  function clearUsedMemories(): void {
    usedMemories.value = [];
    usedMemoryIds.value = [];
  }

  function clearCompactionState(): void {
    if (compactInFlight) return;
    compacting.value = false;
    const status = contextStatus.value;
    if (!status || !agentContextIsCompressing(status)) return;
    contextStatus.value = {
      ...status,
      compacting: false,
      compressing: false,
      compactionStatus: "idle",
      compaction_status: "idle",
    };
  }

  function memoryAccessEnabled(): boolean {
    return content.aiFeatures.agentMemory
      && agentContextMemoryEnabled(contextStatus.value) !== false;
  }

  function compactionResponseDetail(
    response: { message?: string; reason?: string } | null | undefined,
  ): string {
    return response?.message?.trim() || response?.reason?.trim() || "";
  }

  async function loadContextStatus(
    conversationId: string,
    providerId?: string,
    model?: string,
  ): Promise<AgentContextStatus | null> {
    const normalizedId = conversationId.trim();
    if (!normalizedId) {
      resetContextState();
      return null;
    }
    if (contextStatusConversationId.value && contextStatusConversationId.value !== normalizedId) {
      contextStatus.value = null;
      usedMemories.value = [];
      usedMemoryIds.value = [];
    }
    contextStatusConversationId.value = normalizedId;
    const seq = ++contextStatusSeq;
    contextStatusLoading.value = true;
    contextStatusError.value = "";
    try {
      const response = await getAgentContextStatusApi({
        conversationId: normalizedId,
        ...(providerId?.trim() ? { providerId: providerId.trim() } : {}),
        ...(model?.trim() ? { model: model.trim() } : {}),
      });
      if (seq !== contextStatusSeq || contextStatusConversationId.value !== normalizedId) {
        return contextStatus.value;
      }
      if (!response || response.ok === false) {
        throw new Error("Failed to load context status");
      }
      if (!response.status) return contextStatus.value;
      return applyContextStatus(response.status, normalizedId);
    } catch (error) {
      if (seq === contextStatusSeq && contextStatusConversationId.value === normalizedId) {
        contextStatusError.value = errorMessage(error);
      }
      return contextStatus.value;
    } finally {
      if (seq === contextStatusSeq) contextStatusLoading.value = false;
    }
  }

  async function compactConversation(
    conversationId: string,
    providerId?: string,
    model?: string,
  ): Promise<AgentCompactConversationResponse | null> {
    const normalizedId = conversationId.trim();
    if (!normalizedId) throw new Error("Conversation id is required");
    if (compactInFlight) return null;
    compactInFlight = true;
    compacting.value = true;
    contextStatusError.value = "";
    const seq = contextStatusSeq;
    try {
      const response = await compactAgentConversationApi({
        conversationId: normalizedId,
        mode: "manual",
        ...(providerId?.trim() ? { providerId: providerId.trim() } : {}),
        ...(model?.trim() ? { model: model.trim() } : {}),
      });
      if (seq !== contextStatusSeq) return response ?? null;
      if (!response || response.ok === false) {
        contextStatusError.value = compactionResponseDetail(response)
          || "Failed to compact conversation";
        return response ?? null;
      }
      if (
        response.status
        && (!contextStatusConversationId.value || contextStatusConversationId.value === normalizedId)
      ) {
        applyContextStatus(response.status, normalizedId);
      } else if (!response.status) {
        await loadContextStatus(normalizedId, providerId, model);
      }
      const compaction = normalizeAgentCompaction(response.compaction);
      if (compaction && contextStatus.value && !contextStatus.value.latestCheckpoint) {
        contextStatus.value = { ...contextStatus.value, latestCheckpoint: compaction };
      }
      if (response.outcome === "failed") {
        contextStatusError.value = compactionResponseDetail(response)
          || "Failed to compact conversation";
      }
      return response;
    } catch (error) {
      if (seq === contextStatusSeq) {
        contextStatusError.value = errorMessage(error);
      }
      return null;
    } finally {
      compactInFlight = false;
      clearCompactionState();
    }
  }

  async function loadMemories(
    paperId?: string | null,
    conversationId?: string | null,
  ): Promise<AgentMemoryRecord[]> {
    if (!memoryAccessEnabled()) {
      resetMemoryState();
      return [];
    }
    const seq = ++memorySeq;
    memoriesLoading.value = true;
    memoriesError.value = "";
    const params: AgentListMemoriesParams = { includeInactive: false, limit: 50 };
    const normalizedPaperId = normalizePaperId(paperId);
    const normalizedConversationId = normalizePaperId(conversationId);
    if (normalizedPaperId) params.paperId = normalizedPaperId;
    if (normalizedConversationId) params.conversationId = normalizedConversationId;
    if (memoryScope.value !== "all") params.scope = memoryScope.value;
    try {
      const response = await listAgentMemoriesApi(params);
      if (seq !== memorySeq) return memories.value;
      if (!response || response.ok === false) {
        throw new Error("Failed to load memories");
      }
      memories.value = normalizeAgentMemoryRecords(response.memories);
      memoriesTotal.value = memories.value.length;
      return memories.value;
    } catch (error) {
      if (seq === memorySeq) memoriesError.value = errorMessage(error);
      return memories.value;
    } finally {
      if (seq === memorySeq) memoriesLoading.value = false;
    }
  }

  function buildMemorySearchQuery(
    queryInput: string | AgentMemorySearchQuery,
    paperId?: string | null,
    conversationId?: string | null,
  ): AgentMemorySearchQuery {
    if (typeof queryInput === "string") {
      const query: AgentMemorySearchQuery = {
        query: queryInput.trim(),
        includeInactive: false,
        limit: 50,
      };
      if (memoryScope.value !== "all") query.scopes = [memoryScope.value];
      if (normalizePaperId(paperId)) query.paperId = normalizePaperId(paperId);
      if (normalizePaperId(conversationId)) query.conversationId = normalizePaperId(conversationId);
      return query;
    }
    const query: AgentMemorySearchQuery = { ...queryInput };
    if (query.query !== undefined) query.query = query.query.trim();
    if (!query.paperId && !query.paper_id) {
      const normalizedPaperId = normalizePaperId(paperId);
      if (normalizedPaperId) query.paperId = normalizedPaperId;
    }
    if (!query.conversationId && !query.conversation_id) {
      const normalizedConversationId = normalizePaperId(conversationId);
      if (normalizedConversationId) query.conversationId = normalizedConversationId;
    }
    if (!query.scopes && !query.scope && memoryScope.value !== "all") {
      query.scopes = [memoryScope.value];
    }
    return query;
  }

  async function searchMemories(
    queryInput: string | AgentMemorySearchQuery,
    paperId?: string | null,
    conversationId?: string | null,
  ): Promise<AgentMemorySearchHit[]> {
    if (!memoryAccessEnabled()) {
      resetMemoryState();
      return [];
    }
    const query = buildMemorySearchQuery(queryInput, paperId, conversationId);
    memoryQuery.value = query.query ?? "";
    const seq = ++memorySeq;
    memoriesLoading.value = true;
    memoriesError.value = "";
    try {
      const response = await searchAgentMemoriesApi(query);
      if (seq !== memorySeq) return [];
      if (!response || response.ok === false) {
        throw new Error("Failed to search memories");
      }
      const hits = normalizeAgentMemorySearchHits(response.hits);
      memories.value = hits.map((hit) => hit.memory);
      memoriesTotal.value = hits.length;
      return hits;
    } catch (error) {
      if (seq === memorySeq) memoriesError.value = errorMessage(error);
      return [];
    } finally {
      if (seq === memorySeq) memoriesLoading.value = false;
    }
  }

  async function deleteMemory(memoryId: string): Promise<boolean> {
    const normalizedId = memoryId.trim();
    if (!normalizedId || !memoryAccessEnabled()) return false;
    memorySeq += 1;
    memoriesLoading.value = false;
    memoriesError.value = "";
    deletingMemoryIds.value = [...deletingMemoryIds.value, normalizedId];
    try {
      const response = await deleteAgentMemoryApi(normalizedId);
      if (!response || response.ok === false) {
        throw new Error("Failed to delete memory");
      }
      if (!response.deleted) return false;
      memories.value = memories.value.filter((memory) => memory.id !== normalizedId);
      memoriesTotal.value = Math.max(0, memoriesTotal.value - 1);
      usedMemories.value = usedMemories.value.filter((memory) => memory.id !== normalizedId);
      usedMemoryIds.value = usedMemoryIds.value.filter((id) => id !== normalizedId);
      if (contextStatus.value && typeof contextStatus.value.memoryCount === "number") {
        contextStatus.value = {
          ...contextStatus.value,
          memoryCount: Math.max(0, contextStatus.value.memoryCount - 1),
        };
      }
      return true;
    } catch (error) {
      memoriesError.value = errorMessage(error);
      return false;
    } finally {
      deletingMemoryIds.value = deletingMemoryIds.value.filter((id) => id !== normalizedId);
    }
  }

  async function resetMemories(params: AgentResetMemoriesParams = {}): Promise<number> {
    if (!memoryAccessEnabled()) {
      resetMemoryState();
      return 0;
    }
    memorySeq += 1;
    memoriesLoading.value = false;
    memoriesError.value = "";
    try {
      const response = await resetAgentMemoriesApi(params);
      if (!response || response.ok === false) {
        throw new Error("Failed to reset memories");
      }
      memories.value = [];
      memoriesTotal.value = 0;
      usedMemories.value = [];
      usedMemoryIds.value = [];
      if (contextStatus.value && typeof contextStatus.value.memoryCount === "number") {
        contextStatus.value = {
          ...contextStatus.value,
          memoryCount: Math.max(0, contextStatus.value.memoryCount - response.deleted),
        };
      }
      return response.deleted ?? 0;
    } catch (error) {
      memoriesError.value = errorMessage(error);
      return 0;
    }
  }

  async function searchConversations(
    query: string,
    paperId?: string,
    limit = 30,
  ): Promise<AgentSearchHit[]> {
    const normalized = query.trim();
    if (!normalized) return [];
    const targetPaperId = normalizePaperId(paperId) ?? conversationsPaperId.value;
    if (!targetPaperId) return [];
    const response = await searchAgentConversationsApi(normalized, targetPaperId, limit);
    if (!response || response.ok === false) {
      throw new Error("Failed to search conversations");
    }
    return Array.isArray(response.hits) ? response.hits : [];
  }

  async function resolveAnnotations(
    params: AgentResolveAnnotationsParams,
  ): Promise<AgentAnnotation[]> {
    const response = await resolveAgentAnnotationsApi(params);
    if (!response || response.ok === false) {
      throw new Error("Failed to resolve annotations");
    }
    return Array.isArray(response.annotations) ? response.annotations : [];
  }

  async function generateFollowUpQuestions(
    params: AgentFollowUpQuestionsParams,
  ): Promise<string[]> {
    const conversationId = params.conversationId.trim();
    const messageId = params.messageId.trim();
    if (!conversationId || !messageId) {
      throw new Error("Conversation id and message id are required");
    }
    const response = await generateAgentFollowUpQuestionsApi({
      ...params,
      conversationId,
      messageId,
    });
    if (!response || response.ok === false) {
      throw new Error("Failed to generate follow-up questions");
    }
    return Array.isArray(response.questions)
      ? response.questions
        .map((question) => (typeof question === "string" ? question.trim() : ""))
        .filter(Boolean)
        .slice(0, 3)
      : [];
  }

  function resetContextForConversation(conversationId: string): void {
    const normalizedId = normalizePaperId(conversationId);
    if (!normalizedId) return;
    if (
      contextStatusConversationId.value
      && contextStatusConversationId.value !== normalizedId
    ) {
      resetConversationContextState();
    }
  }

  watch(
    () => [content.aiFeatures.agentMemory, agentContextMemoryEnabled(contextStatus.value)] as const,
    ([featureEnabled, statusEnabled]) => {
      if (!featureEnabled || statusEnabled === false) resetMemoryState();
    },
  );

  return {
    conversations,
    conversationsPaperId,
    conversationsLoading,
    conversationsLoaded,
    conversationsError,
    contextStatus,
    contextStatusLoading,
    contextStatusError,
    contextStatusConversationId,
    compacting,
    memories,
    memoriesLoading,
    memoriesError,
    memoriesTotal,
    usedMemories,
    usedMemoryIds,
    memoryQuery,
    memoryScope,
    deletingMemoryIds,
    refreshConversations,
    ensureConversations,
    loadConversation,
    loadConversationWindow,
    listConversationUserMessages,
    renameConversation,
    deleteConversation,
    searchConversations,
    resolveAnnotations,
    generateFollowUpQuestions,
    loadContextStatus,
    applyContextStatus,
    compactConversation,
    loadMemories,
    listMemories: loadMemories,
    searchMemories,
    deleteMemory,
    resetMemories,
    applyMemoryUsageMetadata,
    clearUsedMemories,
    resetContextState,
    clearCompactionState,
    resetMemoryState,
    resetConversationContextState,
  };
});
