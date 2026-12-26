import { describe, expect, it } from "vitest";
import { expectDecls, expectDeclsInMedia } from "../css/helpers";

describe("PDF Agent sidebar and pending marker styles", () => {
  it("defines the resizable right sidebar and narrow-screen overlay", () => {
    expectDecls(".pdf-agent-panel", {
      position: "relative",
      display: "flex",
      flex: "0 1 var(--pdf-agent-width, 380px)",
      width: "var(--pdf-agent-width, 380px)",
      "min-width": "300px",
      "max-width": "640px",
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
      width: "min(var(--pdf-agent-width, 380px), 92vw)",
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
});
