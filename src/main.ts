import { errorMessage } from "./domain";
import { createPinia, setActivePinia } from "pinia";
import { createApp } from "vue";
import App from "./App.vue";
import { router } from "./router";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { initTooltipLayer } from "./domain/tooltip";
import { createAnalyticsInstrumentation } from "./services/analytics-instrumentation";
import { getDesktopRuntimeInfo } from "./services/desktop";
import { useAppStore } from "./stores/app";
import { useConfigStore } from "./stores/config";
import { useOnboardingStore } from "./stores/onboarding";
import { i18n, translate } from "./i18n";
import "./styles.css";

function installReleaseGuards(): void {
  if (!import.meta.env.PROD) return;
  document.addEventListener("contextmenu", (event) => event.preventDefault(), true);
  document.addEventListener("keydown", (event) => {
    if (event.target instanceof Element && event.target.closest("input, textarea, select, [contenteditable='true']")) {
      return;
    }
    const key = event.key.toLowerCase();
    const modifier = event.ctrlKey || event.metaKey;
    // Do not claim Ctrl+Shift+C: typing/copying and external translation tools use it.
    const devToolsShortcut = event.key === "F12"
      || (modifier && event.shiftKey && (key === "i" || key === "j"))
      || (event.metaKey && event.altKey && (key === "i" || key === "j"))
      || (modifier && key === "u");
    if (!devToolsShortcut) return;
    event.preventDefault();
    event.stopPropagation();
  }, true);
}

async function start(): Promise<void> {
  installReleaseGuards();
  let pdfWindow = false;
  try {
    pdfWindow = getCurrentWindow().label.startsWith("pdf-");
  } catch {
    pdfWindow = window.location.hash.startsWith("#/pdf-window");
  }
  if (pdfWindow) document.documentElement.classList.add("pdf-window-mode");
  let onboardingWindow = false;
  try {
    onboardingWindow = getCurrentWindow().label === "onboarding";
  } catch {
    onboardingWindow = false;
  }
  if (onboardingWindow) document.documentElement.classList.add("onboarding-window-mode");

  initTooltipLayer();
  const pinia = createPinia();
  setActivePinia(pinia);

  // Load the window root and the initial route chunk while the backend/startup
  // IPC requests are in flight, keeping the inline splash visible until ready.
  const rootPromise = pdfWindow
    ? import("./pages/PdfWindowPage.vue").then((module) => module.default)
    : Promise.resolve(App);
  const root = await rootPromise;
  const app = createApp(root);
  app.use(pinia);
  app.use(i18n);
  const analytics = createAnalyticsInstrumentation({
    pinia,
    router,
    windowLabel: onboardingWindow ? "onboarding" : "main",
    enabled: !pdfWindow,
  });
  const appStore = useAppStore(pinia);
  const configStore = useConfigStore(pinia);
  const onboardingStore = useOnboardingStore(pinia);

  const startup = (async () => {
    let desktopError = "";
    try {
      await getDesktopRuntimeInfo();
    } catch (error) {
      desktopError = translate("errors.desktopBackendStart", { error: errorMessage(error) });
    }
    if (desktopError) {
      appStore.fatalError = desktopError;
      return;
    }
    const configReady = configStore.init();
    const dataReady = (async () => {
      await appStore.init({ poll: !pdfWindow });
      if (!pdfWindow && appStore.ready && !appStore.fatalError) {
        await onboardingStore.load();
      }
    })();
    await Promise.all([configReady, dataReady]);
  })();

  app.use(router);
  const routerReady = router.isReady();
  await Promise.all([startup, routerReady]);
  analytics.start();
  app.mount("#app");
  analytics.track({
    name: "app_open",
    params: { window: onboardingWindow ? "onboarding" : "main" },
  });
}

void start();
