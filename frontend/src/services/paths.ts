import type { PathsResponse } from "../types/api";
import { request } from "./http";

export function getLocalPathsApi(): Promise<PathsResponse> {
  return request<PathsResponse>("/api/paths");
}
