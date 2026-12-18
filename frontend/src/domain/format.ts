import type { AppData, Paper, Run } from "../types/api";
import { AVAILABILITY } from "./constants";

const HTML_ESCAPES: Record<string, string> = {
  "&": "&amp;",
  "<": "&lt;",
  ">": "&gt;",
  '"': "&quot;",
  "'": "&#39;",
};

export function escapeHtml(value: unknown): string {
  return String(value ?? "").replace(/[&<>"']/g, (ch) => HTML_ESCAPES[ch]);
}

function escapeRegExp(value: string): string {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

export function normalize(value: unknown): string {
  return String(value ?? "").normalize("NFKC").toLowerCase();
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

export function allJournals(data: AppData | null): string[] {
  const groups = data?.journals;
  if (!groups) return [];
  return [...new Set([...(groups.core || []), ...(groups.extended || []), ...(groups.flagship || [])])];
}

export function paperText(paper: Paper): string {
  return normalize([
    paper.title,
    paper.journal,
    paper.journalGroup === "core" ? "核心期刊" : "扩展期刊",
    paper.doi,
    `https://doi.org/${paper.doi}`,
    paper.published,
    paper.runDate,
    paper.method,
    paper.contribution,
    paper.dataCode,
    (paper.tags || []).join(" "),
    (paper.links || []).map((link) => `${link.label} ${link.url}`).join(" "),
    AVAILABILITY[paper.availability] || "",
  ].join(" "));
}

export function matchesQuery(paper: Paper, tokens: string[]): boolean {
  if (!tokens.length) return true;
  const haystack = paperText(paper);
  return tokens.every((token) => haystack.includes(normalize(token)));
}

export function fmtDateTime(value: string | undefined | null): string {
  return String(value || "").slice(0, 16).replace("T", " ");
}

export function runRecordCount(run: Run | undefined): number {
  return (run?.checkedJournals || []).reduce((sum, item) => sum + Number(item.records || 0), 0);
}
