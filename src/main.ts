import { errorMessage } from "./domain";
import { createPinia, setActivePinia } from "pinia";
import { createApp } from "vue";
import App from "./App.vue";
import { router } from "./router";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { initTooltipLayer } from "./domain/tooltip";
import { getDesktopRuntimeInfo } from "./services/desktop";
import { useAppStore } from "./stores/app";
import { useConfigStore } from "./stores/config";
import { i18n, translate } from "./i18n";
import "./styles.css";

async function start(): Promise<void> {
  let desktopError = "";
  try {
    await getDesktopRuntimeInfo();
  } catch (error) {
    desktopError = translate("errors.desktopBackendStart", { error: errorMessage(error) });
  }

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
  if (desktopError) {
    useAppStore(pinia).fatalError = desktopError;
  } else {
    await useConfigStore(pinia).init();
  }
  const root = pdfWindow ? (await import("./pages/PdfWindowPage.vue")).default : App;
  const app = createApp(root);
  app.use(pinia);
  app.use(router);
  app.use(i18n);
  app.mount("#app");
}

void start();
