import type {
  LocationQuery,
  LocationQueryRaw,
  RouteLocationNormalizedLoaded,
  RouteLocationRaw,
} from "vue-router";
import { router } from "../router";

export type QueryPatchValue = string | number | boolean | null | undefined;
export type RouteTargetBuilder = (current: RouteLocationNormalizedLoaded) => RouteLocationRaw | null;

export function applyQueryPatch(
  query: LocationQuery,
  patch: Record<string, QueryPatchValue>,
): LocationQueryRaw {
  const next: LocationQueryRaw = { ...query };
  for (const [key, value] of Object.entries(patch)) {
    if (value === null || value === undefined || value === false || value === "") {
      delete next[key];
    } else if (value === true) {
      next[key] = "1";
    } else {
      next[key] = String(value);
    }
  }
  return next;
}

export function currentRouteTarget(
  current: RouteLocationNormalizedLoaded,
  query: LocationQueryRaw,
): RouteLocationRaw {
  return current.name
    ? { name: current.name, params: current.params, query, hash: current.hash }
    : { path: current.path, query, hash: current.hash };
}

let routeQueue: Promise<void> = Promise.resolve();

export function queueRouteReplace(build: RouteTargetBuilder): Promise<void> {
  const run = async (): Promise<void> => {
    try {
      const current = router.currentRoute.value;
      const target = build(current);
      if (!target) return;
      const resolved = router.resolve(target);
      if (resolved.fullPath === current.fullPath) return;
      await router.replace(target);
    } catch {
      // Navigation aborted/replaced; the next state reconciliation keeps UI in sync.
    }
  };
  const next = routeQueue.then(run, run);
  routeQueue = next;
  return next;
}

export interface RouteWriter {
  write: (build: RouteTargetBuilder) => Promise<void>;
  patch: (patch: Record<string, QueryPatchValue>) => Promise<void>;
  isWriting: () => boolean;
}

/**
 * Serializes URL writes against the latest route and reports pending writes so
 * route watchers can ignore intermediate self-written states.
 */
export function useRouteWriter(): RouteWriter {
  let pending = 0;

  function write(build: RouteTargetBuilder): Promise<void> {
    pending += 1;
    const promise = queueRouteReplace(build);
    void promise.finally(() => {
      pending = Math.max(0, pending - 1);
    });
    return promise;
  }

  function patch(values: Record<string, QueryPatchValue>): Promise<void> {
    return write((current) => currentRouteTarget(current, applyQueryPatch(current.query, values)));
  }

  return {
    write,
    patch,
    isWriting: () => pending > 0,
  };
}
