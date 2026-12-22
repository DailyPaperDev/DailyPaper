/** Main app scroll container: viewport scrollbar starts below the custom title bar. */
export function appScroller(): HTMLElement {
  const element = document.getElementById("app");
  return element instanceof HTMLElement ? element : document.documentElement;
}

export function paperAnchorTop(paperId: string): number | null {
  const entry = document.querySelector<HTMLElement>(`.paper-entry[data-paper-id="${CSS.escape(paperId)}"]`);
  return entry ? entry.getBoundingClientRect().top : null;
}

export function restorePaperAnchor(paperId: string, anchorTop: number | null): void {
  const entry = document.querySelector<HTMLElement>(`.paper-entry[data-paper-id="${CSS.escape(paperId)}"]`);
  if (entry && typeof anchorTop === "number") {
    appScroller().scrollBy({ top: entry.getBoundingClientRect().top - anchorTop, left: 0, behavior: "instant" });
  }
}
