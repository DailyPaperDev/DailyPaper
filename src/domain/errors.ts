import { translate } from "../i18n";

/** Normalize thrown values (IPC strings, Error objects, unknown) for UI messages. */
export function errorMessage(error: unknown, fallback?: string): string {
  const fallbackText = fallback ?? translate("common.unknownError");
  if (error instanceof Error && error.message.trim()) return error.message;
  if (typeof error === "string" && error.trim()) return error;
  if (typeof error === "object" && error !== null && "message" in error) {
    const message = (error as { message?: unknown }).message;
    if (typeof message === "string" && message.trim()) return message;
  }
  if (error === null || error === undefined || error === "") return fallbackText;
  return String(error);
}
