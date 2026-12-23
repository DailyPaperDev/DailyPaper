import { disable, enable, isEnabled } from "@tauri-apps/plugin-autostart";
import { open } from "@tauri-apps/plugin-dialog";
import { translate } from "../i18n";

export async function pickDirectory(defaultPath?: string, title?: string): Promise<string | null> {
  const result = await open({
    directory: true,
    multiple: false,
    title: title ?? translate("common.selectFolder"),
    defaultPath,
  });
  return typeof result === "string" && result.trim() ? result : null;
}

export async function isAutostartEnabled(): Promise<boolean> {
  return isEnabled();
}

export async function setAutostartEnabled(enabled: boolean): Promise<boolean> {
  if (enabled) await enable();
  else await disable();
  return isEnabled();
}

export async function pickPdfFile(title?: string): Promise<string | null> {
  const result = await open({
    directory: false,
    multiple: false,
    title: title ?? translate("common.selectPdf"),
    filters: [{ name: "PDF", extensions: ["pdf"] }],
  });
  return typeof result === "string" && result.trim() ? result : null;
}
