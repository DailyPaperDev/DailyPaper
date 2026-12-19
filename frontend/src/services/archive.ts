import type { ArchivePageResponse, ArchiveScope, ArchiveSort } from "../types/api";
import { request } from "./http";

export interface ArchiveQuery {
  scope: ArchiveScope;
  date?: string | null;
  q?: string;
  journal?: string;
  availability?: string;
  sort?: ArchiveSort;
  page: number;
  pageSize: number;
  showHidden: boolean;
}

export function fetchArchivePageApi(query: ArchiveQuery): Promise<ArchivePageResponse> {
  const params = new URLSearchParams();
  params.set("scope", query.scope);
  if (query.date) params.set("date", query.date);
  if (query.q) params.set("q", query.q);
  if (query.journal && query.journal !== "all") params.set("journal", query.journal);
  if (query.availability && query.availability !== "all") params.set("availability", query.availability);
  if (query.sort) params.set("sort", query.sort);
  params.set("page", String(query.page));
  params.set("pageSize", String(query.pageSize));
  params.set("showHidden", query.showHidden ? "true" : "false");
  return request<ArchivePageResponse>(`/api/archive?${params.toString()}`);
}
