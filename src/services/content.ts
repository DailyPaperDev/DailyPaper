import type { BootstrapData } from "../types/api";
import { getDesktopBootstrap } from "./desktop";

export function fetchAppData(): Promise<BootstrapData> {
  return getDesktopBootstrap();
}
