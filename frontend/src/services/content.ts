import { isTauri } from "@tauri-apps/api/core";
import type { BootstrapData } from "../types/api";
import { getDesktopBootstrap } from "./desktop";
import { request } from "./http";

export function fetchAppData(): Promise<BootstrapData> {
  if (isTauri()) return getDesktopBootstrap();
  return request<BootstrapData>("/api/data");
}
