import type { TranslationResponse } from "../types/api";
import { request } from "./http";

export function translatePaperApi(paperId: string): Promise<TranslationResponse> {
  return request<TranslationResponse>("/api/translate", {
    method: "POST",
    body: JSON.stringify({ paperId }),
  });
}
