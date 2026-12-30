import type {
  AiModelDiscoveryInput,
  AiModelDiscoveryResponse,
  AiProviderInput,
  AiProvidersResponse,
  ProviderTestResult,
} from "../types/api";
import {
  createDesktopAiProvider,
  deleteDesktopAiProvider,
  discoverDesktopAiModels,
  getDesktopAiProviders,
  setDefaultDesktopAiProvider,
  testDesktopAiProvider,
  updateDesktopAiProvider,
} from "./desktop";

export type ProviderInput = AiProviderInput;

export function getProvidersApi(): Promise<AiProvidersResponse> {
  return getDesktopAiProviders();
}

export function createProviderApi(input: ProviderInput): Promise<AiProvidersResponse> {
  return createDesktopAiProvider(input);
}

export function updateProviderApi(id: string, input: ProviderInput): Promise<AiProvidersResponse> {
  return updateDesktopAiProvider(id, input);
}

export function deleteProviderApi(id: string): Promise<AiProvidersResponse> {
  return deleteDesktopAiProvider(id);
}

export function setDefaultProviderApi(id: string): Promise<AiProvidersResponse> {
  return setDefaultDesktopAiProvider(id);
}

export function testProviderApi(id: string): Promise<ProviderTestResult> {
  return testDesktopAiProvider(id);
}

export function discoverModelsApi(input: AiModelDiscoveryInput): Promise<AiModelDiscoveryResponse> {
  return discoverDesktopAiModels(input);
}
