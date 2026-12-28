import { vi } from "vitest";

/**
 * Shared Tauri API mocks. Import this module as the very first import of a page
 * test file so module-level imports of services/stores bind to these mocks.
 */

vi.mock("@tauri-apps/api/core", async () => {
  const mocks = await import("./mocks");
  return { invoke: mocks.invokeMock };
});

vi.mock("@tauri-apps/api/event", async () => {
  const mocks = await import("./mocks");
  return { listen: mocks.listenMock };
});

vi.mock("@tauri-apps/api/window", async () => {
  const mocks = await import("./mocks");
  return { getCurrentWindow: mocks.getCurrentWindowMock };
});

vi.mock("@tauri-apps/api/app", async () => {
  const mocks = await import("./mocks");
  return { getVersion: mocks.getVersionMock };
});

vi.mock("@tauri-apps/api/webviewWindow", async () => {
  const mocks = await import("./mocks");
  return { getCurrentWebviewWindow: mocks.getCurrentWebviewWindowMock };
});

vi.mock("@tauri-apps/plugin-autostart", async () => {
  const mocks = await import("./mocks");
  return {
    isEnabled: mocks.isEnabledMock,
    enable: mocks.enableMock,
    disable: mocks.disableMock,
  };
});

vi.mock("@tauri-apps/plugin-dialog", async () => {
  const mocks = await import("./mocks");
  return { open: mocks.openMock, save: mocks.saveMock };
});

vi.mock("@tauri-apps/plugin-process", async () => {
  const mocks = await import("./mocks");
  return { relaunch: mocks.relaunchMock };
});

vi.mock("@tauri-apps/plugin-updater", async () => {
  const mocks = await import("./mocks");
  return { check: mocks.checkMock };
});
