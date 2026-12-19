import type { AiFeatures, AiFeaturesResponse, AiSettingsResponse } from "../types/api";
import { request } from "./http";

export function getAiSettingsApi(): Promise<AiSettingsResponse> {
  return request<AiSettingsResponse>("/api/ai/settings");
}

export function saveAiKeyApi(apiKey: string): Promise<AiSettingsResponse> {
  return request<AiSettingsResponse>("/api/ai/settings", {
    method: "POST",
    body: JSON.stringify({ apiKey }),
  });
}

export function clearAiKeyApi(): Promise<AiSettingsResponse> {
  return request<AiSettingsResponse>("/api/ai/settings", {
    method: "POST",
    body: JSON.stringify({ clear: true }),
  });
}


export function getAiFeaturesApi(): Promise<AiFeaturesResponse> {
  return request<AiFeaturesResponse>("/api/ai/features");
}

export function saveAiFeaturesApi(features: Partial<AiFeatures>): Promise<AiFeaturesResponse> {
  return request<AiFeaturesResponse>("/api/ai/features", {
    method: "POST",
    body: JSON.stringify(features),
  });
}
