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

export function getLocalPathsApi(): Promise<PathsResponse> {
  return getDesktopLocalPaths();
}

export function migrateDataDirApi(dataDir: string): Promise<PathMigrationStartResponse> {
  return startDesktopDataMigration(dataDir);
}

export function getPathMigrationStatusApi(): Promise<PathMigrationStatusResponse> {
  return getDesktopPathMigrationStatus();
}
