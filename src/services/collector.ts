import type {
  CollectorJournalsResponse,
  CollectorScheduleResponse,
  CollectorStatus,
} from "../types/api";
import {
  getDesktopCollectorJournals,
  getDesktopCollectorStatus,
  saveDesktopCollectorJournals,
  saveDesktopCollectorSchedule,
  triggerDesktopCollect,
} from "./desktop";

export function getCollectorStatusApi(): Promise<CollectorStatus> {
  return getDesktopCollectorStatus();
}

export function triggerCollectApi(apply: boolean, source: string | null = null): Promise<{ ok: boolean; running: boolean }> {
  return triggerDesktopCollect(apply, source);
}

export function getCollectorJournalsApi(): Promise<CollectorJournalsResponse> {
  return getDesktopCollectorJournals();
}

export function saveCollectorJournalsApi(journals: string[]): Promise<CollectorJournalsResponse> {
  return saveDesktopCollectorJournals(journals);
}

export function saveCollectorScheduleApi(
  times: string[],
  enabled: boolean,
): Promise<CollectorScheduleResponse> {
  return saveDesktopCollectorSchedule(times, enabled);
}
