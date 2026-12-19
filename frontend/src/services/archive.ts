import type { ArchiveSort, PoolPageResponse } from "../types/api";
import { request } from "./http";

export interface PoolQuery {
  date?: string | null;
  q?: string;
  journal?: string;
  availability?: string;
  sort?: ArchiveSort;
  page: number;
  pageSize: number;
}

export function fetchPoolPageApi(query: PoolQuery): Promise<PoolPageResponse> {
  const params = new URLSearchParams();
  if (query.date) params.set("date", query.date);
  if (query.q) params.set("q", query.q);
  if (query.journal && query.journal !== "all") params.set("journal", query.journal);
  if (query.availability && query.availability !== "all") params.set("availability", query.availability);
  if (query.sort) params.set("sort", query.sort);
  params.set("page", String(query.page));
  params.set("pageSize", String(query.pageSize));
  return request<PoolPageResponse>(`/api/pool?${params.toString()}`);
}
