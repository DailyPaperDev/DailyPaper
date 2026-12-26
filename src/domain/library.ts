import type { LibraryPaperItem, LibraryPdfSource, LibraryTag } from "../types/api";

export function libraryAuthorsText(paper: Pick<LibraryPaperItem, "authors">): string {
  return (paper.authors || [])
    .map((author) => String(author || "").trim())
    .filter(Boolean)
    .join(", ");
}

export function libraryJournalText(paper: Pick<LibraryPaperItem, "journal">): string {
  const value = (paper.journal || "").trim();
  return value && value.toLowerCase() !== "library" ? value : "";
}

export function libraryDoiText(paper: Pick<LibraryPaperItem, "doi">): string {
  const value = (paper.doi || "").trim();
  return value && !value.toLowerCase().startsWith("local:") ? value : "";
}

export function libraryDoiUrl(doi: string): string {
  return `https://doi.org/${doi
    .split("/")
    .map((part) => encodeURIComponent(part))
    .join("/")}`;
}

export function libraryAddedDate(paper: Pick<LibraryPaperItem, "poolAddedAt" | "collectedDate">): string {
  return (paper.poolAddedAt || paper.collectedDate || "").slice(0, 10);
}

export function libraryAvailableTags(
  tags: LibraryTag[],
  assignedTags: LibraryTag[] = [],
): LibraryTag[] {
  const seen = new Set(
    (assignedTags || [])
      .map((tag) => String(tag.name || "").trim().toLowerCase())
      .filter(Boolean),
  );
  const available: LibraryTag[] = [];
  for (const tag of tags || []) {
    const name = String(tag.name || "").trim();
    const key = name.toLowerCase();
    if (!name || seen.has(key)) continue;
    seen.add(key);
    available.push({ ...tag, name });
  }
  return available;
}

export function normalizeDoi(raw: string | null | undefined): string {
  let text = (raw || "").trim().toLowerCase();
  for (const prefix of [
    "https://doi.org/",
    "http://doi.org/",
    "https://dx.doi.org/",
    "http://dx.doi.org/",
    "doi:",
  ]) {
    if (text.startsWith(prefix)) {
      text = text.slice(prefix.length).trim();
      break;
    }
  }
  return text.replace(/[.;,]+$/g, "");
}

const PDF_PUBLISHER_DOMAINS = [
  "nature.com",
  "science.org",
  "sciencedirect.com",
  "cell.com",
  "springer.com",
  "wiley.com",
  "tandfonline.com",
  "taylorandfrancis.com",
  "sagepub.com",
  "oup.com",
  "cambridge.org",
  "jamanetwork.com",
  "nejm.org",
  "bmj.com",
  "plos.org",
  "frontiersin.org",
  "mdpi.com",
  "ieee.org",
  "acs.org",
  "rsc.org",
  "aip.org",
  "annualreviews.org",
  "elsevier.com",
  "biomedcentral.com",
  "springeropen.com",
  "jstor.org",
  "lww.com",
];

const PDF_OA_DOMAINS = [
  "ncbi.nlm.nih.gov",
  "europepmc.org",
  "ebi.ac.uk",
  "doaj.org",
  "core.ac.uk",
  "zenodo.org",
  "figshare.com",
  "hal.science",
  "osf.io",
  "pmc.ncbi.nlm.nih.gov",
];

const PDF_PREPRINT_DOMAINS = [
  "biorxiv.org",
  "medrxiv.org",
  "arxiv.org",
  "chemrxiv.org",
  "ssrn.com",
  "preprints.org",
  "researchsquare.com",
  "psyarxiv.com",
  "socarxiv.org",
  "eartharxiv.org",
  "techrxiv.org",
  "authorea.com",
];

const PDF_IGNORED_QUERY_NAMES = new Set([
  "ref",
  "referrer",
  "source",
  "fbclid",
  "gclid",
  "download",
  "pdf",
  "format",
  "type",
  "isallowed",
  "trackingid",
  "af",
]);

function pdfHost(url: string): string {
  try {
    return new URL(url).hostname.toLowerCase().replace(/^www\./, "");
  } catch {
    return "";
  }
}

function pdfHostMatches(host: string, domains: readonly string[]): boolean {
  const normalized = host.trim().replace(/^www\./, "").toLowerCase();
  return domains.some((domain) => normalized === domain || normalized.endsWith(`.${domain}`));
}

function isPreprintPdfUrl(host: string, path: string): boolean {
  if (pdfHostMatches(host, PDF_PREPRINT_DOMAINS)) {
    if (host === "osf.io") return path.toLowerCase().includes("/preprints/");
    return true;
  }
  return path.toLowerCase().includes("/preprint");
}

function stripPrefixCi(value: string, prefix: string): string | null {
  return value.slice(0, prefix.length).toLowerCase() === prefix.toLowerCase()
    ? value.slice(prefix.length)
    : null;
}

function stripSuffixCi(value: string, suffix: string): string | null {
  if (value.length < suffix.length) return null;
  return value.slice(value.length - suffix.length).toLowerCase() === suffix.toLowerCase()
    ? value.slice(0, value.length - suffix.length)
    : null;
}

function stripVersionSuffix(value: string): string {
  let end = value.length;
  while (end > 0 && value[end - 1] >= "0" && value[end - 1] <= "9") end -= 1;
  if (
    end > 0
    && end < value.length
    && (value[end - 1] === "v" || value[end - 1] === "V")
    && end >= 2
    && /[a-z0-9.]/i.test(value[end - 2])
  ) {
    return value.slice(0, end - 1);
  }
  return value;
}

function stripPdfExtension(value: string): string {
  let path = value.trim().replace(/\/+$/, "");
  for (const suffix of [".full.pdf", ".full", ".pdf"]) {
    const stripped = stripSuffixCi(path, suffix);
    if (stripped !== null) {
      path = stripped;
      break;
    }
  }
  return path.replace(/\/+$/, "");
}

function canonicalPdfPath(host: string, rawPath: string): string {
  let path = rawPath.replace(/%2f/gi, "/").replace(/%3a/gi, ":");
  path = path.replace(/\/{2,}/g, "/");
  while (path.length > 1 && path.endsWith("/")) path = path.slice(0, -1);

  if (host === "biorxiv.org" || host === "medrxiv.org") {
    const rest = stripPrefixCi(path, "/content/");
    if (rest !== null) return `/content/${stripVersionSuffix(stripPdfExtension(rest))}`;
  }
  if (host === "arxiv.org") {
    const rest = stripPrefixCi(path, "/pdf/") ?? stripPrefixCi(path, "/abs/");
    if (rest !== null) return `/abs/${stripVersionSuffix(stripPdfExtension(rest))}`;
  }
  if (host === "pmc.ncbi.nlm.nih.gov" || host === "ncbi.nlm.nih.gov") {
    const rest = stripPrefixCi(path, "/pmc/articles/") ?? stripPrefixCi(path, "/articles/");
    if (rest !== null) {
      const stripped = stripPdfExtension(rest);
      const withoutPdf = stripSuffixCi(stripped, "/pdf") ?? stripped;
      return `/articles/${withoutPdf}`;
    }
  }
  if (host === "europepmc.org") {
    const rest = stripPrefixCi(path, "/articles/");
    if (rest !== null) return `/articles/${stripPdfExtension(rest)}`;
  }
  if (host === "sciencedirect.com" || host.endsWith(".sciencedirect.com")) {
    const rest = stripPrefixCi(path, "/science/article/pii/");
    if (rest !== null) {
      const stripped = stripPdfExtension(rest);
      const withoutPdfft = stripSuffixCi(stripped, "/pdfft") ?? stripped;
      return `/science/article/pii/${withoutPdfft}`;
    }
  }
  if (
    host === "link.springer.com"
    || host === "springer.com"
    || host.endsWith(".springer.com")
    || host === "springeropen.com"
    || host.endsWith(".springeropen.com")
  ) {
    const pdfRest = stripPrefixCi(path, "/content/pdf/");
    if (pdfRest !== null) return `/article/${stripPdfExtension(pdfRest)}`;
    const articleRest = stripPrefixCi(path, "/article/");
    if (articleRest !== null) return `/article/${stripPdfExtension(articleRest)}`;
  }
  if (
    host.endsWith("wiley.com")
    || host === "tandfonline.com"
    || host.endsWith(".tandfonline.com")
    || host === "sagepub.com"
    || host.endsWith(".sagepub.com")
  ) {
    const rest = stripPrefixCi(path, "/doi/");
    if (rest !== null) {
      for (const prefix of ["pdfdirect/", "pdf/", "epdf/", "full/", "abs/", "fulltext/"]) {
        const stripped = stripPrefixCi(rest, prefix);
        if (stripped !== null) return `/doi/${stripPdfExtension(stripped)}`;
      }
      return `/doi/${stripPdfExtension(rest)}`;
    }
  }
  if (host === "mdpi.com" || host.endsWith(".mdpi.com")) {
    const stripped = stripPdfExtension(path);
    return stripSuffixCi(stripped, "/pdf") ?? stripped;
  }
  const stripped = stripPdfExtension(path);
  return stripSuffixCi(stripped, "/pdf") ?? stripped;
}

function extractPmcId(path: string): string | null {
  const lower = path.toLowerCase();
  for (let index = 0; index < lower.length - 2; index += 1) {
    if (lower.slice(index, index + 3) !== "pmc") continue;
    let end = index + 3;
    while (end < lower.length && lower[end] >= "0" && lower[end] <= "9") end += 1;
    if (end === index + 3) continue;
    if (index > 0 && /[a-z0-9]/.test(lower[index - 1])) continue;
    return lower.slice(index, end);
  }
  return null;
}

function extractPmid(host: string, path: string): string | null {
  const lower = path.toLowerCase();
  if (host === "pubmed.ncbi.nlm.nih.gov") {
    const trimmed = lower.replace(/^\/+|\/+$/g, "");
    if (trimmed && /^\d+$/.test(trimmed)) return trimmed;
  }
  if (host === "europepmc.org") {
    for (const prefix of ["/article/med/", "/abstract/med/"]) {
      const rest = stripPrefixCi(lower, prefix);
      if (rest !== null) {
        const match = /^\d+/.exec(rest);
        if (match) return match[0];
      }
    }
  }
  return null;
}

function canonicalPdfQuery(rawQuery: string): string {
  const pairs: Array<[string, string]> = [];
  for (const pair of rawQuery.split("&")) {
    if (!pair) continue;
    const separator = pair.indexOf("=");
    const name = (separator >= 0 ? pair.slice(0, separator) : pair).toLowerCase();
    const value = (separator >= 0 ? pair.slice(separator + 1) : "").toLowerCase();
    if (name.startsWith("utm_") || PDF_IGNORED_QUERY_NAMES.has(name)) continue;
    pairs.push([name, value]);
  }
  pairs.sort(([aName, aValue], [bName, bValue]) => {
    if (aName !== bName) return aName < bName ? -1 : 1;
    if (aValue === bValue) return 0;
    return aValue < bValue ? -1 : 1;
  });
  return pairs.map(([name, value]) => (value ? `${name}=${value}` : name)).join("&");
}

export function libraryPdfSourceKey(source: Pick<LibraryPdfSource, "url">): string {
  const raw = String(source.url || "").trim();
  let parsed: URL;
  try {
    parsed = new URL(raw);
  } catch {
    return raw.toLowerCase();
  }
  let host = parsed.hostname.toLowerCase().replace(/^www\./, "");
  if (host === "dx.doi.org") host = "doi.org";
  const path = canonicalPdfPath(host, parsed.pathname);

  if (host === "doi.org") {
    const doi = path.replace(/^\/+|\/+$/g, "").toLowerCase();
    if (doi) return `doi:${doi}`;
  }
  if (host === "ieeexplore.ieee.org") {
    const arnumber = parsed.searchParams.get("arnumber");
    if (arnumber) return `ieee:${arnumber}`;
    const docid = parsed.searchParams.get("docid");
    if (docid) return `ieee:${docid}`;
    const rest = stripPrefixCi(path, "/document/");
    if (rest !== null) {
      const id = rest.replace(/^\/+|\/+$/g, "");
      if (id) return `ieee:${id}`;
    }
  }
  const pmcid = extractPmcId(path);
  if (pmcid) return pmcid;
  const pmid = extractPmid(host, path);
  if (pmid) return `pmid:${pmid}`;

  const knownHost = pdfHostMatches(host, PDF_PUBLISHER_DOMAINS)
    || pdfHostMatches(host, PDF_OA_DOMAINS)
    || isPreprintPdfUrl(host, path);
  const query = knownHost ? "" : canonicalPdfQuery(parsed.search.replace(/^\?/, ""));
  return query ? `${host}${path}?${query}` : `${host}${path}`;
}

export function dedupeLibraryPdfSources(sources: LibraryPdfSource[]): LibraryPdfSource[] {
  const seenKeys = new Set<string>();
  const directLabels = new Set<string>();
  const directHosts = new Set<string>();
  const landingLabels = new Set<string>();
  const result: LibraryPdfSource[] = [];

  for (const source of sources || []) {
    const url = String(source?.url || "").trim();
    if (!url) continue;
    const key = libraryPdfSourceKey({ url });
    if (seenKeys.has(key)) continue;
    const label = String(source.label || "").trim().toLowerCase();
    const host = pdfHost(url);
    if (source.kind === "landing") {
      if (label && directLabels.has(label)) continue;
      if (host && directHosts.has(host)) continue;
      if (label && landingLabels.has(label)) continue;
    } else {
      if (label) directLabels.add(label);
      if (host) directHosts.add(host);
    }
    if (source.kind === "landing" && label) landingLabels.add(label);
    seenKeys.add(key);
    result.push(source);
  }

  const hasNonDoiLanding = result.some((source) => {
    const host = pdfHost(source.url);
    return source.kind === "landing" && host !== "doi.org" && host !== "dx.doi.org";
  });
  if (!hasNonDoiLanding) return result;
  return result.filter((source) => {
    const host = pdfHost(source.url);
    return !(source.kind === "landing" && (host === "doi.org" || host === "dx.doi.org"));
  });
}
