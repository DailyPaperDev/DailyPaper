import type {
  CollectRangeRequest,
  CollectorArxivCategoriesResponse,
  CollectorBiorxivCategoriesResponse,
  CollectorJournalsResponse,
  CollectorProgress,
  CollectorScheduleResponse,
  CollectorStatus,
} from "../types/api";
import {
  getDesktopCollectorArxivCategories,
  getDesktopCollectorBiorxivCategories,
  getDesktopCollectorJournals,
  getDesktopCollectorStatus,
  onDesktopCollectorProgress,
  saveDesktopCollectorArxivCategories,
  saveDesktopCollectorBiorxivCategories,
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
): Promise<{ running: boolean }> {
  return triggerDesktopCollect(apply, source, range);
}

export function getCollectorJournalsApi(): Promise<CollectorJournalsResponse> {
  return getDesktopCollectorJournals();
}

export function saveCollectorJournalsApi(journals: string[]): Promise<CollectorJournalsResponse> {
  return saveDesktopCollectorJournals(journals);
}

export function getCollectorArxivCategoriesApi(): Promise<CollectorArxivCategoriesResponse> {
  return getDesktopCollectorArxivCategories();
}

export function saveCollectorArxivCategoriesApi(
  categories: string[],
): Promise<CollectorArxivCategoriesResponse> {
  return saveDesktopCollectorArxivCategories(categories);
}

export function getCollectorBiorxivCategoriesApi(): Promise<CollectorBiorxivCategoriesResponse> {
  return getDesktopCollectorBiorxivCategories();
}

export function saveCollectorBiorxivCategoriesApi(
  categories: string[],
): Promise<CollectorBiorxivCategoriesResponse> {
  return saveDesktopCollectorBiorxivCategories(categories);
}

export function saveCollectorScheduleApi(
  times: string[],
  enabled: boolean,
): Promise<CollectorScheduleResponse> {
  return saveDesktopCollectorSchedule(times, enabled);
}
