import type {
  CollectorJournalsResponse,
  CollectorScheduleResponse,
  CollectorStatus,
} from "../types/api";
import { isTauri } from "@tauri-apps/api/core";
import {
  getDesktopCollectorJournals,
  getDesktopCollectorStatus,
  saveDesktopCollectorJournals,
  saveDesktopCollectorSchedule,
  triggerDesktopCollect,
} from "./desktop";
import { request } from "./http";

export function getCollectorStatusApi(): Promise<CollectorStatus> {
  if (isTauri()) return getDesktopCollectorStatus();
  return request<CollectorStatus>("/api/collect/status");
}

export function triggerCollectApi(apply: boolean, source: string | null = null): Promise<{ ok: boolean; running: boolean }> {
  if (isTauri()) return triggerDesktopCollect(apply, source);
  return request<{ ok: boolean; running: boolean }>("/api/collect/run", {
    method: "POST",
    body: JSON.stringify({ apply, source }),
  });
}

export function getCollectorJournalsApi(): Promise<CollectorJournalsResponse> {
  if (isTauri()) return getDesktopCollectorJournals();
  return request<CollectorJournalsResponse>("/api/collect/journals");
}

export function saveCollectorJournalsApi(journals: string[]): Promise<CollectorJournalsResponse> {
  if (isTauri()) return saveDesktopCollectorJournals(journals);
  return request<CollectorJournalsResponse>("/api/collect/journals", {
    method: "POST",
    body: JSON.stringify({ journals }),
  });
}

export function saveCollectorScheduleApi(
  times: string[],
  enabled: boolean,
): Promise<CollectorScheduleResponse> {
  if (isTauri()) return saveDesktopCollectorSchedule(times, enabled);
  return request<CollectorScheduleResponse>("/api/collect/schedule", {
    method: "POST",
    body: JSON.stringify({ times, enabled }),
  });
}
