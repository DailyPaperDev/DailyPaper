import { isTauri } from "@tauri-apps/api/core";
import type { SetupStatusResponse } from "../types/api";
import {
  changeDesktopSetupDataDir,
  completeDesktopOnboarding,
  getDesktopSetupStatus,
} from "./desktop";
import { request } from "./http";

export function getSetupStatusApi(): Promise<SetupStatusResponse> {
  if (isTauri()) return getDesktopSetupStatus();
  return request<SetupStatusResponse>("/api/setup/status");
}

export function changeDataDirApi(dataDir: string): Promise<SetupStatusResponse & { changed: boolean }> {
  if (isTauri()) return changeDesktopSetupDataDir(dataDir);
  return request<SetupStatusResponse & { changed: boolean }>("/api/setup/data-dir", {
    method: "POST",
    body: JSON.stringify({ dataDir }),
  });
}

export function completeOnboardingApi(skipped = false): Promise<SetupStatusResponse> {
  if (isTauri()) return completeDesktopOnboarding(skipped);
  return request<SetupStatusResponse>("/api/setup/complete", {
    method: "POST",
    body: JSON.stringify({ skipped }),
  });
}
