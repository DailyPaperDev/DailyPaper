import type { TranslationResponse } from "../types/api";
import { translateDesktopPaper } from "./desktop";

/** Stable field names for on-demand translation. */
type TranslatableField = "abstract" | "title";

export function translatePaperApi(
  paperId: string,
  field: TranslatableField = "abstract",
): Promise<TranslationResponse> {
  return translateDesktopPaper(paperId, field);
}
