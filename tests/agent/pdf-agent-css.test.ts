import { describe, expect, it } from "vitest";
import { allRules, expectDecls, expectDeclsInMedia } from "../css/helpers";

describe("PDF Agent sidebar and pending marker styles", () => {
  it("defines the resizable right sidebar and narrow-screen overlay", () => {
    expectDecls(".pdf-agent-panel", {
      position: "relative",
      display: "flex",
      flex: "0 1 var(--pdf-agent-width, 380px)",
      width: "var(--pdf-agent-width, 380px)",
      "min-width": "min(300px, 70%)",
      "max-width": "70%",
    });
    expectDecls(".pdf-agent-resizer", {
      position: "relative",
      cursor: "col-resize",
      "touch-action": "none",
    });
    expectDecls("html.pdf-agent-resizing", {
      cursor: "col-resize !important",
      "user-select": "none !important",
    });
    expectDeclsInMedia("max-width: 900px", ".pdf-agent-panel", {
      position: "absolute",
      "z-index": "21",
      width: "min(var(--pdf-agent-width, 380px), 70%)",
      "min-width": "min(300px, 70%)",
      "max-width": "70%",
    });
  });

  it("expands the agent sidebar into a fullscreen panel over the reading area", () => {
    expectDecls(".pdf-agent-panel.is-fullscreen", {
      position: "absolute",
      inset: "0",
      "z-index": "22",
      flex: "1 1 auto",
      width: "100%",
      "min-width": "0",
      "max-width": "none",
    });
    expectDecls(".pdf-agent-panel.is-fullscreen > .agent-panel", {
      "border-left": "0",
    });
  });

  it("styles pending agent highlights and notes distinctly", () => {
    expectDecls(".pdf-mark.is-pending .pdf-mark-highlight", {
      stroke: "var(--amber)",
      "stroke-width": "1.5",
      "stroke-dasharray": "5 4",
    });
    expectDecls(".pdf-mark-pending-badge circle", {
      fill: "var(--amber)",
    });
    expectDecls(".pdf-note-pending", {
      color: "var(--amber)",
      "white-space": "nowrap",
    });
  });

  it("animates source jumps with a reduced-motion fallback", () => {
    expectDecls(".pdf-agent-focus-highlight", {
      "pointer-events": "none",
    });
    for (const selector of [
      ".pdf-agent-focus-highlight__outline",
      ".pdf-agent-focus-highlight__page",
    ]) {
      expectDecls(selector, {
        fill: "transparent",
        stroke: "var(--pdf-accent)",
        "stroke-width": "2.5",
        "vector-effect": "non-scaling-stroke",
        animation: "pdf-agent-focus-outline 2.2s cubic-bezier(0.22, 1, 0.36, 1) both",
      });
    }
    const highlightRules = allRules.filter((rule) => rule.selector.includes(".pdf-agent-focus-highlight"));
    expect(highlightRules.some((rule) => rule.selector.includes("__glow"))).toBe(false);
    for (const rule of highlightRules) {
      for (const value of rule.declarations.values()) {
        expect(value, rule.selector).not.toContain("gradient");
        expect(value, rule.selector).not.toContain("pdf-agent-focus-glow");
      }
    }
    for (const selector of [
      ".pdf-agent-focus-highlight__outline",
      ".pdf-agent-focus-highlight__page",
    ]) {
      expectDeclsInMedia("prefers-reduced-motion: reduce", selector, {
        animation: "none",
        opacity: "1",
      });
    }

    expectDecls(".pdf-agent-focus-highlight.is-kind-figure .pdf-agent-focus-highlight__outline", {
      stroke: "var(--amber, #b45309)",
    });
    expectDecls(".pdf-agent-focus-highlight.is-kind-passage .pdf-agent-focus-highlight__outline", {
      fill: "color-mix(in srgb, var(--green, #15803d) 16%, transparent)",
      stroke: "var(--green, #15803d)",
    });
    expectDecls("html:not(.onboarding-window-mode) .pdf-overlay .pdf-note-card.is-pending", {
      "border-color": "var(--line)",
      background: "var(--surface-subtle)",
    });
  });

  it("keeps multi-location highlights visible and styles the next-citation control", () => {
    expectDecls(".pdf-agent-focus-highlight.is-multi", {
      opacity: "0.5",
      transition: "opacity 0.16s ease",
    });
    expectDecls(".pdf-agent-focus-highlight.is-multi.is-active", {
      opacity: "1",
    });
    for (const selector of [
      ".pdf-agent-focus-highlight.is-multi .pdf-agent-focus-highlight__outline",
      ".pdf-agent-focus-highlight.is-multi .pdf-agent-focus-highlight__page",
    ]) {
      expectDecls(selector, {
        animation: "none",
        opacity: "1",
      });
    }
    expectDecls(".pdf-agent-focus-highlight.is-multi.is-active .pdf-agent-focus-highlight__outline", {
      "stroke-width": "3",
    });
    expectDecls(".pdf-agent-focus-nav", {
      position: "absolute",
      top: "14px",
      left: "50%",
      "z-index": "14",
      display: "inline-flex",
      "border-radius": "999px",
      background: "var(--pdf-panel-bg)",
      transform: "translateX(-50%)",
    });
    expectDecls(".pdf-agent-focus-nav__next", {
      display: "inline-flex",
      "align-items": "center",
      "border-radius": "999px",
      background: "var(--pdf-control-hover)",
      cursor: "pointer",
    });
    expectDeclsInMedia("prefers-reduced-motion: reduce", ".pdf-agent-focus-nav", {
      transition: "none",
    });
  });
});
