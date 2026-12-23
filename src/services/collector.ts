import type {
  CollectRangeRequest,
  CollectorJournalsResponse,
  CollectorProgress,
  CollectorScheduleResponse,
  CollectorStatus,
} from "../types/api";
import {
  getDesktopCollectorJournals,
  getDesktopCollectorStatus,
  onDesktopCollectorProgress,
  saveDesktopCollectorJournals,
  saveDesktopCollectorSchedule,
  triggerDesktopCollect,
} from "./desktop";

export function getCollectorStatusApi(): Promise<CollectorStatus> {
  return getDesktopCollectorStatus();
}

export function onCollectorProgressApi(
  handler: (progress: CollectorProgress) => void,
): Promise<() => void> {
  return onDesktopCollectorProgress(handler);
}

export function triggerCollectApi(
  apply: boolean,
  source: string | null = null,
  range: CollectRangeRequest | null = null,
): Promise<{ ok: boolean; running: boolean }> {
  return triggerDesktopCollect(apply, source, range);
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
