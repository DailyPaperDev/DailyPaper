/** Main app scroll container: viewport scrollbar starts below the custom title bar. */
export function appScroller(): HTMLElement {
  const element = document.getElementById("app");
  return element instanceof HTMLElement ? element : document.documentElement;
}

/** Detect macOS WebView so the custom title bar can use native-style window controls. */
export function isMacPlatform(): boolean {
  if (typeof navigator === "undefined") return false;
  return /mac/i.test(navigator.platform) || /macintosh|mac os x/i.test(navigator.userAgent);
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

export async function copyTextToClipboard(text: string): Promise<boolean> {
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // Fall back to the legacy copy command when the Clipboard API is unavailable or denied.
  }

  let helper: HTMLTextAreaElement | null = null;
  try {
    helper = document.createElement("textarea");
    helper.value = text;
    helper.setAttribute("readonly", "");
    helper.style.position = "fixed";
    helper.style.opacity = "0";
    helper.style.pointerEvents = "none";
    document.body.appendChild(helper);
    helper.select();
    return document.execCommand("copy");
  } catch {
    return false;
  } finally {
    helper?.remove();
  }
}
