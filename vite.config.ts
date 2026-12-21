import vue from "@vitejs/plugin-vue";
import { defineConfig } from "vite";

const host = process.env.TAURI_DEV_HOST || "127.0.0.1";

export default defineConfig({
  clearScreen: false,
  plugins: [vue()],
  server: {
    host,
    port: 5173,
    strictPort: true,
  },
  build: {
    outDir: "dist",
    emptyOutDir: true,
  },
});
