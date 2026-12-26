import { describe, expect, it } from "vitest";
import {
  expectDecls,
  expectDeclsInMedia,
  mainSelector as main,
} from "./helpers";

describe("PDF 覆盖层基础结构", () => {
  it("pdf-viewer-open 锁定滚动并隐藏滚动条", () => {
    expectDecls("html.pdf-viewer-open", {
      overflow: "hidden",
      "scrollbar-width": "none",
    });
    expectDecls("html.pdf-viewer-open body", {
      overflow: "hidden",
      "scrollbar-width": "none",
    });
    expectDecls("html.pdf-viewer-open #app", {
      overflow: "hidden",
      "scrollbar-width": "none",
    });
    expectDecls("html.pdf-viewer-open::-webkit-scrollbar", { display: "none" });
    expectDecls("html.pdf-viewer-open body::-webkit-scrollbar", { display: "none" });
    expectDecls("html.pdf-viewer-open #app::-webkit-scrollbar", { display: "none" });
  });

  it(".pdf-overlay fixed 铺满、纵向 flex 与隐藏态", () => {
    expectDecls(".pdf-overlay", {
      position: "fixed",
      inset: "0",
      "z-index": "60",
      display: "flex",
      "flex-direction": "column",
      "overscroll-behavior": "contain",
      background: "var(--pdf-stage-bg)",
      color: "var(--pdf-body)",
      overflow: "hidden",
    });
    expectDecls(".pdf-overlay.is-hidden", {
      "z-index": "-1",
      visibility: "hidden",
      opacity: "0",
      "pointer-events": "none",
    });
    expectDecls(".pdf-overlay.is-hidden *", {
      "pointer-events": "none !important",
    });
  });

  it("PDF 主题变量同时提供浅色与深色 stage/selection 覆盖", () => {
    expectDecls(".pdf-overlay", {
      "--pdf-paper": "#ffffff",
      "--pdf-toolbar-bg": "var(--paper)",
      "--pdf-panel-bg": "var(--paper)",
      "--pdf-quote-bg": "var(--surface-subtle)",
      "--pdf-ink": "var(--ink)",
      "--pdf-body": "var(--body)",
      "--pdf-muted": "var(--muted)",
      "--pdf-line": "var(--line)",
      "--pdf-line-soft": "var(--line-soft)",
      "--pdf-accent": "var(--blue)",
      "--pdf-accent-soft": "var(--surface-hover)",
      "--pdf-accent-ink": "var(--paper)",
      "--pdf-hover": "var(--surface-hover)",
      "--pdf-danger": "var(--red)",
      "--pdf-control-bg": "var(--paper)",
      "--pdf-control-hover": "var(--surface-hover)",
      "--pdf-control-border": "var(--line)",
      "--epdf-page-shadow": "none",
      "--epdf-page-background": "#ffffff",
    });
    expectDecls(main(".pdf-overlay"), {
      "--pdf-swatch-border": "rgba(31, 28, 24, 0.2)",
      "--pdf-stage-bg": "#f0ece3",
      "--pdf-selection-bg": "rgba(45, 98, 137, 0.2)",
      "--epdf-scrollbar-thumb": "rgba(31, 28, 24, 0.26)",
    });
    expectDecls(':root[data-theme="dark"] .pdf-overlay', {
      "--pdf-swatch-border": "rgba(255, 255, 255, 0.22)",
      "--pdf-stage-bg": "#101113",
      "--pdf-selection-bg": "rgba(123, 165, 225, 0.3)",
      "--epdf-scrollbar-thumb": "rgba(255, 255, 255, 0.32)",
    });
  });

  it("覆盖层工具栏、标题与 body/frame 布局", () => {
    expectDecls(".pdf-overlay-bar", {
      display: "flex",
      "flex-wrap": "wrap",
      "align-items": "center",
      "justify-content": "space-between",
      gap: "7px 12px",
      color: "var(--pdf-ink)",
    });
    expectDecls(main(".pdf-overlay-bar"), {
      padding: "8px 16px",
      background: "var(--paper)",
      "border-bottom": "1px solid var(--line-soft)",
    });
    expectDecls(".pdf-overlay-heading", {
      display: "flex",
      flex: "1 1 auto",
      "align-items": "center",
      gap: "8px",
      "min-width": "0",
    });
    expectDecls(".pdf-overlay-name", {
      "max-width": "min(44vw, 420px)",
      overflow: "hidden",
      "text-overflow": "ellipsis",
      "white-space": "nowrap",
    });
    expectDecls(main(".pdf-overlay-name"), {
      color: "var(--ink)",
      "font-size": "13.5px",
      "font-weight": "500",
    });
    expectDecls(".pdf-overlay-body", {
      display: "flex",
      flex: "1",
      "flex-direction": "column",
      "min-height": "0",
    });
    expectDecls(".pdf-frame", {
      flex: "1",
      width: "100%",
      height: "100%",
      border: "0",
      background: "var(--paper)",
    });
    expectDecls(".pdf-overlay .text-btn", { "white-space": "nowrap" });
  });

  it("提示/错误态、加载占位与 native fallback", () => {
    expectDecls(".pdf-overlay-hint", {
      padding: "24px 16px",
      "text-align": "center",
      "font-size": "14px",
    });
    expectDecls(main(".pdf-overlay-hint"), { color: "var(--muted)" });
    expectDecls(main(".pdf-overlay .pdf-overlay-hint.is-error"), {
      color: "var(--pdf-danger)",
    });
    expectDecls(".pdf-reader-stage .pdf-overlay-hint", {
      display: "flex",
      "flex-direction": "column",
      "align-items": "center",
      "justify-content": "center",
      gap: "8px",
      height: "100%",
    });
    expectDecls(".pdf-notes-body .pdf-overlay-hint", { padding: "18px 8px" });
    expectDecls(".pdf-native-fallback", {
      display: "flex",
      "flex-direction": "column",
      width: "100%",
      height: "100%",
      "min-height": "0",
    });
    expectDecls(".pdf-native-fallback > .pdf-overlay-hint", {
      flex: "none",
      padding: "8px 12px",
      background: "var(--pdf-toolbar-bg)",
      "border-bottom": "1px solid var(--pdf-line)",
    });
    expectDecls(".pdf-native-fallback .pdf-frame", {
      flex: "1",
      "min-height": "0",
      height: "auto",
      background: "#ffffff",
    });
    expectDecls(".pdf-error-actions", {
      display: "inline-flex",
      gap: "8px",
      "margin-left": "8px",
    });
  });

  it("阅读器壳层与标记层/高亮/备注徽标", () => {
    expectDecls(".pdf-reader-shell", {
      position: "relative",
      display: "flex",
      flex: "1",
      "min-height": "0",
      overflow: "hidden",
    });
    expectDecls(".pdf-reader-stage", {
      position: "relative",
      flex: "1",
      "min-width": "0",
      "min-height": "0",
      overflow: "hidden",
      background: "var(--pdf-stage-bg)",
    });
    expectDecls(".pdf-stage", {
      width: "100%",
      height: "100%",
      background: "var(--pdf-stage-bg)",
    });
    expectDecls(".pdf-stage [data-embedpdf-scrollbar]", {
      "z-index": "8",
      background: "transparent",
    });
    expectDecls('.pdf-stage [data-embedpdf-scrollbar][data-axis="y"]', {
      width: "var(--scrollbar-size) !important",
    });
    expectDecls('.pdf-stage [data-embedpdf-scrollbar][data-axis="x"]', {
      height: "var(--scrollbar-size) !important",
    });
    expectDecls('.pdf-stage [data-embedpdf-scrollbar][data-axis="y"] [data-embedpdf-scrollbar-thumb]', {
      left: "1px !important",
      right: "1px !important",
      "border-radius": "999px !important",
      background: "var(--scrollbar-thumb) !important",
    });
    expectDecls('.pdf-stage [data-embedpdf-scrollbar][data-axis="x"] [data-embedpdf-scrollbar-thumb]', {
      top: "1px !important",
      bottom: "1px !important",
      "border-radius": "999px !important",
      background: "var(--scrollbar-thumb) !important",
    });
    expectDecls(".pdf-mark-layer", {
      position: "absolute",
      inset: "0",
      "z-index": "3",
      width: "100%",
      height: "100%",
      overflow: "visible",
      "pointer-events": "none",
    });
    expectDecls(".pdf-mark-highlight", {
      "fill-opacity": "0.42",
      stroke: "none",
      "pointer-events": "auto",
      cursor: "pointer",
    });
    expectDecls(".pdf-mark-line", {
      fill: "none",
      "stroke-linecap": "round",
      "stroke-width": "2",
      opacity: "0.92",
      "pointer-events": "none",
    });
    expectDecls(".pdf-mark.is-selected .pdf-mark-line", { "stroke-width": "3" });
    expectDecls(".pdf-mark-hit", {
      fill: "none",
      stroke: "transparent",
      "stroke-linecap": "round",
      "stroke-width": "12",
      "pointer-events": "stroke",
      cursor: "pointer",
    });
    expectDecls(".pdf-mark-note-badge", {
      "pointer-events": "auto",
      cursor: "pointer",
      outline: "none",
    });
    expectDecls(main(".pdf-mark-note-badge"), { fill: "var(--paper)" });
    expectDecls(".pdf-mark-note-badge circle", {
      fill: "var(--pdf-accent)",
      stroke: "var(--pdf-paper)",
      "stroke-width": "1.2",
    });
    expectDecls(".pdf-mark-note-badge text", {
      fill: "var(--pdf-accent-ink)",
      "font-size": "9px",
      "font-weight": "700",
      "user-select": "none",
      "pointer-events": "none",
    });
  });
});

describe("PDF 工具栏与选区颜色", () => {
  it(".pdf-tool-btn / .pdf-icon-btn 基础尺寸与 hover/active", () => {
    expectDecls(".pdf-tool-btn", {
      display: "inline-flex",
      "align-items": "center",
      "justify-content": "center",
      "min-height": "28px",
      padding: "3px 8px",
      border: "1px solid var(--pdf-control-border)",
      background: "var(--pdf-control-bg)",
      "font-size": "12.5px",
      "line-height": "1.35",
      "text-decoration": "none",
      "white-space": "nowrap",
    });
    expectDecls(".pdf-icon-btn", {
      display: "inline-flex",
      "align-items": "center",
      "justify-content": "center",
      position: "relative",
      flex: "none",
      width: "30px",
      "min-width": "30px",
      padding: "0",
    });
    expectDecls(".pdf-tool-btn:disabled", { opacity: "0.45" });
    expectDecls(main(".pdf-tool-btn"), {
      "border-radius": "var(--ui-radius-sm)",
      color: "var(--muted)",
    });
    expectDecls(main(".pdf-icon-btn"), {
      "border-radius": "var(--ui-radius-sm)",
      color: "var(--muted)",
    });
    expectDecls(main(".pdf-tool-btn:hover"), {
      background: "var(--surface-hover)",
      color: "var(--ink)",
    });
    expectDecls(main(".pdf-overlay .pdf-tool-btn.is-active"), {
      "border-color": "var(--line-soft)",
      background: "var(--surface-hover)",
      color: "var(--blue)",
    });
  });

  it("页码状态、缩放胶囊与缩放按钮", () => {
    expectDecls(".pdf-page-status", {
      display: "inline-flex",
      flex: "none",
      "align-items": "center",
      gap: "2px",
      padding: "0 2px",
      border: "0",
      "border-radius": "6px",
      background: "transparent",
      color: "var(--pdf-muted)",
      "font-size": "12.5px",
      "line-height": "1.5",
      "font-variant-numeric": "tabular-nums",
      "white-space": "nowrap",
    });
    expectDecls(".pdf-zoom-dock", {
      position: "absolute",
      left: "14px",
      bottom: "26px",
      "z-index": "12",
      display: "inline-flex",
      "align-items": "center",
      gap: "2px",
      padding: "3px",
      border: "1px solid var(--pdf-line-soft)",
      "border-radius": "999px",
      background: "var(--pdf-panel-bg)",
      opacity: "0.45",
    });
    expectDecls(".pdf-zoom-dock:hover", { opacity: "1" });
    expectDecls(".pdf-zoom-dock:focus-within", { opacity: "1" });
    expectDecls(".pdf-zoom-dock-btn", {
      display: "inline-flex",
      "align-items": "center",
      "justify-content": "center",
      height: "28px",
      width: "28px",
      padding: "0",
      border: "0",
      "border-radius": "50%",
      background: "transparent",
      color: "var(--pdf-body)",
      cursor: "pointer",
    });
    expectDecls(".pdf-zoom-dock-level", {
      height: "28px",
      "min-width": "42px",
      padding: "0 4px",
      border: "0",
      "border-radius": "999px",
      background: "transparent",
      color: "var(--pdf-ink)",
      "font-size": "12px",
      "font-weight": "500",
      "text-align": "center",
    });
    expectDeclsInMedia("prefers-reduced-motion: reduce", ".pdf-zoom-dock", {
      transition: "none",
    });
  });

  it("选区菜单、色板触发器/弹层/色块与分隔线", () => {
    expectDecls(".pdf-selection-menu", {
      display: "flex",
      "flex-wrap": "wrap",
      "align-items": "center",
      gap: "3px 4px",
      "max-width": "calc(100vw - 16px)",
      padding: "5px 6px",
      color: "var(--pdf-ink)",
      "pointer-events": "auto",
      "user-select": "none",
    });
    expectDecls(main(".pdf-selection-menu"), {
      border: "1px solid var(--line-soft)",
      "border-radius": "var(--ui-radius-lg)",
      background: "var(--paper)",
      "box-shadow": "none",
    });
    expectDecls(".pdf-color-picker", {
      position: "relative",
      display: "inline-flex",
      "align-items": "center",
    });
    expectDecls(".pdf-color-trigger", {
      display: "inline-flex",
      "align-items": "center",
      "justify-content": "center",
      flex: "none",
      width: "28px",
      height: "26px",
      padding: "0",
      border: "1px solid transparent",
      "border-radius": "4px",
      background: "transparent",
      cursor: "pointer",
    });
    expectDecls(".pdf-selection-btn", {
      display: "inline-flex",
      "align-items": "center",
      "justify-content": "center",
      width: "28px",
      height: "26px",
      padding: "0",
      border: "1px solid transparent",
      "border-radius": "4px",
      background: "transparent",
      color: "var(--pdf-ink)",
      "line-height": "1",
    });
    expectDecls(".pdf-selection-btn.is-note", { color: "var(--pdf-accent)" });
    expectDecls(".pdf-color-dot", {
      width: "16px",
      height: "16px",
      flex: "none",
      border: "1.5px solid var(--pdf-swatch-border)",
      "border-radius": "50%",
    });
    expectDecls(".pdf-color-swatch", {
      width: "16px",
      height: "16px",
      flex: "none",
      border: "1.5px solid var(--pdf-swatch-border)",
      "border-radius": "50%",
      appearance: "none",
      padding: "0",
      cursor: "pointer",
    });
    expectDecls(".pdf-color-swatch.is-active", {
      "border-color": "transparent",
      outline: "2px solid var(--pdf-accent)",
      "outline-offset": "1px",
    });
    expectDecls(".pdf-color-popover", {
      position: "absolute",
      left: "0",
      bottom: "100%",
      "z-index": "12",
      "padding-bottom": "6px",
    });
    expectDecls(".pdf-color-popover.is-below", {
      top: "100%",
      bottom: "auto",
      "padding-top": "6px",
      "padding-bottom": "0",
    });
    expectDecls(".pdf-color-swatches", {
      display: "inline-flex",
      "align-items": "center",
      gap: "4px",
      padding: "5px 6px",
      border: "1px solid var(--pdf-line)",
      "border-radius": "7px",
      background: "var(--pdf-toolbar-bg)",
    });
    expectDecls(".pdf-selection-divider", {
      display: "inline-block",
      width: "1px",
      height: "18px",
      margin: "0 1px",
      background: "var(--pdf-line)",
    });
  });
});

describe("PDF 备注面板", () => {
  it("桌面端备注面板宽度 320px、默认隐藏、打开显示", () => {
    expectDecls(".pdf-notes-panel", {
      display: "none",
      flex: "0 0 320px",
      "flex-direction": "column",
      "min-height": "0",
    });
    expectDecls(".pdf-notes-panel.is-open", { display: "flex" });
    expectDecls(main(".pdf-notes-panel"), {
      "border-width": "0 0 0 1px",
      "border-color": "var(--line-soft)",
      "border-radius": "0",
      background: "var(--paper)",
    });
    expectDecls(".pdf-notes-head", {
      display: "flex",
      "align-items": "center",
      "justify-content": "space-between",
      gap: "8px",
      "border-bottom": "1px solid var(--pdf-line)",
      padding: "10px 12px",
      "font-size": "13.5px",
    });
    expectDecls(main(".pdf-notes-head"), {
      color: "var(--ink)",
      "font-weight": "500",
    });
    expectDecls(".pdf-notes-count", {
      display: "inline-block",
      "min-width": "18px",
      padding: "0 5px",
      "border-radius": "9px",
      background: "var(--pdf-accent-soft)",
      color: "var(--pdf-accent)",
      "font-size": "11px",
      "line-height": "1.6",
      "text-align": "center",
    });
    expectDecls(".pdf-notes-close", {
      width: "28px",
      "min-width": "28px",
      height: "28px",
      "min-height": "28px",
      border: "0",
      background: "transparent",
    });
    expectDecls(".pdf-notes-close .icon-svg", { width: "15px", height: "15px" });
    expectDecls(".pdf-notes-body", {
      flex: "1",
      "min-height": "0",
      overflow: "auto",
      "scrollbar-width": "none",
      padding: "10px",
    });
    expectDecls(".pdf-notes-body::-webkit-scrollbar", { display: "none" });
    expectDecls(".pdf-notes-empty", {
      padding: "18px 8px",
      "font-size": "13px",
      "line-height": "1.65",
      "text-align": "center",
    });
    expectDecls(main(".pdf-notes-empty"), { color: "var(--muted)" });
    expectDecls(".pdf-notes-list", {
      display: "flex",
      "flex-direction": "column",
      gap: "8px",
      margin: "0",
      padding: "0",
      "list-style": "none",
    });
  });

  it("备注卡片、引文、输入与编辑/删除/状态", () => {
    expectDecls(".pdf-note-card", {
      display: "flex",
      "flex-direction": "column",
      gap: "6px",
      padding: "8px",
    });
    expectDecls(main(".pdf-note-card"), {
      border: "1px solid var(--line-soft)",
      "border-radius": "var(--ui-radius-md)",
      background: "var(--paper)",
      "box-shadow": "none",
    });
    expectDecls(".pdf-note-card-head", {
      display: "flex",
      "align-items": "center",
      "justify-content": "space-between",
      gap: "8px",
      width: "100%",
      padding: "0",
      border: "0",
      background: "transparent",
      color: "var(--pdf-ink)",
      "text-align": "left",
    });
    expectDecls(".pdf-note-page", { "font-size": "12px", "font-weight": "650" });
    expectDecls(".pdf-note-kind", { display: "inline-flex", "align-items": "center", "font-size": "11px" });
    expectDecls(main(".pdf-note-kind"), { color: "var(--muted)" });
    expectDecls(".pdf-note-quote", {
      display: "-webkit-box",
      margin: "0",
      padding: "6px 8px",
      border: "0",
      "border-radius": "4px",
      background: "var(--pdf-quote-bg)",
      color: "var(--pdf-body)",
      "font-size": "12.5px",
      "line-height": "1.55",
      overflow: "hidden",
      "word-break": "break-word",
      "-webkit-box-orient": "vertical",
      "-webkit-line-clamp": "3",
    });
    expectDecls(".pdf-note-input", {
      width: "100%",
      "min-height": "64px",
      font: "inherit",
      "line-height": "1.5",
      resize: "vertical",
    });
    expectDecls(main(".pdf-note-input"), {
      height: "34px",
      padding: "0 10px",
      border: "1px solid var(--line-soft)",
      "border-radius": "var(--ui-radius-sm)",
      background: "var(--surface-subtle)",
      color: "var(--ink)",
      "font-size": "12.5px",
    });
    expectDecls(".pdf-note-input::placeholder", { color: "var(--pdf-muted)" });
    expectDecls(".pdf-note-foot", {
      display: "flex",
      "align-items": "center",
      "justify-content": "space-between",
      gap: "8px",
      "min-height": "22px",
    });
    expectDecls(".pdf-note-actions", {
      display: "flex",
      "align-items": "center",
      "justify-content": "flex-end",
      gap: "2px",
      "margin-left": "auto",
    });
    expectDecls(".pdf-note-edit", {
      width: "26px",
      "min-width": "26px",
      height: "24px",
      "min-height": "24px",
      border: "0",
      background: "transparent",
    });
    expectDecls(".pdf-note-delete", {
      width: "26px",
      "min-width": "26px",
      height: "24px",
      "min-height": "24px",
      border: "0",
      background: "transparent",
    });
    expectDecls(".pdf-note-edit .icon-svg", { width: "14px", height: "14px" });
    expectDecls(".pdf-note-delete .icon-svg", { width: "14px", height: "14px" });
    expectDecls(".pdf-note-status", {
      color: "var(--pdf-muted)",
      "font-size": "11.5px",
    });
    expectDecls(".pdf-note-status.is-error", { color: "var(--pdf-danger)" });
    expectDecls(main(".pdf-overlay .pdf-note-edit:hover:not(:disabled)"), {
      background: "var(--pdf-hover)",
      color: "var(--pdf-ink)",
    });
    expectDecls(main(".pdf-overlay .pdf-note-delete"), { color: "var(--pdf-danger)" });
    expectDecls(main(".pdf-overlay .pdf-note-delete:hover:not(:disabled)"), {
      background: "var(--red-soft)",
      color: "var(--pdf-danger)",
    });
  });

  it("窄屏（≤900px）备注面板变为抽屉，reduced-motion 关闭过渡", () => {
    const m900 = "max-width: 900px";
    expectDeclsInMedia(m900, ".pdf-notes-panel", {
      position: "absolute",
      top: "0",
      right: "0",
      bottom: "0",
      "z-index": "20",
      display: "flex",
      width: "min(330px, 88vw)",
      flex: "none",
      transform: "translateX(105%)",
      transition: "transform 0.18s ease",
    });
    expectDeclsInMedia(m900, ".pdf-notes-panel.is-open", {
      transform: "translateX(0)",
    });
    expectDeclsInMedia("prefers-reduced-motion: reduce", ".pdf-notes-panel", {
      transition: "none",
    });
  });
});

describe("PDF 元信息弹窗与缩略图侧栏", () => {
  it("元信息遮罩与居中对话框", () => {
    expectDecls(".pdf-metadata-backdrop", {
      position: "absolute",
      inset: "0",
      "z-index": "40",
      background: "rgb(0 0 0 / 0.2)",
    });
    expectDecls(':root[data-theme="dark"] .pdf-metadata-backdrop', {
      background: "rgb(0 0 0 / 0.45)",
    });
    expectDecls(".pdf-metadata-dialog", {
      position: "absolute",
      top: "50%",
      left: "50%",
      "z-index": "41",
      display: "flex",
      "flex-direction": "column",
      width: "min(460px, calc(100% - 32px))",
      "max-height": "min(620px, calc(100% - 40px))",
      border: "1px solid var(--pdf-line)",
      "border-radius": "10px",
      background: "var(--pdf-panel-bg)",
      color: "var(--pdf-ink)",
      transform: "translate(-50%, -50%)",
    });
    expectDecls(".pdf-metadata-head", {
      display: "flex",
      "align-items": "center",
      "justify-content": "space-between",
      gap: "12px",
      padding: "12px 14px 10px 16px",
      "border-bottom": "1px solid var(--pdf-line-soft)",
    });
    expectDecls(".pdf-metadata-head strong", {
      "font-size": "14px",
      "font-weight": "600",
      "line-height": "1.4",
    });
    expectDecls(".pdf-metadata-close", {
      width: "28px",
      "min-width": "28px",
      height: "28px",
      "min-height": "28px",
      border: "0",
      background: "transparent",
    });
    expectDecls(".pdf-metadata-body", {
      padding: "12px 16px 16px",
      overflow: "auto",
    });
    expectDecls(".pdf-metadata-empty", {
      margin: "0 0 12px",
      color: "var(--pdf-muted)",
      "font-size": "12.5px",
      "line-height": "1.55",
    });
    expectDecls(".pdf-metadata-list", {
      display: "flex",
      "flex-direction": "column",
      gap: "10px",
      margin: "0",
    });
    expectDecls(".pdf-metadata-row", {
      display: "grid",
      "grid-template-columns": "92px minmax(0, 1fr)",
      gap: "12px",
      "align-items": "start",
    });
    expectDecls(".pdf-metadata-row dt", {
      color: "var(--pdf-muted)",
      "font-size": "12px",
      "line-height": "1.55",
    });
    expectDecls(".pdf-metadata-row dd", {
      margin: "0",
      color: "var(--pdf-body)",
      "font-size": "12.5px",
      "line-height": "1.55",
      "overflow-wrap": "anywhere",
      "white-space": "pre-wrap",
    });
  });

  it("左侧缩略图面板、列表与拖拽调宽条", () => {
    expectDecls(".pdf-thumbnails-panel", {
      display: "flex",
      flex: "0 0 auto",
      "flex-direction": "column",
      "min-width": "0",
      "min-height": "0",
      "max-width": "65%",
      "user-select": "none",
    });
    expectDecls(main(".pdf-thumbnails-panel"), {
      "border-width": "0 1px 0 0",
      "border-radius": "0",
      background: "var(--surface-subtle)",
    });
    expectDecls(".pdf-thumbnails-head", {
      display: "flex",
      "align-items": "center",
      "justify-content": "space-between",
      gap: "8px",
      "border-bottom": "1px solid var(--pdf-line)",
      padding: "9px 12px",
      "font-size": "11px",
    });
    expectDecls(main(".pdf-thumbnails-head"), {
      color: "var(--muted)",
      "font-weight": "500",
      "letter-spacing": "0.06em",
    });
    expectDecls(".pdf-thumbnails-list", {
      display: "flex",
      flex: "1",
      "flex-direction": "column",
      "align-items": "stretch",
      gap: "8px",
      "min-height": "0",
      padding: "10px 10px 14px",
      "overflow-y": "auto",
      "overscroll-behavior": "contain",
      "scrollbar-width": "thin",
      "scrollbar-color": "transparent transparent",
    });
    expectDecls(".pdf-thumbnails-list:hover", {
      "scrollbar-color": "var(--scrollbar-thumb) transparent",
    });
    expectDecls(".pdf-thumbnails-list::-webkit-scrollbar", { width: "6px" });
    expectDecls(".pdf-thumbnails-list::-webkit-scrollbar-thumb", { background: "transparent" });
    expectDecls(".pdf-thumbnails-list:hover::-webkit-scrollbar-thumb", {
      background: "var(--scrollbar-thumb)",
    });
    expectDecls(".pdf-thumbnail-item", {
      display: "flex",
      flex: "none",
      "flex-direction": "column",
      "align-items": "center",
      gap: "5px",
      width: "100%",
      padding: "4px",
      border: "0",
      background: "transparent",
      color: "var(--pdf-muted)",
      cursor: "pointer",
    });
    expectDecls(main(".pdf-thumbnail-item"), { "border-radius": "4px" });
    expectDecls(main(".pdf-thumbnail-item.is-active"), {
      border: "0",
      background: "transparent",
      color: "var(--pdf-muted)",
    });
    expectDecls(main(".pdf-thumbnail-item.is-active .pdf-thumbnail-frame"), {
      outline: "2px solid var(--pdf-accent)",
      "outline-offset": "2px",
    });
    expectDecls(".pdf-thumbnail-frame", {
      display: "block",
      width: "100%",
      padding: "0",
      overflow: "hidden",
      border: "0",
      background: "transparent",
      "line-height": "0",
    });
    expectDecls(main(".pdf-thumbnail-frame"), { "border-radius": "4px" });
    expectDecls(".pdf-thumbnails-resizer", {
      position: "relative",
      flex: "0 0 7px",
      width: "7px",
      "min-height": "0",
      "margin-left": "-1px",
      background: "transparent",
      cursor: "col-resize",
      "touch-action": "none",
      "z-index": "3",
    });
    expectDecls(".pdf-thumbnails-reveal", {
      display: "flex",
      flex: "0 0 11px",
      "align-items": "center",
      "justify-content": "center",
      width: "11px",
      padding: "0",
      border: "0",
      "border-right": "1px solid var(--pdf-line)",
      background: "var(--pdf-panel-bg)",
      cursor: "col-resize",
      "touch-action": "none",
      "z-index": "3",
    });
    for (const selector of [
      ".pdf-thumbnails-panel",
      ".pdf-thumbnails-resizer",
      ".pdf-thumbnails-reveal",
    ]) {
      expectDeclsInMedia("max-width: 720px", selector, {
        display: "none !important",
      });
    }
  });

  it("页码输入胶囊与缩略图拖拽全局状态", () => {
    expectDecls(".pdf-page-input", {
      width: "3.2em",
      "min-width": "3.2em",
      height: "26px",
      padding: "0 4px",
      border: "0",
      "border-radius": "5px",
      background: "transparent",
      color: "var(--pdf-ink)",
      "font-size": "12.5px",
      "line-height": "1.4",
      "font-variant-numeric": "tabular-nums",
      "text-align": "center",
      outline: "none",
      "box-sizing": "border-box",
    });
    expectDecls(".pdf-page-input:hover:not(:disabled)", { background: "var(--pdf-hover)" });
    expectDecls(".pdf-page-input:focus-visible", {
      outline: "1px solid var(--pdf-accent)",
      "outline-offset": "1px",
    });
    expectDecls(".pdf-page-input:disabled", { opacity: "0.7" });
    expectDecls(".pdf-page-total", { "white-space": "nowrap" });
    expectDecls("html.pdf-thumbnail-resizing", {
      cursor: "col-resize !important",
      "user-select": "none !important",
    });
  });
});

describe("PDF 独立窗口、沉浸模式与窄屏媒体查询", () => {
  it("独立窗口/沉浸模式调整覆盖层与标题栏", () => {
    expectDecls("html.pdf-window-mode body", { "min-width": "0" });
    expectDecls("html.pdf-window-mode #app", { overflow: "hidden" });
    expectDecls("html .pdf-overlay.is-standalone", {
      inset: "var(--desktop-titlebar-height) 0 0 0",
    });
    expectDecls("html.pdf-immersive .pdf-overlay", { inset: "0" });
    expectDecls("html.pdf-immersive .desktop-titlebar", { visibility: "hidden" });
    expectDecls("html.pdf-immersive #sticky-bar", { visibility: "hidden" });
    expectDecls("html.pdf-window-mode.pdf-immersive .desktop-titlebar", {
      "z-index": "70",
      visibility: "visible",
      opacity: "0",
      "pointer-events": "none",
      transform: "translateY(-100%)",
    });
    expectDecls("html.pdf-window-mode.pdf-immersive.pdf-titlebar-visible .desktop-titlebar", {
      opacity: "1",
      "pointer-events": "auto",
      transform: "none",
    });
    expectDecls(".pdf-overlay.is-immersive .pdf-overlay-bar", {
      position: "absolute",
      top: "0",
      right: "0",
      left: "0",
      "z-index": "30",
      transition: "opacity 0.18s ease, transform 0.18s ease",
    });
    expectDecls(".pdf-overlay.is-immersive.is-toolbar-hidden .pdf-overlay-bar", {
      opacity: "0",
      "pointer-events": "none",
      transform: "translateY(-100%)",
    });
    expectDecls(".pdf-overlay.is-immersive .pdf-overlay-body", { height: "100%" });
    expectDeclsInMedia(
      "prefers-reduced-motion: reduce",
      ".pdf-overlay.is-immersive .pdf-overlay-bar",
      { transition: "none" },
    );
  });

  it("独立窗口标题栏中的 PDF 控件集群", () => {
    expectDecls("html .desktop-titlebar-document", {
      display: "flex",
      "align-items": "center",
      gap: "8px",
      flex: "0 1 auto",
      "min-width": "0",
      "max-width": "min(44vw, 520px)",
      "margin-left": "10px",
      color: "var(--ink)",
    });
    expectDecls("html .desktop-titlebar-document-name", {
      "min-width": "0",
      overflow: "hidden",
      "letter-spacing": "-0.01em",
      "text-overflow": "ellipsis",
      "white-space": "nowrap",
    });
    expectDecls("html .desktop-titlebar-document-status", {
      display: "inline-flex",
      "align-items": "center",
      flex: "none",
    });
    expectDecls("html .desktop-titlebar-document-status:empty", { display: "none" });
    expectDecls("html .desktop-titlebar-document-status .pdf-page-status", {
      padding: "0 2px",
      border: "0",
      "border-radius": "0",
      background: "transparent",
      color: "var(--muted)",
      "font-size": "12px",
      "line-height": "1.55",
    });
    expectDecls("html .desktop-titlebar-pdf-tools", {
      display: "flex",
      "align-items": "center",
      "min-width": "0",
    });
    expectDecls("html .desktop-titlebar-pdf-tools .pdf-titlebar-tools", {
      display: "flex",
      "align-items": "center",
      "min-width": "0",
    });
    expectDecls("html .desktop-titlebar-pdf-tools .pdf-overlay-tools", {
      flex: "none",
      "flex-wrap": "nowrap",
      "justify-content": "flex-end",
      gap: "1px",
      padding: "2px",
      border: "1px solid var(--line-soft)",
      "border-radius": "7px",
      background: "var(--surface-subtle)",
    });
    expectDecls("html .desktop-titlebar-pdf-tools .pdf-tool-btn", {
      height: "24px",
      "min-height": "24px",
      "border-color": "transparent",
      background: "transparent",
    });
    expectDecls("html .desktop-titlebar-pdf-tools .pdf-tool-btn.pdf-icon-btn", {
      width: "28px",
      "min-width": "28px",
    });
  });

  it("≤700px 窄屏工具栏折行与按钮尺寸", () => {
    const m700 = "max-width: 700px";
    expectDeclsInMedia(m700, ".pdf-overlay-bar", { gap: "5px 8px" });
    expectDeclsInMedia(m700, ".pdf-overlay-heading", { flex: "1 1 100%" });
    expectDeclsInMedia(m700, ".pdf-overlay-name", {
      "max-width": "calc(100vw - 148px)",
    });
    expectDeclsInMedia(m700, ".pdf-overlay-tools", {
      flex: "1 1 100%",
      "justify-content": "flex-start",
      gap: "4px 5px",
    });
    expectDeclsInMedia(m700, ".pdf-tool-btn", {
      "min-height": "27px",
      "font-size": "12px",
    });
    expectDeclsInMedia(m700, ".pdf-tool-btn.pdf-icon-btn", {
      width: "28px",
      "min-width": "28px",
      padding: "0",
    });
    expectDeclsInMedia(m700, ".pdf-selection-btn", {
      width: "26px",
      height: "26px",
    });
  });
});
