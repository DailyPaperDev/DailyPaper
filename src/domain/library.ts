import type { LibraryPaperItem, LibraryTag } from "../types/api";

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
