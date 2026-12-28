const SVG_NAMESPACE = "http://www.w3.org/2000/svg";
const MAX_SVG_SOURCE_LENGTH = 512_000;
const MAX_ARTIFACT_TITLE_LENGTH = 160;
const FORBIDDEN_SVG_ELEMENTS = new Set([
  "audio",
  "base",
  "button",
  "canvas",
  "embed",
  "foreignobject",
  "form",
  "handler",
  "iframe",
  "input",
  "link",
  "meta",
  "object",
  "option",
  "script",
  "select",
  "textarea",
  "video",
]);
const SAFE_SVG_REFERENCE_RE = /^data:image\/(?:png|jpe?g|webp|gif);base64,[a-z0-9+/=\s]+$/i;
const EXTERNAL_CSS_URL_RE = /url\s*\(\s*(['"]?)(.*?)\1\s*\)/gi;

export function isSvgMediaType(value: string | undefined): boolean {
  if (!value) return false;
  return /^image\/svg(?:\+xml)?(?:\s*;|$)/i.test(value.trim());
}

export function isSvgLanguage(value: string | undefined): boolean {
  if (!value) return false;
  const normalized = value.trim().toLowerCase();
  return normalized === "svg"
    || normalized === "image/svg+xml"
    || normalized === "image/svg"
    || normalized === "application/svg+xml";
}

export function isSvgCodeBlock(block: { language?: string; code: string }): boolean {
  if (isSvgLanguage(block.language)) return true;
  const language = block.language?.trim().toLowerCase();
  if (language && language !== "xml") return false;
  return /^\s*(?:<\?xml[\s\S]*?\?>\s*)?<svg\b/i.test(block.code);
}

function isSafeSvgReference(value: string): boolean {
  const trimmed = value.trim();
  if (trimmed.startsWith("#")) return true;
  return SAFE_SVG_REFERENCE_RE.test(trimmed);
}

function containsUnsafeCss(value: string): boolean {
  if (!value) return false;
  const lower = value.toLowerCase();
  if (
    lower.includes("javascript:")
    || lower.includes("vbscript:")
    || lower.includes("expression(")
    || lower.includes("@import")
    || lower.includes("-moz-binding")
    || lower.includes("behavior:")
  ) {
    return true;
  }
  for (const match of lower.matchAll(EXTERNAL_CSS_URL_RE)) {
    const target = (match[2] ?? "").trim();
    if (!isSafeSvgReference(target)) return true;
  }
  return false;
}

function cleanArtifactTitle(value: string | null | undefined): string | undefined {
  const cleaned = value?.replace(/\s+/g, " ").trim();
  if (!cleaned) return undefined;
  return cleaned.length > MAX_ARTIFACT_TITLE_LENGTH
    ? `${cleaned.slice(0, MAX_ARTIFACT_TITLE_LENGTH - 1).trimEnd()}…`
    : cleaned;
}

function parseSvgLength(value: string | null | undefined): number | null {
  if (!value) return null;
  const match = /^(?:\d+(?:\.\d+)?|\.\d+)(?:px)?$/i.exec(value.trim());
  if (!match) return null;
  const parsed = Number.parseFloat(match[0]);
  return Number.isFinite(parsed) && parsed > 0 ? parsed : null;
}

function parseSvgViewBox(value: string | null | undefined): { width: number; height: number } | null {
  if (!value) return null;
  const parts = value.trim().split(/[\s,]+/).map(Number);
  if (parts.length !== 4 || parts.some((part) => !Number.isFinite(part))) return null;
  const [, , width, height] = parts;
  if (width === undefined || height === undefined || width <= 0 || height <= 0) return null;
  return { width, height };
}

function formatSvgDimension(value: number): string {
  return String(Math.round(value * 1000) / 1000);
}

function stripSvgRootSizeStyle(style: string): string {
  return style
    .replace(/(^|;)\s*width\s*:[^;]*(?=;|$)/gi, "$1")
    .replace(/(^|;)\s*height\s*:[^;]*(?=;|$)/gi, "$1")
    .replace(/;;+/g, ";")
    .replace(/^;+|;+$/g, "")
    .trim();
}

function normalizeSvgRootSize(root: Element): void {
  const rawViewBox = root.getAttribute("viewBox") ?? root.getAttribute("viewbox");
  const viewBox = parseSvgViewBox(rawViewBox);
  if (viewBox && !root.getAttribute("viewBox")) {
    root.setAttribute("viewBox", rawViewBox ?? "");
    root.removeAttribute("viewbox");
  }
  let width = parseSvgLength(root.getAttribute("width"));
  let height = parseSvgLength(root.getAttribute("height"));
  if (width === null && height === null) {
    width = viewBox?.width ?? 300;
    height = viewBox?.height ?? 150;
  } else if (width === null) {
    width = viewBox && height !== null ? (height * viewBox.width) / viewBox.height : 300;
  } else if (height === null) {
    height = viewBox ? (width * viewBox.height) / viewBox.width : 150;
  }
  const formattedWidth = formatSvgDimension(width ?? 300);
  const formattedHeight = formatSvgDimension(height ?? 150);
  root.setAttribute("width", formattedWidth);
  root.setAttribute("height", formattedHeight);
  const originalStyle = root.getAttribute("style") ?? "";
  const cleanedStyle = stripSvgRootSizeStyle(originalStyle);
  root.setAttribute(
    "style",
    `${cleanedStyle ? `${cleanedStyle}; ` : ""}width:${formattedWidth}px; height:${formattedHeight}px`,
  );
}

function parseSvgRoot(source: string): Element | null {
  const trimmed = source.trim();
  if (!trimmed || trimmed.length > MAX_SVG_SOURCE_LENGTH) return null;
  if (trimmed.includes("\0")) return null;
  if (/<!DOCTYPE|<!ENTITY/i.test(trimmed)) return null;
  if (/<\?(?!xml(?:\s|\?))/i.test(trimmed)) return null;
  if (typeof DOMParser === "undefined") return null;

  const documentNode = new DOMParser().parseFromString(trimmed, "image/svg+xml");
  const root = documentNode.documentElement;
  if (!root || root.localName.toLowerCase() !== "svg") return null;
  if (documentNode.getElementsByTagName("parsererror").length > 0) return null;
  if (root.namespaceURI && root.namespaceURI !== SVG_NAMESPACE) return null;
  if (!root.namespaceURI) root.setAttribute("xmlns", SVG_NAMESPACE);
  return root;
}

function isValidSvgElement(element: Element): boolean {
  const name = element.localName.toLowerCase();
  if (FORBIDDEN_SVG_ELEMENTS.has(name)) return false;
  for (const attribute of Array.from(element.attributes)) {
    const attributeName = attribute.name.toLowerCase();
    if (attributeName.startsWith("on")) return false;
    if (
      attributeName === "href"
      || attributeName === "src"
      || attributeName.endsWith(":href")
    ) {
      if (!isSafeSvgReference(attribute.value)) return false;
    }
    if (containsUnsafeCss(attribute.value)) return false;
  }
  if (name === "style" && containsUnsafeCss(element.textContent ?? "")) return false;
  for (const child of Array.from(element.children)) {
    if (!isValidSvgElement(child)) return false;
  }
  return true;
}

export function buildSafeSvgDataUrl(source: string): string | undefined {
  if (typeof XMLSerializer === "undefined") return undefined;
  const root = parseSvgRoot(source);
  if (!root) return undefined;
  if (!isValidSvgElement(root)) return undefined;
  normalizeSvgRootSize(root);

  const serialized = new XMLSerializer().serializeToString(root);
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(serialized)}`;
}

export function extractSvgTitle(source: string): string | undefined {
  const root = parseSvgRoot(source);
  if (!root) return undefined;
  const directTitle = Array.from(root.children)
    .find((child) => child.localName.toLowerCase() === "title")
    ?.textContent;
  const title = directTitle ?? root.getElementsByTagName("title")[0]?.textContent;
  return cleanArtifactTitle(title) ?? cleanArtifactTitle(root.getAttribute("aria-label"));
}

function decodeBase64Utf8(value: string): string | undefined {
  const atobFn = globalThis.atob;
  if (typeof atobFn !== "function") return undefined;
  try {
    const binary = atobFn(value.replace(/\s+/g, ""));
    const bytes = Uint8Array.from(binary, (character) => character.charCodeAt(0));
    return new TextDecoder().decode(bytes);
  } catch {
    return undefined;
  }
}

function isHttpSvgUrl(value: string): boolean {
  try {
    const url = new URL(value);
    return (url.protocol === "http:" || url.protocol === "https:") && /\.svg$/i.test(url.pathname);
  } catch {
    return false;
  }
}

function decodeSvgDataUrl(value: string): string | undefined {
  if (!/^data:image\/svg(?:\+xml)?(?:[;,]|$)/i.test(value)) return undefined;
  const comma = value.indexOf(",");
  if (comma < 0) return undefined;
  const metadata = value.slice(5, comma);
  const payload = value.slice(comma + 1);
  if (/;\s*base64\b/i.test(metadata)) return decodeBase64Utf8(payload);
  try {
    return decodeURIComponent(payload);
  } catch {
    return undefined;
  }
}

export function safeSvgImageSrc(value: string | undefined): string | undefined {
  if (!value) return undefined;
  const trimmed = value.trim();
  if (!trimmed) return undefined;
  if (isHttpSvgUrl(trimmed)) return trimmed;
  if (/^data:image\/svg(?:\+xml)?/i.test(trimmed)) {
    const source = decodeSvgDataUrl(trimmed);
    return source ? buildSafeSvgDataUrl(source) : undefined;
  }
  return undefined;
}
