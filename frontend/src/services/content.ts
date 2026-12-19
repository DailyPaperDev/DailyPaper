import type { BootstrapData } from "../types/api";
import { request } from "./http";

export function fetchAppData(): Promise<BootstrapData> {
  return request<BootstrapData>("/api/data");
}
