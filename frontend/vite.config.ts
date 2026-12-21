import vue from "@vitejs/plugin-vue";
import { defineConfig } from "vite";

const apiTarget = process.env.VITE_API_PROXY_TARGET || "http://127.0.0.1:8765";
const proxy = {
  "/api": {
    target: apiTarget,
    changeOrigin: true,
  },
};
const host = process.env.TAURI_DEV_HOST || "127.0.0.1";

export default defineConfig({
  clearScreen: false,
  plugins: [vue()],
  server: {
    host,
    port: 5173,
    strictPort: true,
    proxy,
  },
  preview: {
    host: "127.0.0.1",
    port: 4173,
    strictPort: true,
    proxy,
  },
  build: {
    outDir: "dist",
    emptyOutDir: true,
  },
});
