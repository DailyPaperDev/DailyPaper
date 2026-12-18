import type { TranslationResponse } from "../types/api";
import { request } from "./http";

/** Stable field names for on-demand translation; currently only `abstract` is translated. */
export type TranslatableField = "abstract";

export function translatePaperApi(
  paperId: string,
  field: TranslatableField = "abstract",
): Promise<TranslationResponse> {
  return request<TranslationResponse>("/api/translate", {
    method: "POST",
    body: JSON.stringify({ paperId, field }),
  });
}
