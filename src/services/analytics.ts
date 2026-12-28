import type { AnalyticsEvent } from "../types/api";
import { trackDesktopAnalytics } from "./desktop";

export const ANALYTICS_MAX_EVENTS_PER_BATCH = 25;
export const ANALYTICS_BATCH_DELAY_MS = 600;
export const ANALYTICS_MAX_QUEUE_SIZE = 100;

export type AnalyticsSender = (events: AnalyticsEvent[]) => Promise<void>;

export interface AnalyticsBatcherOptions {
  send?: AnalyticsSender;
  maxBatchSize?: number;
  delayMs?: number;
  maxQueueSize?: number;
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

export function createAnalyticsBatcher(options: AnalyticsBatcherOptions = {}): AnalyticsBatcher {
  const send = options.send ?? trackAnalyticsEvents;
  const batchSize = Math.min(
    ANALYTICS_MAX_EVENTS_PER_BATCH,
    Math.max(1, Math.floor(options.maxBatchSize ?? ANALYTICS_MAX_EVENTS_PER_BATCH)),
  );
  const delayMs = Math.max(0, Math.floor(options.delayMs ?? ANALYTICS_BATCH_DELAY_MS));
  const maxQueueSize = Math.max(batchSize, Math.floor(options.maxQueueSize ?? ANALYTICS_MAX_QUEUE_SIZE));
  const pending: AnalyticsEvent[] = [];
  let timer: number | undefined;
  let drainPromise: Promise<void> | null = null;
  let disposed = false;

  function clearTimer(): void {
    if (timer === undefined) return;
    window.clearTimeout(timer);
    timer = undefined;
  }

  function schedule(delay = delayMs): void {
    if (disposed || timer !== undefined) return;
    timer = window.setTimeout(() => {
      timer = undefined;
      void flush();
    }, delay);
  }

  function flush(): Promise<void> {
    clearTimer();
    if (disposed) return drainPromise ?? Promise.resolve();
    if (!drainPromise) {
      drainPromise = Promise.resolve().then(async () => {
        try {
          while (pending.length > 0) {
            const batch = pending.splice(0, batchSize);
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
    if (pending.length >= maxQueueSize) pending.shift();
    pending.push(event);
    if (pending.length >= batchSize) {
      clearTimer();
      void flush();
      return;
    }
    schedule();
  }

  function dispose(): void {
    disposed = true;
    clearTimer();
    pending.length = 0;
  }

  return { enqueue, flush, dispose };
}
