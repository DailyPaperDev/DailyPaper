/**
 * Turn an AI-generated methods/contribution answer into display points.
 * The prompt asks for one "- " item per line, but tolerate numbered or bulleted
 * variants from other providers and legacy paragraph-style curated text.
 */
export function insightPoints(text: string | null | undefined): string[] {
  return String(text ?? "")
    .split(/\r?\n/)
    .map((raw) => raw.trim())
    .filter(Boolean)
    .map((line) => line
      .replace(/^(?:[-•·]+|\*(?!\*)|\d+\s*[.、)]|[（(]\d+[）)])\s*/, "")
      .replace(/^\*\*(.+)\*\*\s*$/, "$1")
      .trim())
    .filter(Boolean);
}
