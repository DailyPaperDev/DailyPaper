import { createPinia } from "pinia";
import { createApp } from "vue";
import { isTauri } from "@tauri-apps/api/core";
import App from "./App.vue";
import { router } from "./router";
import { initTooltipLayer } from "./domain/tooltip";
import { getDesktopRuntimeInfo } from "./services/desktop";
import { useAppStore } from "./stores/app";
import "./styles.css";

async function start(): Promise<void> {
  let desktopError = "";
  if (isTauri()) {
    document.documentElement.dataset.shell = "desktop";
    try {
      await getDesktopRuntimeInfo();
    } catch (error) {
      desktopError = `桌面后端启动失败：${error instanceof Error ? error.message : String(error)}`;
    }
  }

  initTooltipLayer();
  const pinia = createPinia();
  if (desktopError) useAppStore(pinia).fatalError = desktopError;
  const app = createApp(App);
  app.use(pinia);
  app.use(router);
  app.mount("#app");
}

void start();
