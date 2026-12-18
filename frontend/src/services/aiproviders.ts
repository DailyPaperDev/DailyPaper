import type {
  AiProvider,
  AiProvidersResponse,
  ProviderTestResult,
} from "../types/api";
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
  return request<AiProvidersResponse>("/api/ai/providers");
}

export function createProviderApi(input: ProviderInput): Promise<AiProvidersResponse> {
  return request<AiProvidersResponse>("/api/ai/providers", {
    method: "POST",
    body: JSON.stringify(input),
  });
}

export function updateProviderApi(id: string, input: ProviderInput): Promise<AiProvidersResponse> {
  return request<AiProvidersResponse>(`/api/ai/providers/${encodeURIComponent(id)}`, {
    method: "PATCH",
    body: JSON.stringify(input),
  });
}

export function deleteProviderApi(id: string): Promise<AiProvidersResponse> {
  return request<AiProvidersResponse>(`/api/ai/providers/${encodeURIComponent(id)}`, {
    method: "DELETE",
  });
}

export function setDefaultProviderApi(id: string): Promise<AiProvidersResponse> {
  return request<AiProvidersResponse>(`/api/ai/providers/${encodeURIComponent(id)}/default`, {
    method: "POST",
  });
}

export function testProviderApi(id: string): Promise<ProviderTestResult> {
  return request<ProviderTestResult>(`/api/ai/providers/${encodeURIComponent(id)}/test`, {
    method: "POST",
  });
}

export function activeProvider(providers: AiProvider[], defaultId: string | null): AiProvider | null {
  return providers.find((item) => item.id === defaultId) ?? providers[0] ?? null;
}
