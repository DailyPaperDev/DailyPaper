import type {
  PathMigrationStartResponse,
  PathMigrationStatusResponse,
  PathsResponse,
} from "../types/api";
import { request } from "./http";

export function getLocalPathsApi(): Promise<PathsResponse> {
  return request<PathsResponse>("/api/paths");
}

export function migrateDataDirApi(dataDir: string): Promise<PathMigrationStartResponse> {
  return request<PathMigrationStartResponse>("/api/paths/migrate", {
    method: "POST",
    body: JSON.stringify({ dataDir }),
  });
}

export function getPathMigrationStatusApi(): Promise<PathMigrationStatusResponse> {
  return request<PathMigrationStatusResponse>("/api/paths/migrate/status");
}
