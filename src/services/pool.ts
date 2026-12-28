import type { PoolPageResponse, PoolSort } from "../types/api";
import { getDesktopPoolPage } from "./desktop";

interface PoolQuery {
  date?: string | null;
  q?: string;
  keyword?: string;
  keywords?: string[];
  journal?: string;
  published?: string;
  sort?: PoolSort;
  page: number;
  pageSize: number;
}

export function fetchPoolPageApi(query: PoolQuery): Promise<PoolPageResponse> {
  return getDesktopPoolPage(query);
}
