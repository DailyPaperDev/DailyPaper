import type { PreferencesResponse } from "../types/api";
import { request } from "./http";

export function getPreferencesApi(): Promise<PreferencesResponse> {
  return request<PreferencesResponse>("/api/preferences");
}
