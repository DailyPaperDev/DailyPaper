import { disable, enable, isEnabled } from "@tauri-apps/plugin-autostart";
import { open } from "@tauri-apps/plugin-dialog";

export async function pickDirectory(defaultPath?: string, title = "选择文件夹"): Promise<string | null> {
  const result = await open({
    directory: true,
    multiple: false,
    title,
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
