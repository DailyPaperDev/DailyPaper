import type { Paper } from "../types/api";

const HTML_ESCAPES: Record<string, string> = {
  "&": "&amp;",
  "<": "&lt;",
  ">": "&gt;",
  '"': "&quot;",
  "'": "&#39;",
};

function escapeHtml(value: unknown): string {
  return String(value ?? "").replace(/[&<>"']/g, (ch) => HTML_ESCAPES[ch]);
}

function escapeRegExp(value: string): string {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

export function parseQuery(raw: string): string[] {
  const tokens: string[] = [];
  const pattern = /"([^"]+)"|“([^”]+)”|(\S+)/g;
  let match: RegExpExecArray | null;
  while ((match = pattern.exec(String(raw || ""))) !== null) {
    const token = (match[1] || match[2] || match[3] || "").trim();
    if (token) tokens.push(token);
  }
  return tokens;
}

export function highlightText(text: unknown, tokens: string[]): string {
  const source = String(text ?? "");
  const active = [...new Set(tokens.map((token) => token.trim()).filter(Boolean))]
    .sort((a, b) => b.length - a.length);
  if (!active.length) return escapeHtml(source);
  const pattern = new RegExp("(" + active.map(escapeRegExp).join("|") + ")", "gi");
  return source.split(pattern)
    .map((part, index) => index % 2 === 1 ? `<mark>${escapeHtml(part)}</mark>` : escapeHtml(part))
    .join("");
}

export function shortTitleOf(paper: Paper): string {
  if (paper.shortTitle) return paper.shortTitle;
  return paper.title.length > 32 ? `${paper.title.slice(0, 30)}…` : paper.title;
}

const SOURCE_LABELS: Record<string, string> = {
  europepmc: "Europe PMC",
  pubmed: "PubMed",
  biorxiv: "bioRxiv",
  arxiv: "arXiv",
  openalex: "OpenAlex",
  frontiers: "Frontiers",
  mdpi: "MDPI",
};

export function sourceLabel(source: string): string {
  return SOURCE_LABELS[source] ?? source;
}

/** Hide Windows verbatim prefixes in the UI only. Keep device paths intact. */
export function formatDataDir(path: string): string {
  if (!path.startsWith("\\\\?\\")) return path;
  const rest = path.slice(4);
  if (/^[a-z]:\\/i.test(rest)) return rest;
  if (/^UNC\\[^\\]+\\[^\\]+/i.test(rest)) return "\\\\" + rest.slice(4);
  return path;
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  let value = bytes;
  let index = 0;
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024;
    index += 1;
  }
  const rounded = index === 0 || value >= 10 ? Math.round(value) : Math.round(value * 10) / 10;
  return `${rounded} ${units[index]}`;
}
