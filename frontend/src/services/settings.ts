import type { AiSettingsResponse } from "../types/api";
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
