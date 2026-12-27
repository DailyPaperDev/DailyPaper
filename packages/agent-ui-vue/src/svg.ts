const SVG_NAMESPACE = "http://www.w3.org/2000/svg";
const MAX_SVG_SOURCE_LENGTH = 512_000;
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
    if (!target.startsWith("#")) return true;
  }
  return false;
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
  const trimmed = source.trim();
  if (!trimmed || trimmed.length > MAX_SVG_SOURCE_LENGTH) return undefined;
  if (trimmed.includes("\0")) return undefined;
  if (/<!DOCTYPE|<!ENTITY/i.test(trimmed)) return undefined;
  if (/<\?(?!xml(?:\s|\?))/i.test(trimmed)) return undefined;
  if (typeof DOMParser === "undefined" || typeof XMLSerializer === "undefined") return undefined;

  const documentNode = new DOMParser().parseFromString(trimmed, "image/svg+xml");
  const root = documentNode.documentElement;
  if (!root || root.localName.toLowerCase() !== "svg") return undefined;
  if (documentNode.getElementsByTagName("parsererror").length > 0) return undefined;
  if (root.namespaceURI && root.namespaceURI !== SVG_NAMESPACE) return undefined;
  if (!root.namespaceURI) root.setAttribute("xmlns", SVG_NAMESPACE);
  if (!isValidSvgElement(root)) return undefined;

  const serialized = new XMLSerializer().serializeToString(root);
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(serialized)}`;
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
