import { defineStore } from "pinia";
import { ref } from "vue";
import { normalizeAgentMessages } from "@dailypaper/agent-ui-core";
import type { AgentUIMessage } from "@dailypaper/agent-ui-core";
import { errorMessage } from "../domain";
import {
  deleteAgentConversationApi,
  generateAgentFollowUpQuestionsApi,
  getAgentConversationApi,
  listAgentConversationsApi,
  listAgentConversationUserMessagesApi,
  renameAgentConversationApi,
  resolveAgentAnnotationsApi,
  searchAgentConversationsApi,
  type AgentAnnotation,
  type AgentConversationDetail,
  type AgentConversationMeta,
  type AgentConversationPageOptions,
  type AgentConversationSummary,
  type AgentConversationUserMessage,
  type AgentFollowUpQuestionsParams,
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

function normalizePaperId(value: string | null | undefined): string | null {
  const trimmed = value?.trim();
  return trimmed ? trimmed : null;
}

export interface AgentConversationWindow {
  detail: AgentConversationDetail;
  hasMore: boolean;
}

export const useAgentStore = defineStore("agent", () => {
  const conversations = ref<AgentConversationSummary[]>([]);
  const conversationsPaperId = ref<string | null>(null);
  const conversationsLoading = ref(false);
  const conversationsLoaded = ref(false);
  const conversationsError = ref("");
  let listSeq = 0;

  function switchConversationsPaper(paperId: string | null): void {
    if (conversationsPaperId.value === paperId) return;
    listSeq += 1;
    conversationsPaperId.value = paperId;
    conversations.value = [];
    conversationsLoading.value = false;
    conversationsLoaded.value = false;
    conversationsError.value = "";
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

  return {
    conversations,
    conversationsPaperId,
    conversationsLoading,
    conversationsLoaded,
    conversationsError,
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
  };
});
