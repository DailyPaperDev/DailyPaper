import type { SetupStatusResponse } from "../types/api";
import {
  changeDesktopSetupDataDir,
  completeDesktopOnboarding,
  getDesktopSetupStatus,
} from "./desktop";

export function getSetupStatusApi(): Promise<SetupStatusResponse> {
  return getDesktopSetupStatus();
}

export function changeDataDirApi(dataDir: string): Promise<SetupStatusResponse & { changed: boolean }> {
  return changeDesktopSetupDataDir(dataDir);
}

export function completeOnboardingApi(skipped = false): Promise<SetupStatusResponse> {
  return completeDesktopOnboarding(skipped);
}
