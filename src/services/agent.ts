import { Channel, invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import type { AgentArtifactSavePayload } from "@dailypaper/agent-ui-vue";
import type {
  AgentReasoningEffort,
  AgentStreamChunk,
  AgentUIMessage,
} from "@dailypaper/agent-ui-core";
import type {
  AgentTauriRunRequest,
  AgentTauriSnapshotSubmission,
} from "@dailypaper/agent-ui-tauri";
import type { PdfAnnotation } from "../types/api";

export type AgentResolveAction = "keep" | "discard";
export type AgentAnnotationStatus = "pending" | "confirmed" | "discarded";

export interface AgentAnnotation extends PdfAnnotation {
  attachmentId?: string | null;
  source?: "user" | "agent";
  status?: AgentAnnotationStatus;
  conversationId?: string | null;
  runId?: string | null;
  toolCallId?: string | null;
}

export interface AgentConversationMeta {
  conversationId?: string;
  id?: string;
  paperId?: string;
  attachmentId?: string;
  title?: string;
  createdAt?: string;
  updatedAt?: string;
  messageCount?: number;
  compactedAt?: string;
}

export interface AgentCompaction {
  id: string;
  summary: string;
  upToIndex: number;
  createdAt: string;
  model?: string;
}

export interface AgentConversationDetail {
  meta: AgentConversationMeta;
  messages: AgentUIMessage[];
  compactions?: AgentCompaction[];
}

export interface AgentConversationSummary {
  id: string;
  paperId?: string;
  attachmentId?: string;
  title?: string;
  preview?: string;
  createdAt?: string;
  updatedAt?: string;
  messageCount?: number;
  compactedAt?: string;
}

export interface AgentConversationsResponse {
  ok: boolean;
  conversations: AgentConversationSummary[];
}

export interface AgentConversationResponse {
  ok: boolean;
  conversation: AgentConversationDetail;
  hasMore?: boolean;
}

export interface AgentConversationUserMessage {
  id: string;
  text: string;
  createdAt?: string;
}

export interface AgentConversationUserMessagesResponse {
  ok: boolean;
  messages: AgentConversationUserMessage[];
}

export interface AgentConversationPageOptions {
  beforeMessageId?: string;
  limit?: number;
}

export interface AgentFollowUpQuestionsParams {
  conversationId: string;
  messageId: string;
  providerId?: string;
  model?: string;
  language?: string;
}

export interface AgentFollowUpQuestionsResponse {
  ok: boolean;
  questions: string[];
}

export interface AgentDeleteConversationResponse {
  ok: boolean;
}

export interface AgentSearchHit {
  conversationId: string;
  messageId: string;
  role: string;
  textSnippet: string;
  createdAt: string;
  rank: number;
}

export interface AgentSearchResponse {
  ok: boolean;
  hits: AgentSearchHit[];
}

export interface AgentResolveAnnotationsParams {
  paperId: string;
  action: AgentResolveAction;
  annotationIds?: string[];
  conversationId?: string | null;
}

export interface AgentResolveAnnotationsResponse {
  ok: boolean;
  annotations: AgentAnnotation[];
}

export interface AgentArtifactSaveResponse {
  ok: boolean;
}

export interface AgentArtifactSaveDialogOptions {
  title?: string;
  filterName?: string;
}

export interface AgentRunRequestInput {
  conversationId?: string;
  message?: AgentUIMessage;
  messages?: AgentUIMessage[];
  reasoning?: AgentReasoningEffort;
  providerId?: string;
  model?: string;
  context?: AgentTauriRunRequest["context"];
}

export function startAgentRunApi(
  request: AgentRunRequestInput,
  onEvent: Channel<AgentStreamChunk>,
): Promise<unknown> {
  return invoke("start_agent_run", { request, onEvent });
}

export function cancelAgentRunApi(runId: string): Promise<void> {
  return invoke<void>("cancel_agent_run", { runId });
}

export function submitAgentSnapshotApi(snapshot: AgentTauriSnapshotSubmission): Promise<void> {
  return invoke<void>("submit_agent_snapshot", { snapshot });
}

export function listAgentConversationsApi(
  paperId?: string,
): Promise<AgentConversationsResponse> {
  const normalized = paperId?.trim();
  if (normalized) {
    return invoke<AgentConversationsResponse>("list_agent_conversations", { paperId: normalized });
  }
  return invoke<AgentConversationsResponse>("list_agent_conversations");
}

export function getAgentConversationApi(
  conversationId: string,
  options?: AgentConversationPageOptions,
): Promise<AgentConversationResponse> {
  const args: Record<string, unknown> = { conversationId };
  const beforeMessageId = options?.beforeMessageId?.trim();
  if (beforeMessageId) args.beforeMessageId = beforeMessageId;
  if (options?.limit !== undefined) args.limit = options.limit;
  return invoke<AgentConversationResponse>("get_agent_conversation", args);
}

export function renameAgentConversationApi(
  conversationId: string,
  title: string,
): Promise<AgentConversationResponse> {
  return invoke<AgentConversationResponse>("rename_agent_conversation", { conversationId, title });
}

export function listAgentConversationUserMessagesApi(
  conversationId: string,
): Promise<AgentConversationUserMessagesResponse> {
  return invoke<AgentConversationUserMessagesResponse>(
    "list_agent_conversation_user_messages",
    { conversationId },
  );
}

export function generateAgentFollowUpQuestionsApi(
  params: AgentFollowUpQuestionsParams,
): Promise<AgentFollowUpQuestionsResponse> {
  const args: Record<string, unknown> = {
    conversationId: params.conversationId.trim(),
    messageId: params.messageId.trim(),
  };
  const providerId = params.providerId?.trim();
  const model = params.model?.trim();
  const language = params.language?.trim();
  if (providerId) args.providerId = providerId;
  if (model) args.model = model;
  if (language) args.language = language;
  return invoke<AgentFollowUpQuestionsResponse>("generate_agent_follow_up_questions", args);
}

export function deleteAgentConversationApi(
  conversationId: string,
): Promise<AgentDeleteConversationResponse> {
  return invoke<AgentDeleteConversationResponse>("delete_agent_conversation", { conversationId });
}

export function searchAgentConversationsApi(
  query: string,
  paperId?: string,
  limit?: number,
): Promise<AgentSearchResponse> {
  const args: Record<string, unknown> = { query };
  const normalizedPaperId = paperId?.trim();
  if (normalizedPaperId) args.paperId = normalizedPaperId;
  if (limit !== undefined) args.limit = limit;
  return invoke<AgentSearchResponse>("search_agent_conversations", args);
}

export function resolveAgentAnnotationsApi(
  params: AgentResolveAnnotationsParams,
): Promise<AgentResolveAnnotationsResponse> {
  const args: Record<string, unknown> = {
    paperId: params.paperId,
    action: params.action,
  };
  if (params.annotationIds !== undefined) args.annotationIds = params.annotationIds;
  if (params.conversationId) args.conversationId = params.conversationId;
  return invoke<AgentResolveAnnotationsResponse>("resolve_agent_annotations", args);
}

export function saveAgentArtifactApi(
  path: string,
  content: string,
): Promise<AgentArtifactSaveResponse> {
  return invoke<AgentArtifactSaveResponse>("save_agent_artifact", { path, content });
}

function ensureArtifactExtension(path: string, extension: string): string {
  if (!extension) return path;
  const normalized = path.trim();
  const separator = Math.max(normalized.lastIndexOf("/"), normalized.lastIndexOf("\\"));
  const base = normalized.slice(separator + 1);
  const dot = base.lastIndexOf(".");
  if (dot > 0 && dot < base.length - 1) return normalized;
  return `${normalized}.${extension}`;
}

export async function saveAgentArtifactWithDialog(
  payload: AgentArtifactSavePayload,
  options: AgentArtifactSaveDialogOptions = {},
): Promise<boolean> {
  const filename = payload.filename.trim();
  if (!filename) throw new Error("Missing artifact filename");
  const mediaType = payload.mediaType.toLowerCase();
  const extension = mediaType.includes("svg")
    ? "svg"
    : mediaType.includes("html")
      ? "html"
      : filename.includes(".")
        ? filename.slice(filename.lastIndexOf(".") + 1).replace(/[^a-z0-9]/gi, "")
        : "txt";
  const selectedPath = await save({
    title: options.title ?? filename,
    defaultPath: filename,
    filters: [{
      name: options.filterName ?? extension.toUpperCase(),
      extensions: extension ? [extension] : [],
    }],
  });
  if (typeof selectedPath !== "string" || !selectedPath.trim()) return false;
  const targetPath = ensureArtifactExtension(selectedPath, extension);
  const result = await saveAgentArtifactApi(targetPath, payload.content);
  if (!result.ok) throw new Error("Failed to save artifact");
  return true;
}
