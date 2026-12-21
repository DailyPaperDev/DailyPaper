import type { PoolPageResponse, PoolSort } from "../types/api";
import { hydrateDesktopFavorites } from "./favorites";
import { request } from "./http";

export interface PoolQuery {
  date?: string | null;
  q?: string;
  keyword?: string;
  journal?: string;
  sort?: PoolSort;
  page: number;
  pageSize: number;
}

export async function fetchPoolPageApi(query: PoolQuery): Promise<PoolPageResponse> {
  const params = new URLSearchParams();
  if (query.date) params.set("date", query.date);
  if (query.q) params.set("q", query.q);
  if (query.keyword) params.set("keyword", query.keyword);
  if (query.journal && query.journal !== "all") params.set("journal", query.journal);
  if (query.sort) params.set("sort", query.sort);
  params.set("page", String(query.page));
  params.set("pageSize", String(query.pageSize));
  const response = await request<PoolPageResponse>(`/api/pool?${params.toString()}`);
  return hydrateDesktopFavorites(response);
}
