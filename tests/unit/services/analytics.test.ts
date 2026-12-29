import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AnalyticsEvent } from "../../../src/types/api";

const hoisted = vi.hoisted(() => ({
  invoke: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: hoisted.invoke,
}));

import { createAnalyticsBatcher, trackAnalyticsEvents } from "../../../src/services/analytics";

beforeEach(() => {
  hoisted.invoke.mockReset();
  hoisted.invoke.mockResolvedValue({ ok: true, status: "processed" });
});

describe("analytics service", () => {
  it("forwards an event batch through the desktop IPC wrapper", async () => {
    const events = [{ name: "app_open", params: { window: "main" } }];

    await trackAnalyticsEvents(events);

    expect(hoisted.invoke).toHaveBeenCalledWith("ga_track_events", {
      request: { events },
    });
  });

  it("does not reject callers when the analytics transport fails", async () => {
    hoisted.invoke.mockRejectedValueOnce(new Error("analytics disabled"));

    await expect(trackAnalyticsEvents([{ name: "app_open" }])).resolves.toBeUndefined();
  });

  it("skips IPC when the event batch is empty", async () => {
    await trackAnalyticsEvents([]);

    expect(hoisted.invoke).not.toHaveBeenCalled();
  });
});

describe("analytics batcher", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it("batches queued events after the delay window", async () => {
    vi.useFakeTimers();
    const send = vi.fn(async (_events: AnalyticsEvent[]) => undefined);
    const batcher = createAnalyticsBatcher({ send, delayMs: 600 });
    const events = [
      { name: "page_view", params: { page: "recommend" } },
      { name: "app_open", params: { window: "main" } },
    ];

    for (const event of events) batcher.enqueue(event);
    expect(send).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(599);
    expect(send).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);

    expect(send).toHaveBeenCalledTimes(1);
    expect(send).toHaveBeenCalledWith(events);
    batcher.dispose();
  });

  it("splits more than 25 events into serial batches", async () => {
    const send = vi.fn(async (_events: AnalyticsEvent[]) => undefined);
    const batcher = createAnalyticsBatcher({
      send,
      delayMs: 600,
      maxBurstEvents: 26,
      minBatchIntervalMs: 0,
    });
    const events = Array.from({ length: 26 }, (_, index) => ({
      name: "ui_action",
      params: { index },
    }));

    for (const event of events) batcher.enqueue(event);
    await batcher.flush();

    expect(send.mock.calls.map(([batch]) => batch.map((event) => event.params?.index))).toEqual([
      Array.from({ length: 25 }, (_, index) => index),
      [25],
    ]);
    batcher.dispose();
  });

  it("never sends two batches concurrently", async () => {
    const releases: Array<() => void> = [];
    let active = 0;
    let maxActive = 0;
    const send = vi.fn(async (_events: AnalyticsEvent[]) => {
      active += 1;
      maxActive = Math.max(maxActive, active);
      await new Promise<void>((resolve) => releases.push(resolve));
      active -= 1;
    });
    const batcher = createAnalyticsBatcher({
      send,
      maxBatchSize: 2,
      delayMs: 600,
      minBatchIntervalMs: 0,
    });

    batcher.enqueue({ name: "first_event" });
    batcher.enqueue({ name: "second_event" });
    batcher.enqueue({ name: "third_event" });
    batcher.enqueue({ name: "fourth_event" });
    for (let index = 0; index < 4; index += 1) await Promise.resolve();

    expect(send).toHaveBeenCalledTimes(1);
    expect(maxActive).toBe(1);
    releases[0]();
    for (let index = 0; index < 6; index += 1) await Promise.resolve();
    expect(send).toHaveBeenCalledTimes(2);
    expect(maxActive).toBe(1);
    releases[1]();
    await batcher.flush();
    expect(maxActive).toBe(1);
    batcher.dispose();
  });

  it("continues draining after a failed send", async () => {
    const send = vi.fn(async (_events: AnalyticsEvent[]) => undefined)
      .mockRejectedValueOnce(new Error("offline"))
      .mockResolvedValueOnce(undefined);
    const batcher = createAnalyticsBatcher({
      send,
      maxBatchSize: 1,
      delayMs: 600,
      minBatchIntervalMs: 0,
    });

    batcher.enqueue({ name: "first_event" });
    batcher.enqueue({ name: "second_event" });
    await batcher.flush();

    expect(send).toHaveBeenCalledTimes(2);
    batcher.dispose();
  });

  it("caps a burst of events and refills the token bucket over time", async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-01-01T00:00:00.000Z"));
    const send = vi.fn(async (_events: AnalyticsEvent[]) => undefined);
    const batcher = createAnalyticsBatcher({
      send,
      delayMs: 600,
      maxBurstEvents: 3,
      refillIntervalMs: 1000,
      minBatchIntervalMs: 0,
    });

    for (let index = 0; index < 5; index += 1) {
      batcher.enqueue({ name: "ui_action", params: { index } });
    }
    await batcher.flush();

    expect(send).toHaveBeenCalledTimes(1);
    expect(send.mock.calls[0]?.[0].map((event) => event.params?.index)).toEqual([0, 1, 2]);
    send.mockClear();

    batcher.enqueue({ name: "ui_action", params: { index: 5 } });
    await batcher.flush();
    expect(send).not.toHaveBeenCalled();

    await vi.advanceTimersByTimeAsync(1000);
    batcher.enqueue({ name: "ui_action", params: { index: 6 } });
    await batcher.flush();
    expect(send).toHaveBeenCalledTimes(1);
    expect(send.mock.calls[0]?.[0].map((event) => event.params?.index)).toEqual([6]);
    batcher.dispose();
  });

  it("suppresses identical events within the dedupe window", async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-01-01T00:00:00.000Z"));
    const send = vi.fn(async (_events: AnalyticsEvent[]) => undefined);
    const batcher = createAnalyticsBatcher({
      send,
      delayMs: 600,
      minBatchIntervalMs: 0,
      dedupeWindowMs: 1000,
    });
    const duplicate: AnalyticsEvent = {
      name: "ui_action",
      params: { action: "same", page: "recommend" },
    };

    for (let index = 0; index < 30; index += 1) batcher.enqueue(duplicate);
    batcher.enqueue({ name: "ui_action", params: { page: "recommend", action: "same" } });
    batcher.enqueue({ name: "ui_action", params: { action: "other", page: "recommend" } });
    await batcher.flush();

    expect(send).toHaveBeenCalledTimes(1);
    expect(send.mock.calls[0]?.[0]).toHaveLength(2);
    send.mockClear();

    await vi.advanceTimersByTimeAsync(1000);
    batcher.enqueue(duplicate);
    await batcher.flush();
    expect(send).toHaveBeenCalledTimes(1);
    expect(send.mock.calls[0]?.[0]).toEqual([duplicate]);
    batcher.dispose();
  });

  it("paces serial batches so a queued backlog is not flushed in one burst", async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-01-01T00:00:00.000Z"));
    const send = vi.fn(async (_events: AnalyticsEvent[]) => undefined);
    const batcher = createAnalyticsBatcher({
      send,
      maxBatchSize: 1,
      delayMs: 0,
      maxBurstEvents: 10,
      dedupeWindowMs: 0,
      minBatchIntervalMs: 1000,
    });

    for (let index = 0; index < 3; index += 1) {
      batcher.enqueue({ name: "ui_action", params: { index } });
    }
    await vi.advanceTimersByTimeAsync(0);
    expect(send).toHaveBeenCalledTimes(1);

    await vi.advanceTimersByTimeAsync(999);
    expect(send).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(1);
    expect(send).toHaveBeenCalledTimes(2);
    await vi.advanceTimersByTimeAsync(1000);
    expect(send).toHaveBeenCalledTimes(3);
    expect(send.mock.calls.map(([batch]) => batch[0]?.params?.index)).toEqual([0, 1, 2]);
    batcher.dispose();
  });

  it("keeps only the newest events when the queue is full", async () => {
    let releaseFirst: (() => void) | undefined;
    let markFirstStarted: (() => void) | undefined;
    const firstStarted = new Promise<void>((resolve) => {
      markFirstStarted = resolve;
    });
    const send = vi.fn(async (_events: AnalyticsEvent[]) => {
      if (send.mock.calls.length === 1) {
        markFirstStarted?.();
        await new Promise<void>((resolve) => {
          releaseFirst = resolve;
        });
      }
    });
    const batcher = createAnalyticsBatcher({
      send,
      delayMs: 600,
      maxBatchSize: 3,
      maxQueueSize: 3,
      maxBurstEvents: 10,
      dedupeWindowMs: 0,
      minBatchIntervalMs: 0,
    });

    for (let index = 0; index < 3; index += 1) {
      batcher.enqueue({ name: "ui_action", params: { index } });
    }
    await firstStarted;
    for (let index = 3; index < 8; index += 1) {
      batcher.enqueue({ name: "ui_action", params: { index } });
    }
    releaseFirst?.();
    await batcher.flush();

    expect(send.mock.calls.map(([batch]) => batch.map((event) => event.params?.index))).toEqual([
      [0, 1, 2],
      [5, 6, 7],
    ]);
    batcher.dispose();
  });

  it("does not throw when an event cannot be fingerprinted", async () => {
    const circular: Record<string, unknown> = {};
    circular.self = circular;
    const send = vi.fn(async (_events: AnalyticsEvent[]) => undefined);
    const batcher = createAnalyticsBatcher({ send, delayMs: 600, minBatchIntervalMs: 0 });

    expect(() => batcher.enqueue({ name: "app_open", params: circular })).not.toThrow();
    await batcher.flush();

    expect(send).toHaveBeenCalledTimes(1);
    batcher.dispose();
  });
});
