import { invoke } from "@tauri-apps/api/core";
import type { BootstrapData } from "../types/api";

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

export function getDesktopBootstrap(): Promise<BootstrapData> {
  return invoke<BootstrapData>("get_bootstrap");
}
