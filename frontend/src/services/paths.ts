import { isTauri } from "@tauri-apps/api/core";
import type {
  PathMigrationStartResponse,
  PathMigrationStatusResponse,
  PathsResponse,
} from "../types/api";
import {
  getDesktopLocalPaths,
  getDesktopPathMigrationStatus,
  startDesktopDataMigration,
} from "./desktop";
import { request } from "./http";

export function getLocalPathsApi(): Promise<PathsResponse> {
  if (isTauri()) return getDesktopLocalPaths();
  return request<PathsResponse>("/api/paths");
}

export function migrateDataDirApi(dataDir: string): Promise<PathMigrationStartResponse> {
  if (isTauri()) return startDesktopDataMigration(dataDir);
  return request<PathMigrationStartResponse>("/api/paths/migrate", {
    method: "POST",
    body: JSON.stringify({ dataDir }),
  });
}

export function getPathMigrationStatusApi(): Promise<PathMigrationStatusResponse> {
  if (isTauri()) return getDesktopPathMigrationStatus();
  return request<PathMigrationStatusResponse>("/api/paths/migrate/status");
}
