import { isTauri } from "@tauri-apps/api/core";
import type {
  AiProvidersResponse,
  ProviderTestResult,
} from "../types/api";
import {
  createDesktopAiProvider,
  deleteDesktopAiProvider,
  getDesktopAiProviders,
  setDefaultDesktopAiProvider,
  testDesktopAiProvider,
  updateDesktopAiProvider,
} from "./desktop";
import { request } from "./http";

export interface ProviderInput {
  name?: string;
  providerType?: string;
  baseUrl?: string;
  model?: string;
  apiKey?: string;
  isDefault?: boolean;
  clearApiKey?: boolean;
}

export function getProvidersApi(): Promise<AiProvidersResponse> {
  if (isTauri()) return getDesktopAiProviders();
  return request<AiProvidersResponse>("/api/ai/providers");
}

export function createProviderApi(input: ProviderInput): Promise<AiProvidersResponse> {
  if (isTauri()) return createDesktopAiProvider(input);
  return request<AiProvidersResponse>("/api/ai/providers", {
    method: "POST",
    body: JSON.stringify(input),
  });
}

export function updateProviderApi(id: string, input: ProviderInput): Promise<AiProvidersResponse> {
  if (isTauri()) return updateDesktopAiProvider(id, input);
  return request<AiProvidersResponse>(`/api/ai/providers/${encodeURIComponent(id)}`, {
    method: "PATCH",
    body: JSON.stringify(input),
  });
}

export function deleteProviderApi(id: string): Promise<AiProvidersResponse> {
  if (isTauri()) return deleteDesktopAiProvider(id);
  return request<AiProvidersResponse>(`/api/ai/providers/${encodeURIComponent(id)}`, {
    method: "DELETE",
  });
}

export function setDefaultProviderApi(id: string): Promise<AiProvidersResponse> {
  if (isTauri()) return setDefaultDesktopAiProvider(id);
  return request<AiProvidersResponse>(`/api/ai/providers/${encodeURIComponent(id)}/default`, {
    method: "POST",
  });
}

export function testProviderApi(id: string): Promise<ProviderTestResult> {
  if (isTauri()) return testDesktopAiProvider(id);
  return request<ProviderTestResult>(`/api/ai/providers/${encodeURIComponent(id)}/test`, {
    method: "POST",
  });
}
