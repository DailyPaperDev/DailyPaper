import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { BootstrapData } from "../types/api";

export interface DesktopRuntimeInfo {
  version: string;
  dataDir: string;
  databasePath: string;
  pdfDir: string;
  configPath: string;
}

export interface LegacyDataSummary {
  tables: Record<string, number>;
  paperCount: number;
  ratingCount: number;
  favoriteCount: number;
  annotationCount: number;
  pdfFileCount: number;
  pdfBytes: number;
  configFiles: string[];
  skippedEntries: string[];
}

export interface LegacyImportRequest {
  sourceDir: string;
  targetDir: string;
}

export type LegacyImportStage = "validate" | "database" | "pdfs" | "config" | "finalize";

export interface LegacyImportProgress {
  stage: LegacyImportStage;
  percent: number;
  completed: number;
  total: number;
}

export interface LegacyImportReport {
  sourceDir: string;
  targetDir: string;
  tables: Record<string, number>;
  paperCount: number;
  addedTables: string[];
  pdfFileCount: number;
  pdfBytes: number;
  copiedConfigFiles: string[];
  skippedEntries: string[];
  verified: boolean;
  sourcePreserved: boolean;
}

export const LEGACY_IMPORT_PROGRESS_EVENT = "legacy-import-progress";

export function getDesktopRuntimeInfo(): Promise<DesktopRuntimeInfo> {
  return invoke<DesktopRuntimeInfo>("get_runtime_info");
}

export function getDesktopBootstrap(): Promise<BootstrapData> {
  return invoke<BootstrapData>("get_bootstrap");
}

export function inspectLegacyData(sourceDir: string): Promise<LegacyDataSummary> {
  return invoke<LegacyDataSummary>("inspect_legacy_data", { sourceDir });
}

export function importLegacyData(request: LegacyImportRequest): Promise<LegacyImportReport> {
  return invoke<LegacyImportReport>("import_legacy_data", { request });
}

export function onLegacyImportProgress(
  handler: (progress: LegacyImportProgress) => void,
): Promise<UnlistenFn> {
  return listen<LegacyImportProgress>(LEGACY_IMPORT_PROGRESS_EVENT, (event) => {
    handler(event.payload);
  });
}
