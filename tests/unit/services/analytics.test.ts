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
    const batcher = createAnalyticsBatcher({ send, delayMs: 600 });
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
    const batcher = createAnalyticsBatcher({ send, maxBatchSize: 2, delayMs: 600 });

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
    const batcher = createAnalyticsBatcher({ send, maxBatchSize: 1, delayMs: 600 });

    batcher.enqueue({ name: "first_event" });
    batcher.enqueue({ name: "second_event" });
    await batcher.flush();

    expect(send).toHaveBeenCalledTimes(2);
    batcher.dispose();
  });
});
