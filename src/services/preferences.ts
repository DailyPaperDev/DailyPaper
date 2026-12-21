import type { PreferencesResponse } from "../types/api";
import { getDesktopPreferences } from "./desktop";

export function getPreferencesApi(): Promise<PreferencesResponse> {
  return getDesktopPreferences();
}
