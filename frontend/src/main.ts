import { createPinia } from "pinia";
import { createApp } from "vue";
import { isTauri } from "@tauri-apps/api/core";
import App from "./App.vue";
import { router } from "./router";
import { initTooltipLayer } from "./domain/tooltip";
import { getDesktopRuntimeInfo } from "./services/desktop";
import "./styles.css";

async function start(): Promise<void> {
  if (isTauri()) {
    document.documentElement.dataset.shell = "desktop";
    try {
      await getDesktopRuntimeInfo();
    } catch (error) {
      const root = document.querySelector("#app");
      if (root) {
        const message = document.createElement("div");
        message.className = "app-bootstrap-error";
        message.setAttribute("role", "alert");
        message.textContent = `桌面后端启动失败：${error instanceof Error ? error.message : String(error)}`;
        root.replaceChildren(message);
      }
      return;
    }
  }

  initTooltipLayer();
  const app = createApp(App);
  app.use(createPinia());
  app.use(router);
  app.mount("#app");
}

void start();
