import type { AppData } from "../types/api";
import { request } from "./http";

export function fetchAppData(): Promise<AppData> {
  return request<AppData>("/api/data");
}
