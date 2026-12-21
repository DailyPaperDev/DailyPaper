import { isTauri } from "@tauri-apps/api/core";
import type { AiFeatures, AiFeaturesResponse, AiSettingsResponse } from "../types/api";
import { saveDesktopAiSettings, getDesktopAiFeatures, saveDesktopAiFeatures } from "./desktop";
import { request } from "./http";

export function clearAiKeyApi(): Promise<AiSettingsResponse> {
  if (isTauri()) return saveDesktopAiSettings(null, true);
  return request<AiSettingsResponse>("/api/ai/settings", {
    method: "POST",
    body: JSON.stringify({ clear: true }),
  });
}

export function getAiFeaturesApi(): Promise<AiFeaturesResponse> {
  if (isTauri()) return getDesktopAiFeatures();
  return request<AiFeaturesResponse>("/api/ai/features");
}

export function saveAiFeaturesApi(features: Partial<AiFeatures>): Promise<AiFeaturesResponse> {
  if (isTauri()) return saveDesktopAiFeatures(features);
  return request<AiFeaturesResponse>("/api/ai/features", {
    method: "POST",
    body: JSON.stringify(features),
  });
}
