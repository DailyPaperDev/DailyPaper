import { flushPromises } from "@vue/test-utils";
import { beforeEach, describe, expect, it, vi } from "vitest";

const h = vi.hoisted(() => {
  type Mode = "auto" | "defer" | "reject";
  interface PendingCall {
    target: Record<string, unknown>;
    resolve: () => void;
    reject: (error: unknown) => void;
  }
  const route: { value: Record<string, any> } = { value: {} };
  const calls: Array<Record<string, any>> = [];
  const pending: PendingCall[] = [];
  let mode: Mode = "auto";

  function queryString(query: Record<string, unknown>): string {
    const entries = Object.entries(query || {}).filter(([, value]) => value !== undefined && value !== null);
    if (!entries.length) return "";
    return `?${entries.map(([key, value]) => {
      const item = Array.isArray(value) ? value[0] : value;
      return `${key}=${String(item)}`;
    }).join("&")}`;
  }

  function fullPathFor(target: Record<string, any>): string {
    return `${target.path || route.value.path}${queryString(target.query || {})}`;
  }

  function applyTarget(target: Record<string, any>): void {
    const next: Record<string, any> = {
      ...route.value,
      path: target.path ?? route.value.path,
      query: { ...(target.query || {}) },
      hash: target.hash ?? route.value.hash,
    };
    if (target.name !== undefined) next.name = target.name;
    if (target.params !== undefined) next.params = { ...target.params };
    next.fullPath = fullPathFor(target);
    route.value = next;
  }

  const router = {
    currentRoute: route,
    resolve: (target: Record<string, any>) => ({ fullPath: fullPathFor(target) }),
    replace: (target: Record<string, any>) => {
      calls.push(target);
      if (mode === "auto") {
        applyTarget(target);
        return Promise.resolve();
      }
      if (mode === "reject") return Promise.reject(new Error("navigation failed"));
      return new Promise<void>((resolve, reject) => {
        pending.push({
          target,
          resolve: () => {
            applyTarget(target);
            resolve();
          },
          reject,
        });
      });
    },
  };

  function reset(initial: Record<string, unknown> = {}): void {
    route.value = {
      name: "recommend",
      path: "/recommend",
      params: {},
      query: {},
      hash: "",
      fullPath: "/recommend",
      ...initial,
    };
    calls.length = 0;
    pending.length = 0;
    mode = "auto";
  }

  return {
    route,
    calls,
    pending,
    router,
    reset,
    setMode: (next: Mode) => { mode = next; },
  };
});

vi.mock("../../../src/router", () => ({ router: h.router }));

import {
  applyQueryPatch,
  currentRouteTarget,
  useRouteWriter,
} from "../../../src/composables/useUrlQuery";

beforeEach(() => {
  h.reset();
});

describe("applyQueryPatch", () => {
  it("sets numbers, booleans and strings while deleting empty values", () => {
    const query = { keep: "old", remove: "1", flags: ["a", "b"] };
    const next = applyQueryPatch(query, {
      keep: "new",
      remove: null,
      skipped: undefined,
      disabled: false,
      empty: "",
      enabled: true,
      count: 0,
      page: 3,
    });
    expect(next).toEqual({
      keep: "new",
      flags: ["a", "b"],
      enabled: "1",
      count: "0",
      page: "3",
    });
    expect(query).toEqual({ keep: "old", remove: "1", flags: ["a", "b"] });
  });
});

describe("currentRouteTarget", () => {
  it("keeps named route params and hash", () => {
    const current = {
      name: "library",
      path: "/library",
      params: { id: "42" },
      query: { a: "1" },
      hash: "#top",
    } as any;
    expect(currentRouteTarget(current, { q: "x" })).toEqual({
      name: "library",
      params: { id: "42" },
      query: { q: "x" },
      hash: "#top",
    });
  });

  it("falls back to path targets when the route is unnamed", () => {
    const current = {
      name: undefined,
      path: "/legacy",
      params: {},
      query: {},
      hash: "#section",
    } as any;
    expect(currentRouteTarget(current, { q: "x" })).toEqual({
      path: "/legacy",
      query: { q: "x" },
      hash: "#section",
    });
  });
});

describe("useRouteWriter", () => {
  it("patches the current route and reports pending writes", async () => {
    const writer = useRouteWriter();
    expect(writer.isWriting()).toBe(false);

    const promise = writer.patch({ q: "genome", page: 2 });
    expect(writer.isWriting()).toBe(true);
    await promise;
    expect(writer.isWriting()).toBe(false);

    expect(h.calls).toHaveLength(1);
    expect(h.calls[0]).toMatchObject({
      name: "recommend",
      query: { q: "genome", page: "2" },
    });
    expect(h.route.value.query).toEqual({ q: "genome", page: "2" });
    expect(h.route.value.fullPath).toBe("/recommend?q=genome&page=2");
  });

  it("removes deleted keys from the query", async () => {
    h.reset({ query: { q: "old", page: "2" }, fullPath: "/recommend?q=old&page=2" });
    const writer = useRouteWriter();
    await writer.patch({ q: null, page: 1 });
    expect(h.route.value.query).toEqual({ page: "1" });
  });

  it("skips navigation when nothing changes", async () => {
    h.reset({ query: { q: "genome" }, fullPath: "/recommend?q=genome" });
    const writer = useRouteWriter();
    await writer.patch({ q: "genome" });
    expect(h.calls).toHaveLength(0);
  });

  it("skips navigation when the target builder returns null", async () => {
    const writer = useRouteWriter();
    await writer.write(() => null);
    expect(h.calls).toHaveLength(0);
    expect(writer.isWriting()).toBe(false);
  });

  it("serializes route writes and builds each on the latest route", async () => {
    h.setMode("defer");
    const writer = useRouteWriter();
    const first = writer.patch({ a: "1" });
    await flushPromises();
    expect(h.calls).toHaveLength(1);
    expect(h.pending).toHaveLength(1);

    const second = writer.patch({ b: "2" });
    await flushPromises();
    expect(h.calls).toHaveLength(1);
    expect(writer.isWriting()).toBe(true);

    h.pending[0].resolve();
    await flushPromises();
    expect(h.calls).toHaveLength(2);
    expect(h.calls[1].query).toEqual({ a: "1", b: "2" });

    h.pending[1].resolve();
    await Promise.all([first, second]);
    expect(h.route.value.query).toEqual({ a: "1", b: "2" });
    expect(writer.isWriting()).toBe(false);
  });

  it("swallows navigation errors and continues processing later writes", async () => {
    h.setMode("reject");
    const writer = useRouteWriter();
    await expect(writer.patch({ q: "failed" })).resolves.toBeUndefined();
    expect(writer.isWriting()).toBe(false);
    expect(h.route.value.query).toEqual({});

    h.setMode("auto");
    await writer.patch({ q: "works" });
    expect(h.route.value.query).toEqual({ q: "works" });
  });
});
