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
export const HTML_PDF_PAGE_MESSAGE_TYPE = "dailypaper:pdf-page";
export const HTML_PDF_PAGE_BRIDGE_SCRIPT = [
  "(function(){",
  `var type="${HTML_PDF_PAGE_MESSAGE_TYPE}";`,
  "function closestTarget(node){",
  "var current=node&&node.nodeType===1?node:node&&node.parentElement;",
  "if(!current||typeof current.closest!==\"function\")return null;",
  "return current.closest(\"[data-pdf-page],[data-dailypaper-page],[data-page],a[href]\");",
  "}",
  "function pageNumber(value){",
  "if(value===undefined||value===null)return null;",
  "var text=String(value).trim();",
  "if(!/^\\d+$/.test(text))return null;",
  "var page=Number(text);",
  "return Number.isSafeInteger(page)&&page>=1?page:null;",
  "}",
  "function targetPage(target){",
  "var attributes=[\"data-pdf-page\",\"data-dailypaper-page\",\"data-page\"];",
  "for(var i=0;i<attributes.length;i+=1){",
  "var page=pageNumber(target.getAttribute(attributes[i]));",
  "if(page!==null)return page;",
  "}",
  "var href=(target.getAttribute(\"href\")||\"\").trim();",
  "if(!href)return null;",
  "var patterns=[",
  "/^(?:pdf-page|paper-page|pdf):(?:\\/\\/)?(?:page\\/)?(\\d+)(?:[#?].*)?$/i,",
  "/^#(?:page|p)=?(\\d+)$/i,",
  "/^#page-(\\d+)$/i,",
  "/^#p(\\d+)$/i",
  "];",
  "for(var j=0;j<patterns.length;j+=1){",
  "var match=patterns[j].exec(href);",
  "if(match){var matched=pageNumber(match[1]);if(matched!==null)return matched;}",
  "}",
  "return null;",
  "}",
  "function hashTarget(href){",
  "var raw=href.slice(1);",
  "if(!raw)return null;",
  "var id=raw;",
  "try{id=decodeURIComponent(raw);}catch(e){}",
  "if(!id)return null;",
  "if(typeof document.getElementById===\"function\"){",
  "var element=document.getElementById(id);",
  "if(element)return element;",
  "}",
  "if(typeof document.getElementsByName===\"function\"){",
  "var named=document.getElementsByName(id);",
  "if(named&&named.length)return named[0];",
  "}",
  "return null;",
  "}",
  "function scrollToHashTarget(href){",
  "var target=hashTarget(href);",
  "if(!target||typeof target.scrollIntoView!==\"function\")return;",
  "try{target.scrollIntoView({behavior:\"smooth\",block:\"start\"});}",
  "catch(error){target.scrollIntoView();}",
  "}",
  "document.addEventListener(\"click\",function(event){",
  "var target=closestTarget(event.target);",
  "if(!target)return;",
  "var page=targetPage(target);",
  "if(page!==null){",
  "event.preventDefault();",
  "window.parent.postMessage({type:type,page:page},\"*\");",
  "return;",
  "}",
  "var href=(target.getAttribute(\"href\")||\"\").trim();",
  "if(href.charAt(0)!==\"#\")return;",
  "event.preventDefault();",
  "scrollToHashTarget(href);",
  "},true);",
  "})();",
].join("");
const HTML_FRAGMENT_STYLE = [
  "html,body{margin:0;min-height:100%;font-family:system-ui,-apple-system,'Segoe UI',sans-serif;background:#fff;color:#111}",
  "*,*::before,*::after{box-sizing:border-box}",
].join("");
const MAX_ARTIFACT_TITLE_LENGTH = 160;

function cleanArtifactTitle(value: string | null | undefined): string | undefined {
  const cleaned = value?.replace(/\s+/g, " ").trim();
  if (!cleaned) return undefined;
  return cleaned.length > MAX_ARTIFACT_TITLE_LENGTH
    ? `${cleaned.slice(0, MAX_ARTIFACT_TITLE_LENGTH - 1).trimEnd()}…`
    : cleaned;
}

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
  const documentSource = HTML_DOCUMENT_RE.test(trimmed) ? trimmed : [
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
  return injectPdfPageBridge(documentSource);
}

export function extractHtmlTitle(source: string): string | undefined {
  const trimmed = source.trim();
  if (!trimmed || trimmed.length > MAX_HTML_SOURCE_LENGTH || trimmed.includes("\0")) return undefined;
  if (typeof DOMParser === "undefined") return undefined;
  try {
    const parsed = new DOMParser().parseFromString(trimmed, "text/html");
    return cleanArtifactTitle(parsed.querySelector("head > title")?.textContent)
      ?? cleanArtifactTitle(parsed.querySelector("title")?.textContent)
      ?? cleanArtifactTitle(parsed.querySelector("h1")?.textContent)
      ?? cleanArtifactTitle(parsed.querySelector("h2")?.textContent);
  } catch {
    return undefined;
  }
}

function injectPdfPageBridge(documentSource: string): string {
  const script = `<script>${HTML_PDF_PAGE_BRIDGE_SCRIPT}</script>`;
  const lower = documentSource.toLowerCase();
  const bodyClose = lower.lastIndexOf("</body>");
  if (bodyClose >= 0) {
    return `${documentSource.slice(0, bodyClose)}${script}${documentSource.slice(bodyClose)}`;
  }
  const htmlClose = lower.lastIndexOf("</html>");
  if (htmlClose >= 0) {
    return `${documentSource.slice(0, htmlClose)}${script}${documentSource.slice(htmlClose)}`;
  }
  return `${documentSource}${script}`;
}
