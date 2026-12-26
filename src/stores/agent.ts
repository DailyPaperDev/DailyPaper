import { defineStore } from "pinia";
import { ref } from "vue";
import { normalizeAgentMessages } from "@dailypaper/agent-ui-core";
import type { AgentUIMessage } from "@dailypaper/agent-ui-core";
import { errorMessage } from "../domain";
import {
  getAgentConversationApi,
  listAgentConversationsApi,
  resolveAgentAnnotationsApi,
  searchAgentConversationsApi,
  type AgentAnnotation,
  type AgentConversationDetail,
  type AgentConversationMeta,
  type AgentConversationSummary,
  type AgentResolveAnnotationsParams,
  type AgentSearchHit,
} from "../services/agent";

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
  return {
    meta: normalizeConversationMeta(raw?.meta, fallbackId),
    messages,
    compactions: Array.isArray(raw?.compactions) ? raw.compactions : [],
  };
}

export const useAgentStore = defineStore("agent", () => {
  const conversations = ref<AgentConversationSummary[]>([]);
  const conversationsLoading = ref(false);
  const conversationsLoaded = ref(false);
  const conversationsError = ref("");
  let listSeq = 0;

  async function refreshConversations(silent = false): Promise<AgentConversationSummary[]> {
    const seq = ++listSeq;
    if (!silent) conversationsLoading.value = true;
    conversationsError.value = "";
    try {
      const response = await listAgentConversationsApi();
      if (seq !== listSeq) return conversations.value;
      if (!response || response.ok === false) {
        throw new Error("Failed to load conversations");
      }
      conversations.value = Array.isArray(response.conversations)
        ? response.conversations.filter((item): item is AgentConversationSummary => Boolean(item?.id))
        : [];
      conversationsLoaded.value = true;
      return conversations.value;
    } catch (error) {
      if (seq !== listSeq) return conversations.value;
      conversationsError.value = errorMessage(error);
      return conversations.value;
    } finally {
      if (seq === listSeq) conversationsLoading.value = false;
    }
  }

  async function ensureConversations(): Promise<void> {
    if (conversationsLoaded.value || conversationsLoading.value) return;
    await refreshConversations();
  }

  async function loadConversation(conversationId: string): Promise<AgentConversationDetail> {
    const response = await getAgentConversationApi(conversationId);
    if (!response || response.ok === false || !response.conversation) {
      throw new Error("Failed to load conversation");
    }
    return normalizeConversationDetail(response.conversation, conversationId);
  }

  async function searchConversations(query: string, limit = 30): Promise<AgentSearchHit[]> {
    const normalized = query.trim();
    if (!normalized) return [];
    const response = await searchAgentConversationsApi(normalized, limit);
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

  return {
    conversations,
    conversationsLoading,
    conversationsLoaded,
    conversationsError,
    refreshConversations,
    ensureConversations,
    loadConversation,
    searchConversations,
    resolveAnnotations,
  };
});
