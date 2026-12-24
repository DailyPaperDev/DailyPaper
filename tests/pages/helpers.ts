import { flushPromises, mount } from "@vue/test-utils";
import { createPinia, setActivePinia, type Pinia } from "pinia";
import { nextTick, type Component } from "vue";
import {
  createMemoryHistory,
  createRouter,
  type Router,
  type RouteLocationRaw,
} from "vue-router";
import { i18n } from "../../src/i18n";
import { router as appRouter } from "../../src/router";
import type { AppConfig } from "../../src/types/api";
import { appConfigFixture } from "./fixtures";
import { invocationsOf, resetTauriMocks, setInvokeHandler } from "./mocks";

/** Reset DOM, storage, i18n and Tauri mock state between page tests. */
export function resetPageTestState(): void {
  resetTauriMocks();
  window.localStorage.clear();
  document.body.innerHTML = "";
  document.documentElement.className = "";
  document.documentElement.removeAttribute("data-theme");
  document.documentElement.removeAttribute("data-sidebar");
  document.documentElement.removeAttribute("data-language");
  document.documentElement.removeAttribute("data-font");
  document.documentElement.style.removeProperty("--app-font-size");
  document.documentElement.style.removeProperty("--app-font-family");
  document.title = "";
  i18n.global.locale.value = "zh-CN";
}

export async function settle(rounds = 4): Promise<void> {
  for (let index = 0; index < rounds; index += 1) {
    await flushPromises();
    await nextTick();
  }
}

const DummyRoute = { template: "<div class='route-stub' />" };

/**
 * Lightweight memory router for layout components that do not touch the global
 * URL writer (`AppTabs`, `DesktopTitleBar`).
 */
export function createMemoryTestRouter(): Router {
  return createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: "/", redirect: { name: "recommend" } },
      { path: "/recommend", name: "recommend", component: DummyRoute },
      { path: "/favorites", name: "favorites", component: DummyRoute },
      { path: "/library", name: "library", component: DummyRoute },
      { path: "/settings", name: "settings", component: DummyRoute },
      { path: "/pdf-window", name: "pdf-window", component: DummyRoute },
    ],
  });
}

interface MountPageOptions {
  route?: RouteLocationRaw;
  router?: Router;
  pinia?: Pinia;
  attachTo?: Element | string;
  stubs?: Record<string, unknown>;
  props?: Record<string, unknown>;
  beforeMount?: (pinia: Pinia) => void | Promise<void>;
  beforeRoute?: (pinia: Pinia) => void | Promise<void>;
  settleRounds?: number;
}

/** Wire app-config persistence IPC so config store saves round-trip cleanly. */
export function mockConfigPersistence(initial: AppConfig = appConfigFixture()): AppConfig {
  let current = initial;
  setInvokeHandler("get_app_config", () => current);
  setInvokeHandler("save_app_config", (args: Record<string, unknown>) => {
    current = args.config as AppConfig;
    return current;
  });
  setInvokeHandler("set_minimize_to_tray", () => true);
  return current;
}

/** Return the most recent AppConfig sent to `save_app_config`, if any. */
export function lastSavedConfig(): AppConfig | undefined {
  return invocationsOf("save_app_config").at(-1)?.args?.config as AppConfig | undefined;
}

export interface MountedPage {
  wrapper: ReturnType<typeof mount>;
  pinia: Pinia;
  router: Router;
}

/**
 * Mount a page component with a fresh Pinia, real i18n and the production
 * router (or a supplied memory router). Route navigation happens before the
 * component is mounted so `useRoute()` sees the target query immediately.
 */
export async function mountPage(
  component: Component,
  options: MountPageOptions = {},
): Promise<MountedPage> {
  const pinia = options.pinia ?? createPinia();
  setActivePinia(pinia);
  const router = options.router ?? appRouter;
  await options.beforeRoute?.(pinia);
  await router.push(options.route ?? { name: "recommend" });
  if (!router.isReady()) await router.isReady();
  await settle();
  await options.beforeMount?.(pinia);
  const wrapper = mount(component, {
    attachTo: options.attachTo,
    props: options.props,
    global: {
      plugins: [pinia, i18n, router],
      stubs: options.stubs as never,
    },
  });
  await settle(options.settleRounds ?? 4);
  return { wrapper, pinia, router };
}

/** Mount a component with a fresh Pinia and memory router without navigation. */
export async function mountWithMemoryRouter(
  component: Component,
  options: {
    route?: RouteLocationRaw;
    attachTo?: Element | string;
    stubs?: Record<string, unknown>;
    props?: Record<string, unknown>;
    beforeMount?: (pinia: Pinia) => void | Promise<void>;
    beforeRoute?: (pinia: Pinia, router: Router) => void | Promise<void>;
  } = {},
): Promise<MountedPage> {
  const pinia = createPinia();
  setActivePinia(pinia);
  const router = createMemoryTestRouter();
  await options.beforeRoute?.(pinia, router);
  await router.push(options.route ?? { name: "recommend" });
  await router.isReady();
  await options.beforeMount?.(pinia);
  const wrapper = mount(component, {
    attachTo: options.attachTo,
    props: options.props,
    global: {
      plugins: [pinia, i18n, router],
      stubs: options.stubs as never,
    },
  });
  await settle();
  return { wrapper, pinia, router };
}
