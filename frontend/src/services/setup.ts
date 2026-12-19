import type { SetupStatusResponse } from "../types/api";
import { request } from "./http";

export function getSetupStatusApi(): Promise<SetupStatusResponse> {
  return request<SetupStatusResponse>("/api/setup/status");
}

export function changeDataDirApi(dataDir: string): Promise<SetupStatusResponse & { changed: boolean }> {
  return request<SetupStatusResponse & { changed: boolean }>("/api/setup/data-dir", {
    method: "POST",
    body: JSON.stringify({ dataDir }),
  });
}

export function completeOnboardingApi(skipped = false): Promise<SetupStatusResponse> {
  return request<SetupStatusResponse>("/api/setup/complete", {
    method: "POST",
    body: JSON.stringify({ skipped }),
  });
}
