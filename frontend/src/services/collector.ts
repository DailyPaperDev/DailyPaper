import type {
  CollectorJournalsResponse,
  CollectorScheduleResponse,
  CollectorStatus,
} from "../types/api";
import { request } from "./http";

export function getCollectorStatusApi(): Promise<CollectorStatus> {
  return request<CollectorStatus>("/api/collect/status");
}

export function triggerCollectApi(apply: boolean, source: string | null = null): Promise<{ ok: boolean; running: boolean }> {
  return request<{ ok: boolean; running: boolean }>("/api/collect/run", {
    method: "POST",
    body: JSON.stringify({ apply, source }),
  });
}

export function getCollectorJournalsApi(): Promise<CollectorJournalsResponse> {
  return request<CollectorJournalsResponse>("/api/collect/journals");
}

export function saveCollectorJournalsApi(journals: string[]): Promise<CollectorJournalsResponse> {
  return request<CollectorJournalsResponse>("/api/collect/journals", {
    method: "POST",
    body: JSON.stringify({ journals }),
  });
}

export function getCollectorScheduleApi(): Promise<CollectorScheduleResponse> {
  return request<CollectorScheduleResponse>("/api/collect/schedule");
}

export function saveCollectorScheduleApi(
  times: string[],
  enabled: boolean,
): Promise<CollectorScheduleResponse> {
  return request<CollectorScheduleResponse>("/api/collect/schedule", {
    method: "POST",
    body: JSON.stringify({ times, enabled }),
  });
}
