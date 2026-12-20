/**
 * Lightweight delegated tooltip layer for icon buttons.
 *
 * Targets declare `data-tooltip="完整说明"`; the shared bubble is fixed above
 * the target, clamped inside the viewport and never blocks the pointer. Native
 * `title` attributes are intentionally not used for icon-only controls.
 */

let initialized = false;
let tipEl: HTMLDivElement | null = null;
let activeTarget: HTMLElement | null = null;

function ensureTip(): HTMLDivElement {
  if (tipEl) return tipEl;
  const el = document.createElement("div");
  el.id = "app-floating-tooltip";
  el.className = "app-tooltip";
  el.setAttribute("role", "tooltip");
  el.setAttribute("aria-hidden", "true");
  document.body.appendChild(el);
  tipEl = el;
  return el;
}

function hideTooltip(): void {
  if (tipEl) tipEl.classList.remove("is-visible");
  activeTarget = null;
}

function showTooltip(target: HTMLElement): void {
  const text = (target.dataset.tooltip || "").trim();
  if (!text) return;
  const el = ensureTip();
  activeTarget = target;
  el.textContent = text;
  el.classList.add("is-visible");
  el.style.left = "0px";
  el.style.top = "0px";
  const rect = target.getBoundingClientRect();
  const tipRect = el.getBoundingClientRect();
  const margin = 8;
  const gap = 7;
  let left = rect.left + rect.width / 2 - tipRect.width / 2;
  left = Math.max(margin, Math.min(left, window.innerWidth - tipRect.width - margin));
  const above = rect.top - tipRect.height - gap;
  const below = rect.bottom + gap;
  const top = above >= margin
    ? above
    : Math.min(below, Math.max(margin, window.innerHeight - tipRect.height - margin));
  el.style.left = `${Math.round(left)}px`;
  el.style.top = `${Math.round(top)}px`;
}

function closestTipTarget(node: EventTarget | null): HTMLElement | null {
  if (!(node instanceof Element)) return null;
  return node.closest<HTMLElement>("[data-tooltip]");
}

export function initTooltipLayer(): void {
  if (initialized) return;
  initialized = true;
  document.addEventListener("pointerover", (event) => {
    const target = closestTipTarget(event.target);
    if (!target || target === activeTarget) return;
    showTooltip(target);
  });
  document.addEventListener("pointerout", (event) => {
    if (!activeTarget) return;
    const related = event.relatedTarget;
    if (related instanceof Node && activeTarget.contains(related)) return;
    const from = closestTipTarget(event.target);
    if (from !== activeTarget) return;
    hideTooltip();
  });
  document.addEventListener("pointerdown", hideTooltip, true);
  document.addEventListener("focusin", (event) => {
    const target = closestTipTarget(event.target);
    if (!target || target === activeTarget) return;
    if (target.matches(":focus-visible")) showTooltip(target);
  });
  document.addEventListener("focusout", (event) => {
    if (!activeTarget) return;
    if (event.target === activeTarget) hideTooltip();
  });
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape") hideTooltip();
  });
  window.addEventListener("scroll", hideTooltip, true);
  window.addEventListener("resize", hideTooltip);
}
