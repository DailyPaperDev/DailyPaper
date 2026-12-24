import type { CollectRangeRequest } from "../types/api";

export type CollectRangeMode = "days" | "custom";

export interface CollectRangeValue {
  mode: CollectRangeMode;
  days: number;
  since: string;
  until: string;
}

interface CollectRangePreview {
  since: string;
  until: string;
  days: number;
}

type CollectRangeErrorKey =
  | "invalidDays"
  | "invalidDates"
  | "invalidOrder"
  | "rangeTooLong";

export const COLLECT_RANGE_PRESETS = [7, 30, 90, 180] as const;
export const COLLECT_RANGE_MAX_DAYS = 3650;
const DEFAULT_COLLECT_RANGE_DAYS = 30;

const DAY_MS = 86_400_000;

function inclusiveDaySpan(since: string, until: string): number {
  return Math.round(
    (Date.parse(`${until}T00:00:00Z`) - Date.parse(`${since}T00:00:00Z`)) / DAY_MS,
  ) + 1;
}

export function isValidIsoDate(value: string): boolean {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(value)) return false;
  const [year, month, day] = value.split("-").map(Number);
  const date = new Date(Date.UTC(year, month - 1, day));
  return date.getUTCFullYear() === year
    && date.getUTCMonth() === month - 1
    && date.getUTCDate() === day;
}

function shiftIsoDate(value: string, deltaDays: number): string | null {
  if (!isValidIsoDate(value)) return null;
  const [year, month, day] = value.split("-").map(Number);
  const date = new Date(Date.UTC(year, month - 1, day) + deltaDays * DAY_MS);
  return date.toISOString().slice(0, 10);
}

function shanghaiToday(): string {
  return new Date(Date.now() + 8 * 3_600_000).toISOString().slice(0, 10);
}

export function defaultCollectRangeValue(days = DEFAULT_COLLECT_RANGE_DAYS): CollectRangeValue {
  const safeDays = Math.max(1, Math.min(COLLECT_RANGE_MAX_DAYS, Math.trunc(days)));
  const today = shanghaiToday();
  return {
    mode: "days",
    days: safeDays,
    since: shiftIsoDate(today, -(safeDays - 1)) ?? today,
    until: today,
  };
}

export function collectRangeError(value: CollectRangeValue): CollectRangeErrorKey | null {
  if (value.mode === "days") {
    if (
      !Number.isFinite(value.days)
      || !Number.isInteger(value.days)
      || value.days < 1
      || value.days > COLLECT_RANGE_MAX_DAYS
    ) {
      return "invalidDays";
    }
    return null;
  }
  if (!isValidIsoDate(value.since) || !isValidIsoDate(value.until)) return "invalidDates";
  if (value.since > value.until) return "invalidOrder";
  const span = inclusiveDaySpan(value.since, value.until);
  if (!Number.isFinite(span) || span > COLLECT_RANGE_MAX_DAYS) return "rangeTooLong";
  return null;
}

export function collectRangePreview(value: CollectRangeValue): CollectRangePreview | null {
  if (collectRangeError(value)) return null;
  if (value.mode === "days") {
    const until = shanghaiToday();
    const since = shiftIsoDate(until, -(value.days - 1));
    if (!since) return null;
    return { since, until, days: value.days };
  }
  return { since: value.since, until: value.until, days: inclusiveDaySpan(value.since, value.until) };
}

export function collectRangeRequest(value: CollectRangeValue): CollectRangeRequest | null {
  if (collectRangeError(value)) return null;
  if (value.mode === "days") return { days: value.days };
  return { since: value.since, until: value.until };
}
