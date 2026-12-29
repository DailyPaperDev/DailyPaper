import type { AnalyticsEvent } from "../types/api";
import { trackDesktopAnalytics } from "./desktop";

export const ANALYTICS_MAX_EVENTS_PER_BATCH = 25;
export const ANALYTICS_BATCH_DELAY_MS = 600;
export const ANALYTICS_MAX_QUEUE_SIZE = 100;
export const ANALYTICS_MAX_BURST_EVENTS = 20;
export const ANALYTICS_REFILL_INTERVAL_MS = 1000;
export const ANALYTICS_MIN_BATCH_INTERVAL_MS = 1000;
export const ANALYTICS_DEDUPE_WINDOW_MS = 1000;

export type AnalyticsSender = (events: AnalyticsEvent[]) => Promise<void>;

export interface AnalyticsBatcherOptions {
  send?: AnalyticsSender;
  maxBatchSize?: number;
  delayMs?: number;
  maxQueueSize?: number;
  maxBurstEvents?: number;
  refillIntervalMs?: number;
  minBatchIntervalMs?: number;
  dedupeWindowMs?: number;
}

export interface AnalyticsBatcher {
  enqueue(event: AnalyticsEvent): void;
  flush(): Promise<void>;
  dispose(): void;
}

export function trackAnalyticsEvents(events: AnalyticsEvent[]): Promise<void> {
  if (events.length === 0) return Promise.resolve();
  return trackDesktopAnalytics({ events }).then(
    () => undefined,
    () => undefined,
  );
}

function boundedInteger(value: number | undefined, fallback: number, minimum: number): number {
  const resolved = value === undefined || !Number.isFinite(value) ? fallback : Math.floor(value);
  return Math.max(minimum, resolved);
}

function eventFingerprint(event: AnalyticsEvent): string | null {
  try {
    const params = event.params;
    if (!params) return JSON.stringify({ name: event.name });
    const sortedParams: Record<string, unknown> = {};
    for (const key of Object.keys(params).sort()) sortedParams[key] = params[key];
    return JSON.stringify({ name: event.name, params: sortedParams });
  } catch {
    return null;
  }
}

export function createAnalyticsBatcher(options: AnalyticsBatcherOptions = {}): AnalyticsBatcher {
  const send = options.send ?? trackAnalyticsEvents;
  const batchSize = Math.min(
    ANALYTICS_MAX_EVENTS_PER_BATCH,
    boundedInteger(options.maxBatchSize, ANALYTICS_MAX_EVENTS_PER_BATCH, 1),
  );
  const delayMs = boundedInteger(options.delayMs, ANALYTICS_BATCH_DELAY_MS, 0);
  const maxQueueSize = Math.max(
    batchSize,
    boundedInteger(options.maxQueueSize, ANALYTICS_MAX_QUEUE_SIZE, batchSize),
  );
  const maxBurstEvents = boundedInteger(options.maxBurstEvents, ANALYTICS_MAX_BURST_EVENTS, 1);
  const refillIntervalMs = boundedInteger(options.refillIntervalMs, ANALYTICS_REFILL_INTERVAL_MS, 1);
  const minBatchIntervalMs = boundedInteger(
    options.minBatchIntervalMs,
    ANALYTICS_MIN_BATCH_INTERVAL_MS,
    0,
  );
  const dedupeWindowMs = boundedInteger(options.dedupeWindowMs, ANALYTICS_DEDUPE_WINDOW_MS, 0);
  const pending: AnalyticsEvent[] = [];
  const recentEvents = new Map<string, number>();
  let flushTimer: number | undefined;
  let paceTimer: number | undefined;
  let paceResolve: (() => void) | null = null;
  let drainPromise: Promise<void> | null = null;
  let disposed = false;
  let tokens = maxBurstEvents;
  let lastRefillAt = Date.now();
  let lastBatchStartedAt: number | null = null;

  function clearFlushTimer(): void {
    if (flushTimer === undefined) return;
    window.clearTimeout(flushTimer);
    flushTimer = undefined;
  }

  function cancelPacing(): void {
    if (paceTimer !== undefined) {
      window.clearTimeout(paceTimer);
      paceTimer = undefined;
    }
    const resolve = paceResolve;
    paceResolve = null;
    resolve?.();
  }

  function schedule(delay = delayMs): void {
    if (disposed || flushTimer !== undefined) return;
    flushTimer = window.setTimeout(() => {
      flushTimer = undefined;
      void flush();
    }, delay);
  }

  function refillTokens(now: number): void {
    if (now <= lastRefillAt) return;
    if (tokens >= maxBurstEvents) {
      lastRefillAt = now;
      return;
    }
    const periods = Math.floor((now - lastRefillAt) / refillIntervalMs);
    if (periods <= 0) return;
    const missing = maxBurstEvents - tokens;
    if (periods >= missing) {
      tokens = maxBurstEvents;
      lastRefillAt = now;
      return;
    }
    tokens += periods;
    lastRefillAt += periods * refillIntervalMs;
  }

  function takeToken(now: number): boolean {
    refillTokens(now);
    if (tokens < 1) return false;
    tokens -= 1;
    return true;
  }

  function pruneRecentEvents(now: number): void {
    for (const [fingerprint, seenAt] of recentEvents) {
      if (now - seenAt >= dedupeWindowMs) recentEvents.delete(fingerprint);
    }
  }

  function waitForPacing(): Promise<void> {
    if (minBatchIntervalMs <= 0 || lastBatchStartedAt === null) return Promise.resolve();
    const waitMs = lastBatchStartedAt + minBatchIntervalMs - Date.now();
    if (waitMs <= 0) return Promise.resolve();
    return new Promise((resolve) => {
      paceResolve = resolve;
      paceTimer = window.setTimeout(() => {
        paceTimer = undefined;
        paceResolve = null;
        resolve();
      }, waitMs);
    });
  }

  function flush(): Promise<void> {
    clearFlushTimer();
    if (disposed) return drainPromise ?? Promise.resolve();
    if (!drainPromise) {
      drainPromise = Promise.resolve().then(async () => {
        try {
          while (!disposed && pending.length > 0) {
            await waitForPacing();
            if (disposed || pending.length === 0) break;
            const batch = pending.splice(0, batchSize);
            lastBatchStartedAt = Date.now();
            try {
              await send(batch);
            } catch {}
          }
        } finally {
          drainPromise = null;
          if (!disposed && pending.length > 0) schedule();
        }
      });
    }
    return drainPromise;
  }

  function enqueue(event: AnalyticsEvent): void {
    if (disposed) return;
    const now = Date.now();
    if (dedupeWindowMs > 0) pruneRecentEvents(now);
    const fingerprint = dedupeWindowMs > 0 ? eventFingerprint(event) : null;
    if (fingerprint !== null) {
      const seenAt = recentEvents.get(fingerprint);
      if (seenAt !== undefined && now - seenAt < dedupeWindowMs) return;
    }
    if (!takeToken(now)) return;
    if (fingerprint !== null) recentEvents.set(fingerprint, now);
    if (pending.length >= maxQueueSize) pending.shift();
    pending.push(event);
    if (pending.length >= batchSize) {
      clearFlushTimer();
      void flush();
      return;
    }
    schedule();
  }

  function dispose(): void {
    disposed = true;
    clearFlushTimer();
    cancelPacing();
    pending.length = 0;
    recentEvents.clear();
  }

  return { enqueue, flush, dispose };
}
