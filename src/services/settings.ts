import type { AiFeatures, AiFeaturesResponse, AiSettingsResponse } from "../types/api";
import { saveDesktopAiSettings, getDesktopAiFeatures, saveDesktopAiFeatures } from "./desktop";

export function clearAiKeyApi(): Promise<AiSettingsResponse> {
  return saveDesktopAiSettings(null, true);
}

export function getAiFeaturesApi(): Promise<AiFeaturesResponse> {
  return getDesktopAiFeatures();
}

export function saveAiFeaturesApi(features: Partial<AiFeatures>): Promise<AiFeaturesResponse> {
  return saveDesktopAiFeatures(features);
}
