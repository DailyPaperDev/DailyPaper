const MAX_HTML_SOURCE_LENGTH = 1_000_000;

const HTML_LANGUAGES = new Set([
  "html",
  "htm",
  "xhtml",
  "text/html",
  "application/xhtml+xml",
]);

const HTML_DOCUMENT_RE = /(?:<!doctype\s+html[\s>]|<html[\s>]|<head[\s>]|<body[\s>])/i;
const HTML_ROOT_RE = /^\s*(?:<!doctype\s+html[\s>]|<html[\s>])/i;
const HTML_FRAGMENT_STYLE = [
  "html,body{margin:0;min-height:100%;font-family:system-ui,-apple-system,'Segoe UI',sans-serif;background:#fff;color:#111}",
  "*,*::before,*::after{box-sizing:border-box}",
].join("");

export function isHtmlLanguage(value: string | undefined): boolean {
  if (!value) return false;
  return HTML_LANGUAGES.has(value.trim().toLowerCase());
}

export function isHtmlCodeBlock(block: { language?: string; code: string }): boolean {
  if (isHtmlLanguage(block.language)) return true;
  const language = block.language?.trim().toLowerCase();
  if (language && language !== "xml") return false;
  return HTML_ROOT_RE.test(block.code);
}

export function buildHtmlDocument(source: string): string | undefined {
  const trimmed = source.trim();
  if (!trimmed || trimmed.length > MAX_HTML_SOURCE_LENGTH || trimmed.includes("\0")) return undefined;
  if (HTML_DOCUMENT_RE.test(trimmed)) return trimmed;
  return [
    "<!DOCTYPE html>",
    '<html lang="en">',
    "<head>",
    '<meta charset="utf-8">',
    '<meta name="viewport" content="width=device-width, initial-scale=1">',
    `<style>${HTML_FRAGMENT_STYLE}</style>`,
    "</head>",
    "<body>",
    trimmed,
    "</body>",
    "</html>",
  ].join("");
}
