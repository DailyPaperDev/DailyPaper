import { invoke } from "@tauri-apps/api/core";

export interface DesktopRuntimeInfo {
  version: string;
  dataDir: string;
  databasePath: string;
  pdfDir: string;
  configPath: string;
}

export function getDesktopRuntimeInfo(): Promise<DesktopRuntimeInfo> {
  return invoke<DesktopRuntimeInfo>("get_runtime_info");
}
