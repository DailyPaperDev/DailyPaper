import { afterEach, describe, expect, it, vi } from "vitest";
import {
  COLLECT_RANGE_MAX_DAYS,
  COLLECT_RANGE_PRESETS,
  collectRangeError,
  collectRangePreview,
  collectRangeRequest,
  defaultCollectRangeValue,
  isValidIsoDate,
  type CollectRangeValue,
} from "../../../src/domain/collectRange";

function range(overrides: Partial<CollectRangeValue> = {}): CollectRangeValue {
  return { mode: "days", days: 30, since: "2026-01-01", until: "2026-01-30", ...overrides };
}

afterEach(() => {
  vi.useRealTimers();
});

describe("isValidIsoDate", () => {
  it("accepts real calendar dates including leap days", () => {
    expect(isValidIsoDate("2026-02-28")).toBe(true);
    expect(isValidIsoDate("2024-02-29")).toBe(true);
    expect(isValidIsoDate("2026-12-31")).toBe(true);
  });

  it("rejects malformed and impossible dates", () => {
    expect(isValidIsoDate("2026-02-29")).toBe(false);
    expect(isValidIsoDate("2026-13-01")).toBe(false);
    expect(isValidIsoDate("2026-00-10")).toBe(false);
    expect(isValidIsoDate("2026-1-1")).toBe(false);
    expect(isValidIsoDate("2026/01/01")).toBe(false);
    expect(isValidIsoDate("2026-01-01T00:00:00Z")).toBe(false);
    expect(isValidIsoDate("")).toBe(false);
  });
});

describe("defaultCollectRangeValue", () => {
  it("uses Shanghai calendar day and 30 days by default", () => {
    vi.useFakeTimers();
    // 16:30 UTC is the next day in Asia/Shanghai (UTC+8).
    vi.setSystemTime(new Date("2026-03-01T16:30:00Z"));
    expect(defaultCollectRangeValue()).toEqual({
      mode: "days",
      days: 30,
      since: "2026-02-01",
      until: "2026-03-02",
    });
  });

  it("clamps requested day counts into the supported bounds", () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-03-02T00:00:00Z"));
    expect(defaultCollectRangeValue(0)).toMatchObject({ days: 1, since: "2026-03-02", until: "2026-03-02" });
    expect(defaultCollectRangeValue(-10).days).toBe(1);
    expect(defaultCollectRangeValue(99999)).toMatchObject({
      days: COLLECT_RANGE_MAX_DAYS,
      until: "2026-03-02",
    });
    expect(defaultCollectRangeValue(12.9).days).toBe(12);
  });

  it("exposes presets and maximum span constants", () => {
    expect(COLLECT_RANGE_PRESETS).toEqual([7, 30, 90, 180]);
    expect(COLLECT_RANGE_MAX_DAYS).toBe(3650);
  });
});

describe("collectRangeError", () => {
  it("accepts valid day ranges", () => {
    expect(collectRangeError(range({ days: 1 }))).toBeNull();
    expect(collectRangeError(range({ days: COLLECT_RANGE_MAX_DAYS }))).toBeNull();
  });

  it("rejects invalid day counts", () => {
    expect(collectRangeError(range({ days: 0 }))).toBe("invalidDays");
    expect(collectRangeError(range({ days: -1 }))).toBe("invalidDays");
    expect(collectRangeError(range({ days: COLLECT_RANGE_MAX_DAYS + 1 }))).toBe("invalidDays");
    expect(collectRangeError(range({ days: 1.5 }))).toBe("invalidDays");
    expect(collectRangeError(range({ days: Number.NaN }))).toBe("invalidDays");
  });

  it("validates custom date ranges", () => {
    expect(collectRangeError(range({ mode: "custom", since: "2026-01-01", until: "2026-01-31" }))).toBeNull();
    expect(collectRangeError(range({ mode: "custom", since: "2026-01-01", until: "2026-01-01" }))).toBeNull();
    expect(collectRangeError(range({ mode: "custom", since: "2026-02-30", until: "2026-03-01" }))).toBe("invalidDates");
    expect(collectRangeError(range({ mode: "custom", since: "2026-01-01", until: "bad" }))).toBe("invalidDates");
    expect(collectRangeError(range({ mode: "custom", since: "2026-02-01", until: "2026-01-31" }))).toBe("invalidOrder");
  });

  it("enforces the inclusive maximum span", () => {
    // 3650 inclusive days: 2020-01-04 through 2029-12-31 (2020/2024/2028 are leap years).
    expect(collectRangeError(range({ mode: "custom", since: "2020-01-04", until: "2029-12-31" }))).toBeNull();
    expect(collectRangeError(range({ mode: "custom", since: "2020-01-03", until: "2029-12-31" }))).toBe("rangeTooLong");
    expect(collectRangeError(range({ mode: "custom", since: "2020-01-01", until: "2030-01-01" }))).toBe("rangeTooLong");
  });
});

describe("collectRangePreview", () => {
  it("returns null for invalid ranges", () => {
    expect(collectRangePreview(range({ days: 0 }))).toBeNull();
    expect(collectRangePreview(range({ mode: "custom", since: "2026-02-02", until: "2026-02-01" }))).toBeNull();
  });

  it("computes rolling day windows relative to Shanghai today", () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-03-01T16:30:00Z"));
    expect(collectRangePreview(range({ days: 1 }))).toEqual({
      since: "2026-03-02",
      until: "2026-03-02",
      days: 1,
    });
    expect(collectRangePreview(range({ days: 7 }))).toEqual({
      since: "2026-02-24",
      until: "2026-03-02",
      days: 7,
    });
  });

  it("computes inclusive spans for custom ranges", () => {
    expect(collectRangePreview(range({ mode: "custom", since: "2026-01-01", until: "2026-01-31" }))).toEqual({
      since: "2026-01-01",
      until: "2026-01-31",
      days: 31,
    });
    expect(collectRangePreview(range({ mode: "custom", since: "2024-02-28", until: "2024-03-01" }))).toEqual({
      since: "2024-02-28",
      until: "2024-03-01",
      days: 3,
    });
  });
});

describe("collectRangeRequest", () => {
  it("builds day requests for days mode", () => {
    expect(collectRangeRequest(range({ days: 7 }))).toEqual({ days: 7 });
  });

  it("builds explicit range requests for custom mode", () => {
    expect(collectRangeRequest(range({
      mode: "custom",
      since: "2026-01-01",
      until: "2026-01-10",
    }))).toEqual({ since: "2026-01-01", until: "2026-01-10" });
  });

  it("returns null for invalid values", () => {
    expect(collectRangeRequest(range({ days: 0 }))).toBeNull();
    expect(collectRangeRequest(range({ mode: "custom", since: "x", until: "y" }))).toBeNull();
  });
});
