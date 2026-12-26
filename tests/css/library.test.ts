import { describe, expect, it } from "vitest";
import {
  expectCascadeWinner,
  expectDecls,
  expectDeclsInMedia,
  mainSelector as main,
} from "./helpers";

describe("Library 视图与三栏布局", () => {
  it("Library 主区域占满内容宽度并隐藏页面滚动", () => {
    expectDecls("html #app > main.page-width:has(#library-view)", {
      width: "calc(100vw - var(--desktop-sidebar-width))",
      margin: "0 0 0 var(--desktop-sidebar-width)",
      "padding-top": "0",
      "padding-bottom": "0",
    });
    expectDecls(main(".library-view"), {
      width: "100%",
      height: "calc(100dvh - var(--desktop-titlebar-height, 40px))",
      overflow: "hidden",
      background: "var(--bg)",
    });
    expectDecls(main(".library-layout"), {
      "--library-sidebar-width": "214px",
      "--library-details-width": "336px",
      position: "relative",
      display: "grid",
      "grid-template-columns": "var(--library-sidebar-width) minmax(0, 1fr)",
      height: "100%",
      "min-height": "0",
      overflow: "hidden",
    });
    expectDecls(main(".library-layout.has-details"), {
      "grid-template-columns": "var(--library-sidebar-width) minmax(0, 1fr) var(--library-details-width)",
    });
    expectDecls(main(".library-layout.is-sidebar-hidden"), {
      "grid-template-columns": "0 minmax(0, 1fr)",
    });
    expectDecls(main(".library-layout.is-sidebar-hidden.has-details"), {
      "grid-template-columns": "0 minmax(0, 1fr) var(--library-details-width)",
    });
    expectDecls(main(".library-sidebar"), {
      "grid-column": "1",
      "grid-row": "1",
    });
    expectDecls(main(".library-main"), {
      "grid-column": "2",
      "grid-row": "1",
    });
    expectDecls(main(".library-details"), {
      "grid-column": "3",
      "grid-row": "1",
    });
    expectDecls(main(".library-sidebar-resizer"), {
      position: "absolute",
      top: "0",
      bottom: "0",
      left: "var(--library-sidebar-width)",
      "z-index": "5",
      width: "7px",
      "margin-left": "-3px",
      cursor: "col-resize",
      "touch-action": "none",
    });
    expectDecls(main(".library-sidebar-resizer::after"), {
      position: "absolute",
      top: "50%",
      left: "3px",
      width: "1px",
      height: "38px",
      "border-radius": "1px",
      background: "var(--line-strong)",
      content: '""',
      transform: "translateY(-50%)",
    });
    expectDecls(main(".library-sidebar-resizer:hover::after"), {
      height: "56px",
      background: "var(--accent)",
    });
    expectDecls(main(".library-sidebar-reveal"), {
      position: "fixed",
      top: "var(--desktop-titlebar-height, 40px)",
      bottom: "0",
      left: "calc(var(--desktop-sidebar-width) - 4px)",
      "z-index": "31",
      width: "8px",
      padding: "0",
      border: "0",
      outline: "none",
      background: "transparent",
      cursor: "col-resize",
      "touch-action": "none",
    });
    expectDecls(main(".library-sidebar-reveal::after"), {
      position: "absolute",
      top: "0",
      bottom: "0",
      left: "3px",
      width: "1px",
      background: "var(--line-soft)",
      content: '""',
      "pointer-events": "none",
    });
    expectDecls(main(".library-sidebar-reveal:hover::after"), {
      left: "2px",
      width: "2px",
      background: "var(--accent)",
      "box-shadow": "0 0 8px color-mix(in srgb, var(--accent) 55%, transparent)",
    });
    expectDecls("html.library-sidebar-resizing", {
      cursor: "col-resize !important",
      "user-select": "none !important",
    });
    expectDecls(main(".library-details-resizer"), {
      position: "absolute",
      top: "0",
      bottom: "0",
      right: "calc(var(--library-details-width) - 4px)",
      "z-index": "5",
      width: "7px",
      cursor: "col-resize",
      "touch-action": "none",
    });
    expectDecls(main(".library-details-resizer::after"), {
      position: "absolute",
      top: "50%",
      left: "3px",
      width: "1px",
      height: "38px",
      "border-radius": "1px",
      background: "var(--line-strong)",
      content: '""',
      transform: "translateY(-50%)",
    });
    expectDecls(main(".library-details-resizer:hover::after"), {
      height: "56px",
      background: "var(--accent)",
    });
    expectDecls("html.library-details-resizing", {
      cursor: "col-resize !important",
      "user-select": "none !important",
    });
  });

  it("侧栏/主列/详情列均为满高 flex 列且背景为 paper", () => {
    for (const selector of [".library-sidebar", ".library-main", ".library-details"]) {
      expectDecls(main(selector), {
        display: "flex",
        "flex-direction": "column",
        "min-width": "0",
        "min-height": "0",
        height: "100%",
        background: "var(--paper)",
      });
    }
    expectDecls(main(".library-sidebar"), {
      gap: "6px",
      padding: "10px 8px",
      "border-right": "1px solid var(--line)",
      "overflow-y": "auto",
    });
    expectDecls(main(".library-details"), {
      "border-left": "1px solid var(--line)",
    });
  });

  it("Library 响应式断点 1180/1024 调整三栏宽度", () => {
    const m1180 = "max-width: 1180px";
    expectDeclsInMedia(m1180, main(".library-layout"), {
      "--library-sidebar-width": "196px",
      "--library-details-width": "300px",
    });
    const m1024 = "max-width: 1024px";
    expectDeclsInMedia(m1024, main(".library-layout"), {
      "--library-sidebar-width": "184px",
      "--library-details-width": "280px",
    });
    expectDeclsInMedia(m1024, main(".library-head-actions"), {
      "flex-basis": "100%",
      "justify-content": "flex-start",
    });
  });

  it("推荐/论文池视图切换与 library 内 view-head 间距", () => {
    expectDecls(main(".view-head > .recommend-view-switch"), {
      display: "inline-flex",
      flex: "none",
      "flex-direction": "row",
      "align-items": "center",
      gap: "2px",
      padding: "3px",
      border: "1px solid var(--line)",
      "border-radius": "var(--ui-radius-md)",
      background: "var(--surface-subtle)",
    });
    expectDecls(main(".recommend-view-btn"), {
      display: "inline-flex",
      "align-items": "center",
      "justify-content": "center",
      height: "30px",
      padding: "0 14px",
      border: "0",
      "border-radius": "7px",
      background: "transparent",
      color: "var(--muted)",
      "font-size": "13px",
      "font-weight": "500",
      "line-height": "1.4",
      "white-space": "nowrap",
      cursor: "pointer",
    });
    expectDecls(main(".recommend-view-btn.is-active"), {
      background: "var(--paper)",
      color: "var(--ink)",
      "font-weight": "600",
    });
    expectDecls(main(".recommend-subtitle"), {
      margin: "4px 0 0",
      color: "var(--muted)",
      "font-size": "12.5px",
      "line-height": "1.6",
    });
    expectDecls(main(".recommend-view-body"), { "min-width": "0" });
    expectDecls(main(".recommend-view-body .view-head"), { "margin-bottom": "12px" });
  });
});

describe("Library 侧栏分组/标签与菜单", () => {
  it("侧栏头部、标题与 item 基础尺寸", () => {
    expectDecls(main(".library-sidebar-head"), {
      display: "flex",
      "align-items": "center",
      "justify-content": "space-between",
      gap: "8px",
      padding: "2px 6px 6px",
    });
    expectDecls(main(".library-sidebar-title"), {
      color: "var(--ink)",
      "font-size": "14px",
      "font-weight": "650",
      "letter-spacing": "0.01em",
    });
    expectDecls(main(".library-sidebar-item"), {
      display: "flex",
      flex: "1 1 auto",
      "align-items": "center",
      gap: "8px",
      width: "100%",
      "min-width": "0",
      height: "32px",
      padding: "0 8px",
      border: "0",
      "border-radius": "7px",
      background: "transparent",
      color: "var(--body)",
      "font-size": "12.5px",
      "font-weight": "500",
      "line-height": "1.4",
      "text-align": "left",
    });
    expectDecls(main(".library-sidebar > .library-sidebar-item"), { flex: "none" });
    expectDecls(main(".library-sidebar-item.is-active"), {
      background: "var(--accent-soft)",
      color: "var(--ink)",
      "font-weight": "600",
    });
    expectDecls(main(".library-sidebar-item .icon-svg"), {
      flex: "none",
      width: "15px",
      height: "15px",
      color: "var(--muted)",
    });
    expectDecls(main(".library-sidebar-item.is-active .icon-svg"), { color: "var(--ink)" });
    expectDecls(main(".library-sidebar-item-label"), {
      "min-width": "0",
      overflow: "hidden",
      "text-overflow": "ellipsis",
      "white-space": "nowrap",
    });
    expectDecls(main(".library-sidebar-item-count"), {
      flex: "none",
      color: "var(--muted)",
      "font-size": "11px",
      "font-weight": "400",
      "font-variant-numeric": "tabular-nums",
    });
    expectDecls(main(".library-tag-hash"), {
      flex: "none",
      width: "15px",
      color: "var(--faint)",
      "font-size": "13px",
      "font-weight": "600",
      "text-align": "center",
    });
  });

  it("侧栏分组区块与行操作 hover 显隐", () => {
    expectDecls(main(".library-sidebar-section"), {
      display: "flex",
      "flex-direction": "column",
      gap: "4px",
      "padding-top": "7px",
      "border-top": "1px solid var(--line-soft)",
    });
    expectDecls(main(".library-sidebar-section-head"), {
      display: "flex",
      "align-items": "center",
      "justify-content": "space-between",
      gap: "6px",
      padding: "2px 0 2px 6px",
    });
    expectDecls(main(".library-sidebar-section-head > .icon-btn"), {
      flex: "none",
      width: "24px",
      height: "24px",
      "margin-right": "1px",
      opacity: "0",
      "pointer-events": "none",
    });
    expectDecls(main(".library-sidebar-section:hover .library-sidebar-section-head > .icon-btn"), {
      opacity: "1",
      "pointer-events": "auto",
    });
    expectDecls(main(".library-sidebar-list"), {
      display: "flex",
      "flex-direction": "column",
      gap: "2px",
    });
    expectDecls(main(".library-sidebar-row"), {
      position: "relative",
      display: "flex",
      "align-items": "center",
      "min-width": "0",
      "border-radius": "7px",
    });
    expectDecls(main(".library-sidebar-row-actions"), {
      position: "absolute",
      top: "4px",
      right: "4px",
      display: "flex",
      gap: "1px",
      "padding-left": "4px",
      "border-radius": "6px",
      background: "var(--paper)",
      opacity: "0",
      "pointer-events": "none",
    });
    expectDecls(main(".library-sidebar-row:hover .library-sidebar-row-actions"), {
      opacity: "1",
      "pointer-events": "auto",
    });
    expectDecls(main(".library-sidebar-row:focus-within .library-sidebar-row-actions"), {
      opacity: "1",
      "pointer-events": "auto",
    });
    expectDecls(main(".library-sidebar-row-actions .icon-btn"), {
      width: "24px",
      height: "24px",
      "border-radius": "6px",
    });
    expectDecls(main(".library-inline-form .icon-btn"), {
      width: "24px",
      height: "24px",
      "border-radius": "6px",
    });
  });

  it("分组图标选择弹窗与紧凑彩色图标网格", () => {
    expectDecls(main(".collection-icon-grid"), {
      "--collection-icon-color": "var(--blue)",
      display: "grid",
      "grid-template-columns": "repeat(5, minmax(0, 1fr))",
      gap: "6px",
      padding: "0",
    });
    expectDecls(main(".collection-icon-option"), {
      position: "relative",
      display: "flex",
      "align-items": "center",
      "justify-content": "center",
      width: "100%",
      height: "38px",
      padding: "0",
      border: "1px solid var(--line)",
      "border-radius": "8px",
      background: "var(--paper)",
      color: "var(--muted)",
    });
    expectDecls(main(".collection-icon-option:hover"), {
      "border-color": "var(--collection-icon-color)",
      background: "var(--surface-hover)",
    });
    expectDecls(main(".collection-icon-option.is-selected"), {
      "border-color": "var(--collection-icon-color)",
      background: "var(--surface-subtle)",
      "box-shadow": "inset 0 0 0 1px var(--collection-icon-color)",
    });
    expectDecls(main(".collection-icon-option .icon-svg"), {
      width: "16px",
      height: "16px",
      color: "var(--collection-icon-color)",
    });
    expectDecls(main(".collection-icon-option .collection-icon-check"), {
      position: "absolute",
      right: "3px",
      bottom: "3px",
      width: "10px",
      height: "10px",
      padding: "0",
    });
  });

  it("内联新建表单、右键菜单项与危险操作", () => {
    expectDecls(main(".library-inline-form"), {
      display: "flex",
      flex: "1 1 auto",
      "align-items": "center",
      gap: "2px",
      "min-width": "0",
      padding: "2px",
    });
    expectDecls(main(".library-inline-form input"), {
      flex: "1 1 auto",
      "min-width": "0",
      height: "29px",
      padding: "0 8px",
      "border-radius": "7px",
      "font-size": "12.5px",
    });
    expectDecls(main(".library-row-menu-item"), {
      display: "flex",
      flex: "none",
      "align-items": "center",
      gap: "7px",
      width: "100%",
      "min-height": "29px",
      padding: "0 8px",
      border: "0",
      "border-radius": "5px",
      background: "transparent",
      color: "var(--body)",
      "font-size": "12px",
      "text-align": "left",
      "white-space": "nowrap",
    });
    expectDecls(main(".library-row-menu-item:hover"), {
      background: "var(--surface-hover)",
      color: "var(--ink)",
    });
    expectDecls(main(".library-row-menu-item .icon-svg"), {
      flex: "none",
      width: "14px",
      height: "14px",
      color: "var(--muted)",
    });
    expectDecls(main(".library-sidebar-empty"), {
      margin: "2px 6px 4px",
      color: "var(--faint)",
      "font-size": "11.5px",
      "line-height": "1.5",
    });
  });
});

describe("Library 主区域头部、工具栏与表格", () => {
  it("主区域头部、统计与加号菜单", () => {
    expectDecls(main(".library-main-head"), {
      display: "flex",
      "align-items": "center",
      "justify-content": "space-between",
      "flex-wrap": "wrap",
      gap: "8px 16px",
      flex: "none",
      padding: "10px 16px 8px",
    });
    expectDecls(main(".library-heading-block"), {
      display: "flex",
      "align-items": "baseline",
      "flex-wrap": "wrap",
      gap: "4px 10px",
      "min-width": "0",
    });
    expectDecls(main(".library-heading-tag"), {
      "margin-left": "3px",
      color: "var(--blue)",
      "font-weight": "600",
    });
    expectDecls(main(".library-main-head .section-title"), {
      margin: "0",
      "font-size": "19px",
      "line-height": "1.3",
    });
    expectDecls(main(".library-head-actions"), {
      display: "flex",
      flex: "1 1 320px",
      "align-items": "center",
      "justify-content": "flex-end",
      "flex-wrap": "wrap",
      gap: "6px",
      "min-width": "0",
    });
    expectDecls(main(".library-add-wrap"), { position: "relative", flex: "none" });
    expectDecls(main(".library-add-btn"), {
      width: "32px",
      height: "32px",
      border: "1px solid var(--line)",
      "border-radius": "8px",
      background: "var(--paper)",
      color: "var(--ink)",
    });
    expectDecls(main(".library-add-btn:hover:not(:disabled)"), {
      "border-color": "var(--line-strong)",
      background: "var(--surface-hover)",
    });
    expectDecls(main(".library-add-popover"), {
      position: "absolute",
      top: "calc(100% + 6px)",
      right: "0",
      "z-index": "26",
      width: "220px",
      padding: "6px",
      border: "1px solid var(--line-strong)",
      "border-radius": "10px",
      background: "var(--paper)",
      "box-shadow": "0 10px 28px rgba(0, 0, 0, 0.14)",
    });
    expectDecls(main(".library-add-popover.is-doi"), { width: "280px" });
    expectDecls(main(".library-add-option"), {
      display: "flex",
      "align-items": "center",
      gap: "8px",
      width: "100%",
      "min-height": "32px",
      padding: "0 8px",
      border: "0",
      "border-radius": "6px",
      background: "transparent",
      color: "var(--body)",
      "font-size": "12.5px",
      "text-align": "left",
      cursor: "pointer",
    });
    expectDecls(main(".library-add-option:hover:not(:disabled)"), {
      background: "var(--surface-hover)",
      color: "var(--ink)",
    });
    expectDecls(main(".library-doi-form"), {
      display: "flex",
      "flex-direction": "column",
      gap: "6px",
    });
    expectDecls(main(".library-doi-field"), {
      display: "flex",
      "align-items": "center",
      gap: "4px",
      height: "32px",
      "padding-right": "4px",
      border: "1px solid var(--input-border)",
      "border-radius": "8px",
      background: "var(--input-bg)",
    });
    expectDecls(main(".library-doi-field:focus-within"), {
      "border-color": "var(--accent)",
      outline: "2px solid var(--focus-ring)",
    });
    expectDecls(main(".library-doi-input"), {
      flex: "1 1 auto",
      "min-width": "0",
      padding: "0 8px",
      border: "0",
      background: "transparent",
      color: "var(--ink)",
      outline: "none",
      "font-size": "12.5px",
    });
    expectDecls(main(".library-doi-submit"), {
      display: "inline-flex",
      flex: "none",
      "align-items": "center",
      "justify-content": "center",
      width: "24px",
      height: "24px",
      padding: "0",
      border: "0",
      "border-radius": "6px",
      background: "var(--surface-subtle)",
      color: "var(--ink)",
    });
    expectDecls(main(".library-doi-submit:hover:not(:disabled)"), {
      background: "var(--surface-hover)",
    });
    expectDecls(main(".library-doi-submit:disabled"), {
      opacity: "0.45",
      cursor: "not-allowed",
    });
    expectDecls(main(".library-doi-status"), {
      margin: "0",
      padding: "0 2px",
      color: "var(--muted)",
      "font-size": "11.5px",
      "line-height": "1.4",
    });
    expectDecls(main(".library-columns-menu-title"), {
      margin: "2px 8px 5px",
      color: "var(--muted)",
      "font-size": "11.5px",
      "font-weight": "600",
    });
    expectDecls(main(".library-column-check"), {
      display: "inline-flex",
      flex: "none",
      "align-items": "center",
      "justify-content": "center",
      width: "14px",
      height: "14px",
      color: "var(--ink)",
    });
  });

  it("搜索框、单行布局与活动筛选", () => {
    expectDecls(main(".library-search-wrap"), {
      position: "relative",
      flex: "1 1 200px",
      "max-width": "360px",
      "min-width": "140px",
    });
    expectDecls(main(".library-search-icon"), {
      position: "absolute",
      top: "50%",
      left: "10px",
      width: "15px",
      height: "15px",
      color: "var(--faint)",
      transform: "translateY(-50%)",
      "pointer-events": "none",
    });
    expectDecls(main("#library-search-input"), {
      width: "100%",
      height: "32px",
      padding: "0 11px 0 32px",
      border: "1px solid var(--input-border)",
      "border-radius": "8px",
      background: "var(--input-bg)",
      color: "var(--ink)",
      outline: "none",
      "font-size": "13px",
    });
    expectDecls(main("#library-search-input:focus"), {
      "border-color": "var(--accent)",
      outline: "2px solid var(--focus-ring)",
    });
    expectDecls(main(".library-active-filters"), {
      display: "flex",
      flex: "none",
      "flex-wrap": "wrap",
      "align-items": "center",
      gap: "4px 10px",
      padding: "0 16px 8px",
      color: "var(--muted)",
      "font-size": "12px",
      "line-height": "1.6",
    });
  });

  it("表格壳层、sticky 表头、排序按钮与列宽拖拽", () => {
    expectDecls(main(".library-table-shell"), {
      display: "flex",
      flex: "1 1 auto",
      "flex-direction": "column",
      "min-height": "0",
      "border-top": "1px solid var(--line)",
      background: "var(--paper)",
    });
    expectDecls(main(".library-table-scroll"), {
      flex: "1 1 auto",
      "min-height": "0",
      overflow: "auto",
    });
    expectDecls(main(".library-table"), {
      width: "100%",
      "border-collapse": "separate",
      "border-spacing": "0",
      "table-layout": "fixed",
      color: "var(--body)",
      "font-size": "12.5px",
    });
    expectDecls(main(".library-th"), {
      position: "sticky",
      top: "0",
      "z-index": "2",
      height: "31px",
      padding: "0 10px",
      "border-bottom": "1px solid var(--line)",
      background: "var(--surface-subtle)",
      color: "var(--muted)",
      "font-size": "11.5px",
      "font-weight": "600",
      "line-height": "1.4",
      "text-align": "left",
      "white-space": "nowrap",
    });
    expectDecls(main(".library-th.is-resizing"), { color: "var(--ink)" });
    expectDecls(main(".library-col-resizer"), {
      position: "absolute",
      top: "0",
      right: "0",
      bottom: "0",
      "z-index": "4",
      width: "8px",
      cursor: "col-resize",
      "touch-action": "none",
      "user-select": "none",
    });
    expectDecls(main(".library-col-resizer::after"), {
      content: '""',
      position: "absolute",
      top: "6px",
      right: "1px",
      bottom: "6px",
      width: "1px",
    });
    expectDecls(main(".library-col-resizer:hover::after"), {
      right: "0",
      width: "2px",
      background: "var(--accent)",
    });
    expectDecls("html.is-col-resizing", {
      cursor: "col-resize !important",
      "user-select": "none !important",
    });
    expectDecls(main(".library-th-label"), {
      display: "block",
      overflow: "hidden",
      "text-overflow": "ellipsis",
    });
    expectDecls(main(".library-sort-btn"), {
      display: "inline-flex",
      "align-items": "center",
      gap: "3px",
      width: "100%",
      height: "100%",
      padding: "0",
      border: "0",
      background: "transparent",
      "text-align": "left",
    });
    expectDecls(main(".library-sort-btn:focus-visible"), {
      outline: "2px solid var(--focus-ring)",
      "outline-offset": "-2px",
    });
    expectDecls(main(".library-sort-arrow"), {
      display: "inline-flex",
      flex: "none",
      "align-items": "center",
      "justify-content": "center",
      width: "12px",
      height: "12px",
      opacity: "0",
    });
    expectDecls(main(".library-sort-btn:hover .library-sort-arrow"), { opacity: "0.45" });
    expectDecls(main(".library-sort-arrow.is-active"), { color: "var(--ink)", opacity: "1" });
  });

  it("表格行、选中态与标题/DOI 省略", () => {
    expectDecls(main(".library-row"), { cursor: "pointer", outline: "none" });
    expectDecls(main(".library-row:nth-child(odd) .library-td"), {
      background: "var(--paper)",
    });
    expectDecls(main(".library-row:nth-child(even) .library-td"), {
      background: "color-mix(in srgb, var(--surface-subtle) 45%, var(--paper))",
    });
    expectDecls(main(".library-row:focus-visible"), {
      outline: "2px solid var(--focus-ring)",
      "outline-offset": "-2px",
    });
    expectDecls(main(".library-td"), {
      height: "33px",
      padding: "0 10px",
      "border-bottom": "1px solid var(--line-soft)",
      color: "var(--body)",
      "font-size": "12.5px",
      "line-height": "1.4",
      "vertical-align": "middle",
      overflow: "hidden",
      "text-overflow": "ellipsis",
      "white-space": "nowrap",
      transition: "background-color 0.1s ease",
    });
    expectDecls(main(".library-row:hover .library-td"), {
      background: "var(--surface-hover)",
    });
    expectDecls(main(".library-row.is-selected .library-td"), {
      background: "var(--accent-soft)",
      color: "var(--ink)",
    });
    expectDecls(main(".library-row.is-selected:hover .library-td"), {
      background: "var(--accent-soft)",
      color: "var(--ink)",
    });
    expectDecls(main(".library-row.is-selected .library-td:first-child"), {
      "box-shadow": "inset 2px 0 0 var(--accent)",
    });
    expectDecls(main(".library-td-title"), { color: "var(--ink)", "font-weight": "500" });
    expectDecls(main(".library-row.is-selected .library-td-title"), { "font-weight": "600" });
    expectDecls(main(".library-row-title"), {
      display: "block",
      "min-width": "0",
      overflow: "hidden",
      "text-overflow": "ellipsis",
      "white-space": "nowrap",
    });
    expectDecls(main(".library-row-doi"), {
      display: "block",
      color: "var(--blue)",
      "text-decoration": "none",
    });
    expectDecls(main(".library-row-doi:hover"), { "text-decoration": "underline" });
    expectDecls(main(".library-td-authors"), { color: "var(--muted)" });
    expectDecls(main(".library-td-journal"), { color: "var(--muted)" });
    expectDecls(main(".library-td-published"), {
      color: "var(--muted)",
      "font-size": "12px",
      "font-variant-numeric": "tabular-nums",
    });
    expectDecls(main(".library-cell-empty"), { color: "var(--faint)" });
    expectDecls(main(".library-row-more"), { color: "var(--faint)", "font-size": "11px" });
  });

  it("标签、PDF 按钮、评分、分页与空态", () => {
    expectDecls(main(".library-row-tag"), {
      display: "inline-block",
      "max-width": "80px",
      "margin-right": "4px",
      padding: "1px 5px",
      "border-radius": "5px",
      background: "var(--surface-subtle)",
      color: "var(--muted)",
      "font-size": "11px",
      "line-height": "1.5",
      overflow: "hidden",
      "text-overflow": "ellipsis",
      "vertical-align": "middle",
      "white-space": "nowrap",
    });
    expectDecls(main(".library-row.is-selected .library-row-tag"), {
      background: "var(--paper)",
    });
    expectDecls(main(".library-row-pdf-btn"), {
      display: "inline-flex",
      "align-items": "center",
      gap: "4px",
      height: "24px",
      padding: "0 6px",
      border: "0",
      "border-radius": "6px",
      background: "transparent",
      color: "var(--red)",
      "font-size": "12px",
      "font-weight": "500",
      "line-height": "1.4",
    });
    expectDecls(main(".library-row-pdf-btn:hover"), {
      background: "var(--red-soft)",
      color: "var(--red)",
    });
    expectDecls(main(".library-row-rating"), {
      display: "inline-flex",
      "align-items": "center",
      gap: "5px",
      color: "var(--body)",
      "font-size": "12px",
      "font-variant-numeric": "tabular-nums",
    });
    expectDecls(main(".library-row-flower"), {
      display: "block",
      flex: "none",
      width: "15px",
      height: "15px",
    });
    expectDecls(main(".pagination-bar.library-pagination"), {
      flex: "none",
      "min-height": "42px",
      margin: "0",
      padding: "6px 16px",
      "border-top": "1px solid var(--line-soft)",
      background: "var(--paper)",
      "font-size": "12px",
    });
    expectDecls(main(".library-pagination .pagination-info"), { "font-size": "11.5px" });
    expectDecls(main(".pagination-bar.library-pagination .app-select__trigger"), {
      height: "28px",
      "font-size": "12px",
    });
    expectDecls(main(".empty-state.library-empty"), {
      display: "flex",
      flex: "1 1 auto",
      "flex-direction": "column",
      "align-items": "center",
      "justify-content": "center",
      margin: "0",
      padding: "32px 20px",
      "text-align": "center",
    });
    expectDecls(main(".library-empty .empty-hint"), {
      margin: "4px 0 0",
      color: "var(--muted)",
      "font-size": "12.5px",
      "line-height": "1.65",
    });
    expectDecls(main(".library-loading"), {
      display: "flex",
      flex: "1 1 auto",
      "align-items": "center",
      "justify-content": "center",
      gap: "8px",
      padding: "30px 16px",
      color: "var(--muted)",
      "font-size": "13px",
    });
    expectDecls(main(".library-pdf-icon"), {
      flex: "none",
      width: "16px",
      height: "16px",
      color: "var(--red)",
    });
  });
});

describe("Library 详情面板与附件", () => {
  it("详情头部、关闭/展开按钮与滚动区", () => {
    expectDecls(main(".library-details-head"), {
      display: "flex",
      flex: "none",
      "align-items": "center",
      "justify-content": "space-between",
      height: "38px",
      padding: "0 8px 0 14px",
      "border-bottom": "1px solid var(--line-soft)",
    });
    expectDecls(main(".library-details-head-actions"), {
      display: "flex",
      "align-items": "center",
      gap: "2px",
    });
    expectDecls(main(".library-details-abstract-actions"), {
      display: "flex",
      "align-items": "center",
      gap: "2px",
      "min-height": "26px",
    });
    expectDecls(main(".library-details .library-details-close"), {
      width: "28px",
      height: "28px",
      "border-radius": "7px",
    });
    expectDecls(main(".library-details .library-details-close .icon-svg"), {
      width: "15px",
      height: "15px",
    });
    expectDecls(main(".library-details .library-details-info-btn"), {
      width: "28px",
      height: "28px",
      "border-radius": "7px",
    });
    expectDecls(main(".library-details .library-details-expand-btn"), {
      flex: "none",
      width: "24px",
      height: "24px",
      "margin-top": "1px",
      "border-radius": "6px",
    });
    expectDecls(main(".library-details-heading"), {
      color: "var(--muted)",
      "font-size": "11.5px",
      "font-weight": "600",
      "line-height": "1.4",
    });
    expectDecls(main(".library-details-scroll"), {
      display: "flex",
      flex: "1 1 auto",
      "flex-direction": "column",
      gap: "14px",
      "min-height": "0",
      padding: "14px 14px 28px",
      "overflow-y": "auto",
    });
  });

  it("详情标题、5 行折叠、字段行、摘要与链接", () => {
    expectDecls(main(".library-details-title-block"), {
      display: "flex",
      "flex-direction": "column",
      "align-items": "flex-start",
      gap: "2px",
      "min-width": "0",
    });
    expectDecls(main(".library-clamp-5"), {
      display: "-webkit-box",
      overflow: "hidden",
      "-webkit-box-orient": "vertical",
      "-webkit-line-clamp": "5",
      "line-clamp": "5",
    });
    expectDecls(main(".library-clamp-5.is-expanded"), {
      display: "block",
      overflow: "visible",
      "-webkit-line-clamp": "unset",
      "line-clamp": "unset",
    });
    expectDecls(main(".library-details-title"), {
      margin: "0",
      color: "var(--ink)",
      "font-size": "15px",
      "font-weight": "600",
      "line-height": "1.45",
      "letter-spacing": "-0.005em",
      "overflow-wrap": "anywhere",
      "user-select": "text",
    });
    expectDecls(main(".library-details-meta"), {
      display: "flex",
      "flex-direction": "column",
      gap: "7px",
    });
    expectDecls(main(".library-detail-line"), {
      display: "grid",
      "grid-template-columns": "62px minmax(0, 1fr)",
      gap: "8px",
      "align-items": "start",
      "font-size": "12px",
      "line-height": "1.55",
    });
    expectDecls(main(".library-detail-label"), { color: "var(--muted)", "font-weight": "500" });
    expectDecls(main(".library-detail-value"), {
      display: "block",
      "min-width": "0",
      color: "var(--body)",
      "overflow-wrap": "anywhere",
      "user-select": "text",
    });
    expectDecls(main(".library-meta-doi"), {
      color: "var(--blue)",
      "text-decoration": "none",
      "overflow-wrap": "anywhere",
    });
    expectDecls(main(".library-meta-doi:hover"), { "text-decoration": "underline" });
    expectDecls(main(".library-details-section"), {
      display: "flex",
      "flex-direction": "column",
      gap: "7px",
      "padding-top": "12px",
      "border-top": "1px solid var(--line-soft)",
    });
    expectDecls(main(".library-details-section h4"), {
      display: "inline-flex",
      "align-items": "center",
      gap: "5px",
      margin: "0",
      color: "var(--muted)",
      "font-size": "11.5px",
      "font-weight": "600",
      "line-height": "1.4",
    });
    expectDecls(main(".library-details-abstract"), {
      margin: "0",
      color: "var(--body)",
      "font-size": "12.5px",
      "line-height": "1.65",
      "overflow-wrap": "anywhere",
      "white-space": "pre-wrap",
      "user-select": "text",
    });
    expectDecls(main(".library-details-abstract-actions .icon-btn"), {
      width: "26px",
      height: "26px",
      "border-radius": "6px",
    });
    expectDecls(main(".library-details-links"), {
      display: "flex",
      "flex-wrap": "wrap",
      "align-items": "center",
      gap: "2px",
      "min-width": "0",
    });
    expectDecls(main(".library-details-links.is-collapsed"), {
      "max-height": "140px",
      overflow: "hidden",
    });
    expectDecls(main(".library-details-empty"), {
      margin: "0",
      color: "var(--faint)",
      "font-size": "11.5px",
      "line-height": "1.5",
    });
  });

  it("添加 PDF 按钮、附件项与删除按钮", () => {
    expectDecls(main(".library-details .library-details-add-pdf"), {
      display: "inline-flex",
      flex: "none",
      "align-items": "center",
      gap: "4px",
      "min-height": "24px",
      padding: "2px 6px",
      "border-radius": "6px",
      color: "var(--blue)",
      "font-size": "11.5px",
    });
    expectDecls(main(".library-details .library-details-add-pdf .icon-svg"), {
      width: "12px",
      height: "12px",
    });
    expectDecls(main(".library-details .library-details-add-pdf:hover"), {
      background: "var(--surface-hover)",
      color: "var(--ink)",
    });
    expectDecls(main(".library-attachment-list"), {
      display: "flex",
      "flex-direction": "column",
      gap: "6px",
    });
    expectDecls(main(".library-attachment-item"), {
      display: "flex",
      "align-items": "center",
      gap: "2px",
      "min-width": "0",
      padding: "3px 4px",
      border: "1px solid var(--line-soft)",
      "border-radius": "8px",
      background: "var(--surface-subtle)",
    });
    expectDecls(main(".library-attachment-item:hover"), {
      "border-color": "var(--line)",
      background: "var(--surface-hover)",
    });
    expectDecls(main(".library-attachment-item .library-attachment-delete"), {
      flex: "none",
      width: "26px",
      height: "26px",
      "border-radius": "6px",
    });
    expectDecls(main(".library-attachment-open"), {
      display: "flex",
      flex: "1 1 auto",
      "align-items": "center",
      gap: "8px",
      "min-width": "0",
      padding: "5px 6px",
      border: "0",
      "border-radius": "6px",
      background: "transparent",
      color: "var(--body)",
      "text-align": "left",
    });
    expectDecls(main(".library-attachment-open:hover"), { color: "var(--ink)" });
    expectDecls(main(".library-attachment-body"), {
      display: "flex",
      flex: "1 1 auto",
      "flex-direction": "column",
      gap: "1px",
      "min-width": "0",
    });
    expectDecls(main(".library-attachment-name"), {
      color: "var(--body)",
      "font-size": "12.5px",
      "font-weight": "500",
      "line-height": "1.45",
      overflow: "hidden",
      "text-overflow": "ellipsis",
      "white-space": "nowrap",
    });
    expectDecls(main(".library-attachment-meta"), {
      color: "var(--muted)",
      "font-size": "11px",
      "line-height": "1.4",
      overflow: "hidden",
      "text-overflow": "ellipsis",
      "white-space": "nowrap",
    });
  });

  it("详情页 PDF 来源选择器与下载按钮", () => {
    expectDecls(main(".library-pdf-sources"), {
      display: "flex",
      "flex-direction": "column",
      gap: "7px",
      "margin-top": "4px",
      "padding-top": "10px",
      "border-top": "1px dashed var(--line-soft)",
    });
    expectDecls(main(".library-pdf-sources-head"), {
      display: "flex",
      "align-items": "flex-start",
      "justify-content": "space-between",
      gap: "8px",
    });
    expectDecls(main(".library-pdf-sources-heading h5"), {
      margin: "0",
      color: "var(--muted)",
      "font-size": "11px",
      "font-weight": "600",
      "line-height": "1.4",
    });
    expectDecls(main(".library-pdf-sources-hint"), {
      margin: "0",
      color: "var(--faint)",
      "font-size": "10.5px",
      "line-height": "1.45",
    });
    expectDecls(main(".library-pdf-sources-message.is-error"), { color: "var(--red)" });
    expectDecls(main(".library-pdf-source-list"), {
      display: "flex",
      "flex-direction": "column",
      gap: "5px",
      "max-height": "240px",
      "overflow-y": "auto",
      "padding-right": "2px",
    });
    expectDecls(main(".library-pdf-source-item"), {
      position: "relative",
      display: "flex",
      "align-items": "flex-start",
      gap: "7px",
      "min-width": "0",
      padding: "6px 7px",
      border: "1px solid var(--line-soft)",
      "border-radius": "8px",
      background: "var(--surface-subtle)",
      cursor: "pointer",
    });
    expectDecls(main(".library-pdf-source-item.is-selected"), {
      "border-color": "var(--accent)",
      background: "color-mix(in srgb, var(--accent) 6%, var(--paper))",
    });
    expectDecls(main(".library-pdf-source-item.is-preprint"), { "border-style": "dashed" });
    expectDecls(main(".library-pdf-source-choice"), {
      display: "flex",
      flex: "1 1 auto",
      "align-items": "flex-start",
      gap: "7px",
      "min-width": "0",
      cursor: "pointer",
    });
    expectDecls(main(".library-pdf-source-radio"), {
      position: "absolute",
      width: "1px",
      height: "1px",
      margin: "0",
      opacity: "0",
      "pointer-events": "none",
    });
    expectDecls(main(".library-pdf-source-radio:checked + .library-pdf-source-marker"), {
      "border-color": "var(--blue)",
    });
    expectDecls(main(".library-pdf-source-radio:checked + .library-pdf-source-marker::after"), {
      width: "6px",
      height: "6px",
      "border-radius": "50%",
      background: "var(--blue)",
      content: '""',
    });
    expectDecls(main(".library-pdf-source-badge.is-publisher"), {
      color: "var(--accent)",
    });
    expectDecls(main(".library-pdf-source-badge.is-oa"), {
      color: "var(--blue)",
    });
    expectDecls(main(".library-pdf-source-badge.is-preprint"), {
      color: "var(--amber)",
    });
    expectDecls(main(".library-pdf-source-copy"), {
      display: "inline-flex",
      flex: "none",
      "align-items": "center",
      "justify-content": "center",
      width: "24px",
      height: "24px",
      padding: "0",
      border: "0",
      "border-radius": "6px",
      background: "transparent",
      color: "var(--muted)",
      cursor: "pointer",
    });
    expectDecls(main(".library-pdf-source-copy:hover"), {
      background: "color-mix(in srgb, var(--ink) 9%, transparent)",
      color: "var(--ink)",
    });
    expectDecls(main(".library-pdf-source-copy .icon-svg"), {
      width: "13px",
      height: "13px",
    });
    expectDecls(main(".library-pdf-source-download"), {
      display: "inline-flex",
      "align-items": "center",
      "justify-content": "center",
      gap: "5px",
      "min-height": "30px",
      padding: "0 10px",
      "border-radius": "7px",
      background: "var(--ink)",
      color: "var(--paper)",
      "font-size": "11.5px",
      "font-weight": "600",
      cursor: "pointer",
    });
    expectDecls(main(".library-pdf-source-download:disabled"), {
      opacity: "0.45",
      cursor: "not-allowed",
    });
  });

  it("分组/标签 chips、+ 按钮与按需展开的输入/下拉编辑器", () => {
    expectDecls(main(".library-chip-list"), {
      display: "flex",
      "align-items": "center",
      "flex-wrap": "wrap",
      gap: "5px",
      "min-width": "0",
    });
    expectDecls(main(".library-chip"), {
      display: "inline-flex",
      "align-items": "center",
      "max-width": "100%",
      "min-height": "24px",
      padding: "0 2px 0 8px",
      border: "1px solid var(--line-soft)",
      "border-radius": "7px",
      background: "var(--surface-subtle)",
      color: "var(--body)",
      "font-size": "11.5px",
      "line-height": "1.5",
    });
    expectDecls(main(".library-chip.is-collection"), { color: "var(--ink)" });
    expectDecls(main(".library-chip-remove"), {
      display: "inline-flex",
      flex: "none",
      "align-items": "center",
      "justify-content": "center",
      width: "20px",
      height: "20px",
      padding: "0",
      border: "0",
      "border-radius": "5px",
      background: "transparent",
      color: "var(--faint)",
    });
    expectDecls(main(".library-chip-remove .icon-svg"), { width: "11px", height: "11px" });
    expectDecls(main(".library-chip-remove:hover"), {
      background: "var(--surface-hover)",
      color: "var(--ink)",
    });
    expectDecls(main(".library-chip-add"), {
      display: "inline-flex",
      flex: "none",
      "align-items": "center",
      "justify-content": "center",
      width: "24px",
      height: "24px",
      padding: "0",
      border: "1px dashed var(--line-strong)",
      "border-radius": "7px",
      background: "transparent",
      color: "var(--muted)",
      cursor: "pointer",
    });
    expectDecls(main(".library-chip-add:hover"), {
      "border-color": "var(--accent)",
      background: "var(--accent-soft)",
      color: "var(--accent-dark)",
    });
    expectDecls(main(".library-chip-add .icon-svg"), { width: "12px", height: "12px" });
    expectDecls(main(".library-relation-editor"), {
      display: "flex",
      flex: "1 1 100%",
      "align-items": "center",
      gap: "5px",
      "min-width": "0",
    });
    expectDecls(main(".library-relation-input"), {
      flex: "1 1 0",
      "min-width": "0",
      height: "28px",
      padding: "0 8px",
      border: "1px solid var(--input-border)",
      "border-radius": "7px",
      background: "var(--input-bg)",
      color: "var(--ink)",
      outline: "none",
      "font-size": "12px",
    });
    expectDecls(main(".library-relation-input:focus"), {
      "border-color": "var(--accent)",
      outline: "2px solid var(--focus-ring)",
    });
    expectDecls(main(".library-relation-select"), {
      flex: "1 1 0",
      "min-width": "0",
      width: "auto",
      "max-width": "none",
    });
    expectDecls(main(".library-relation-select .app-select__trigger"), {
      height: "28px",
      "min-height": "28px",
      padding: "0 8px",
      border: "1px solid var(--line)",
      "border-radius": "7px",
      background: "transparent",
      color: "var(--muted)",
      "font-size": "12px",
    });
    expectDecls(main(".library-relation-select .app-select__label"), {
      overflow: "hidden",
      "text-overflow": "ellipsis",
      "white-space": "nowrap",
    });
    expectDecls(main(".library-tag-suggestion-list"), {
      display: "flex",
      "flex-wrap": "wrap",
      gap: "4px",
      "min-width": "0",
    });
    expectDecls(main(".library-tag-suggestion"), {
      display: "inline-flex",
      "align-items": "center",
      gap: "2px",
      "max-width": "100%",
      "min-height": "22px",
      padding: "0 7px",
      border: "1px solid var(--line-soft)",
      "border-radius": "999px",
      background: "var(--surface-subtle)",
      color: "var(--body)",
      "font-size": "11px",
      "line-height": "1.4",
      cursor: "pointer",
    });
    expectDecls(main(".library-tag-suggestion:hover"), {
      "border-color": "var(--accent)",
      background: "var(--accent-soft)",
      color: "var(--accent-dark)",
    });
    expectDecls(main(".library-tag-suggestion .icon-svg"), {
      flex: "none",
      width: "10px",
      height: "10px",
    });
  });

  it("右键菜单内部结构与标签添加表单", () => {
    expectDecls(main(".library-row-menu-text"), { flex: "1 1 auto" });
    expectDecls(main(".library-row-menu-check"), { color: "var(--ink) !important" });
    expectDecls(main(".library-row-menu-item.is-checked"), {
      color: "var(--ink)",
      "font-weight": "600",
    });
    expectDecls(main(".library-row-menu-separator"), {
      flex: "none",
      height: "1px",
      margin: "4px 3px",
      background: "var(--line-soft)",
    });
    expectDecls(main(".library-row-menu-label"), {
      margin: "3px 8px 2px",
      color: "var(--muted)",
      "font-size": "11px",
      "font-weight": "600",
      "line-height": "1.5",
    });
    expectDecls(main(".library-row-menu-empty"), {
      margin: "2px 8px 5px",
      color: "var(--faint)",
      "font-size": "11.5px",
      "line-height": "1.5",
    });
    expectDecls(main(".library-row-menu-list"), {
      display: "flex",
      "flex-direction": "column",
      gap: "1px",
    });
    expectDecls(main(".library-row-menu-tag-form"), {
      display: "flex",
      "flex-direction": "column",
      gap: "4px",
      padding: "2px 2px 3px",
    });
    expectDecls(main(".library-row-menu-tag-row"), {
      display: "flex",
      "align-items": "center",
      gap: "5px",
      padding: "0 6px",
      border: "1px solid var(--input-border)",
      "border-radius": "6px",
      background: "var(--input-bg)",
    });
    expectDecls(main(".library-row-menu-tag-row:focus-within"), {
      "border-color": "var(--accent)",
      "box-shadow": "var(--ui-ring)",
    });
    expectDecls(main(".library-row-menu-tag-row input"), {
      flex: "1 1 auto",
      "min-width": "0",
      height: "30px",
      padding: "0",
      border: "0",
      background: "transparent",
      color: "var(--ink)",
      outline: "none",
      "font-size": "12px",
    });
    expectDecls(main(".library-row-menu-tag-suggestions"), {
      display: "flex",
      flex: "1 1 100%",
      "flex-direction": "column",
      gap: "4px",
      "min-width": "0",
      "padding-top": "2px",
    });
    expectDecls(main(".library-row-menu-tag-suggestions .library-row-menu-label"), {
      "margin-left": "2px",
    });
  });

  it("拖拽导入进度、覆盖层与卡片", () => {
    expectDecls(main(".library-drop-progress"), {
      display: "inline-flex",
      flex: "none",
      "align-items": "center",
      gap: "6px",
      margin: "0 16px 8px",
      padding: "6px 10px",
      border: "1px solid var(--line)",
      "border-radius": "7px",
      background: "var(--paper)",
      color: "var(--muted)",
      "font-size": "12px",
      "line-height": "1.5",
    });
    expectDecls(main(".library-drop-overlay"), {
      position: "fixed",
      inset: "var(--desktop-titlebar-height, 40px) 0 0 var(--desktop-sidebar-width)",
      "z-index": "25",
      display: "flex",
      "align-items": "center",
      "justify-content": "center",
      padding: "24px",
      background: "color-mix(in srgb, var(--bg) 78%, transparent)",
      "pointer-events": "none",
    });
    expectDecls(main(".library-drop-card"), {
      display: "flex",
      "flex-direction": "column",
      "align-items": "center",
      gap: "8px",
      "max-width": "min(420px, 100%)",
      padding: "28px 36px",
      border: "1.5px dashed var(--accent-border-strong)",
      "border-radius": "var(--ui-radius-lg)",
      background: "var(--paper)",
      color: "var(--ink)",
      "text-align": "center",
    });
    expectDecls(main(".library-drop-card .icon-svg"), {
      width: "28px",
      height: "28px",
      color: "var(--blue)",
    });
    expectDecls(main(".library-drop-card strong"), {
      "font-size": "16px",
      "font-weight": "600",
      "line-height": "1.4",
    });
    expectDecls(main(".library-drop-card > span:last-child"), {
      color: "var(--muted)",
      "font-size": "12.5px",
      "line-height": "1.6",
    });
  });
});

describe("Library 重复 PDF 导入弹窗", () => {
  it("duplicate-dialog 在 AppModal 上追加纵向布局、最大高度与内边距", () => {
    expectDecls(main(".app-modal-dialog.duplicate-dialog"), {
      display: "flex",
      "flex-direction": "column",
      "max-height": "min(86vh, 820px)",
      padding: "18px 20px 16px",
      "border-radius": "14px",
    });
    expectDecls(main(".duplicate-dialog .app-modal-head"), { "margin-bottom": "0" });
    expectDecls(main(".duplicate-dialog .app-modal-head h2"), { "font-size": "16px" });
    expectDecls(".duplicate-dialog-heading", {
      display: "flex",
      "align-items": "center",
      gap: "8px",
      "min-width": "0",
    });
    expectDecls(".duplicate-head-icon", {
      display: "inline-flex",
      flex: "none",
      color: "var(--accent)",
    });
    expectDecls(".duplicate-head-icon .icon-svg", { width: "18px", height: "18px" });
    expectDecls(".duplicate-intro", {
      margin: "8px 0 0",
      color: "var(--muted)",
      "font-size": "12.5px",
      "line-height": "1.6",
    });
  });

  it("重复来源与候选列表滚动区域", () => {
    expectDecls(".duplicate-source", {
      "margin-top": "12px",
      padding: "8px 10px",
      display: "flex",
      "flex-wrap": "wrap",
      "align-items": "baseline",
      gap: "4px 10px",
      border: "1px solid var(--line)",
      "border-radius": "8px",
      background: "var(--surface-subtle)",
      "font-size": "12px",
    });
    expectDecls(".duplicate-source-label", {
      flex: "none",
      color: "var(--muted)",
      "font-weight": "550",
    });
    expectDecls(".duplicate-source-title", {
      flex: "1 1 220px",
      "min-width": "0",
      color: "var(--ink)",
      "font-weight": "550",
      "overflow-wrap": "anywhere",
    });
    expectDecls(".duplicate-source-doi", {
      flex: "none",
      color: "var(--muted)",
      "font-size": "11.5px",
      "overflow-wrap": "anywhere",
    });
    expectDecls(".duplicate-candidates", {
      "margin-top": "12px",
      display: "flex",
      "flex-direction": "column",
      gap: "8px",
      "max-height": "320px",
      "overflow-y": "auto",
      "padding-right": "2px",
    });
    expectDecls(".duplicate-candidate", {
      padding: "10px 11px",
      "border-radius": "10px",
      border: "1px solid var(--line)",
      background: "var(--paper)",
    });
    expectDecls(".duplicate-candidate.is-selected", {
      "border-color": "var(--accent)",
      background: "color-mix(in srgb, var(--accent) 5%, var(--paper))",
    });
    expectDecls(".duplicate-candidate-head", {
      display: "flex",
      "align-items": "flex-start",
      "justify-content": "space-between",
      gap: "10px",
    });
    expectDecls(".duplicate-candidate-select", {
      display: "flex",
      "align-items": "flex-start",
      gap: "8px",
      "min-width": "0",
      flex: "1",
      cursor: "pointer",
    });
    expectDecls(".duplicate-candidate-title", {
      color: "var(--ink)",
      "font-size": "13px",
      "font-weight": "600",
      "line-height": "1.45",
      "overflow-wrap": "anywhere",
    });
    expectDecls(".duplicate-candidate-meta", {
      margin: "4px 0 0 22px",
      color: "var(--muted)",
      "font-size": "11.5px",
      "line-height": "1.5",
      "overflow-wrap": "anywhere",
    });
    expectDecls(".duplicate-candidate-badges", {
      display: "flex",
      "flex-wrap": "wrap",
      gap: "5px",
      margin: "6px 0 0 22px",
    });
    expectDecls(".duplicate-match-badge", {
      display: "inline-flex",
      "align-items": "center",
      height: "19px",
      padding: "0 7px",
      border: "1px solid color-mix(in srgb, var(--accent) 35%, var(--line))",
      "border-radius": "999px",
      background: "color-mix(in srgb, var(--accent) 10%, var(--paper))",
      color: "var(--accent)",
      "font-size": "10.5px",
      "font-weight": "600",
    });
  });

  it("已有附件、动作选项、替换列表与确认按钮禁用态", () => {
    expectDecls(".duplicate-existing-pdfs", {
      display: "flex",
      "flex-wrap": "wrap",
      "align-items": "center",
      gap: "5px 6px",
      margin: "8px 0 0 22px",
    });
    expectDecls(".duplicate-existing-label", {
      color: "var(--muted)",
      "font-size": "11px",
      "font-weight": "550",
    });
    expectDecls(".duplicate-pdf-chip", {
      display: "inline-flex",
      "align-items": "center",
      gap: "4px",
      "min-width": "0",
      "max-width": "100%",
      padding: "3px 7px",
      border: "1px solid var(--line)",
      "border-radius": "6px",
      background: "var(--surface-subtle)",
      "font-size": "11px",
    });
    expectDecls(".duplicate-pdf-icon", { flex: "none", color: "var(--red, #d14343)" });
    expectDecls(".duplicate-pdf-name", {
      "max-width": "220px",
      overflow: "hidden",
      "text-overflow": "ellipsis",
      "white-space": "nowrap",
      color: "var(--ink)",
    });
    expectDecls(".duplicate-pdf-meta", {
      flex: "none",
      color: "var(--muted)",
      "font-size": "10.5px",
    });
    expectDecls(".duplicate-no-pdfs", {
      margin: "7px 0 0 22px",
      color: "var(--muted)",
      "font-size": "11.5px",
    });
    expectDecls(".duplicate-actions", {
      "margin-top": "12px",
      "padding-top": "12px",
      "border-top": "1px solid var(--line)",
      display: "flex",
      "flex-direction": "column",
      gap: "6px",
      "overflow-y": "auto",
    });
    expectDecls(".duplicate-actions h3", {
      margin: "0 0 2px",
      color: "var(--ink)",
      "font-size": "12.5px",
      "font-weight": "650",
    });
    expectDecls(".duplicate-action-option", {
      display: "flex",
      "align-items": "flex-start",
      gap: "8px",
      padding: "7px 9px",
      "border-radius": "8px",
      cursor: "pointer",
      border: "1px solid var(--line)",
      background: "var(--paper)",
    });
    expectDecls(".duplicate-action-option.is-selected", {
      "border-color": "var(--accent)",
      background: "color-mix(in srgb, var(--accent) 5%, var(--paper))",
    });
    expectDecls(".duplicate-action-option.is-disabled", {
      opacity: "0.55",
      cursor: "not-allowed",
    });
    expectDecls(".duplicate-action-copy", {
      display: "flex",
      "flex-direction": "column",
      gap: "2px",
      "min-width": "0",
    });
    expectDecls(".duplicate-action-title", {
      color: "var(--ink)",
      "font-size": "12.5px",
      "font-weight": "550",
      "line-height": "1.45",
    });
    expectDecls(".duplicate-action-hint", {
      color: "var(--muted)",
      "font-size": "11.5px",
      "line-height": "1.45",
    });
    expectDecls(".duplicate-replace-list", {
      margin: "0 0 2px 22px",
      display: "flex",
      "flex-direction": "column",
      gap: "5px",
    });
    expectDecls(".duplicate-replace-option", {
      cursor: "pointer",
      padding: "5px 8px",
    });
    expectDecls(".duplicate-replace-option.is-selected", {
      "border-color": "var(--accent)",
      background: "color-mix(in srgb, var(--accent) 7%, var(--paper))",
    });
    expectDecls(".duplicate-replace-option input", {
      margin: "0",
      flex: "none",
      "accent-color": "var(--accent)",
    });
    expectDecls(".duplicate-confirm-btn", { gap: "6px" });
    expectDecls(".duplicate-dialog .confirm-dialog-btn:disabled:hover", {
      background: "var(--paper)",
      color: "var(--body)",
    });
    expectDecls(".duplicate-dialog .confirm-dialog-accept:disabled:hover", {
      background: "var(--ink)",
      color: "var(--paper)",
    });
  });

  it("删除附件危险色与选中详情按钮底色不被通用 IconButton 规则覆盖", () => {
    expectCascadeWinner(
      [main(".icon-btn:hover"), main(".library-attachment-item .library-attachment-delete:hover")],
      "color",
      main(".library-attachment-item .library-attachment-delete:hover"),
      "var(--red)",
    );
    expectCascadeWinner(
      [main(".icon-btn.is-active"), main(".library-details .library-details-info-btn.is-active")],
      "background",
      main(".library-details .library-details-info-btn.is-active"),
      "var(--accent-soft)",
    );
  });

  it("回收站视图、恢复按钮与危险右键菜单项样式", () => {
    expectDecls(main(".library-sidebar-trash-section"), {
      "margin-top": "auto",
      "padding-top": "4px",
      "border-top": "0",
    });
    expectDecls(main(".library-trash-view"), {
      display: "flex",
      flex: "1 1 auto",
      "flex-direction": "column",
      "min-height": "0",
      "overflow-y": "auto",
      "border-top": "1px solid var(--line)",
      background: "var(--paper)",
    });
    expectDecls(main(".library-trash-list"), {
      display: "flex",
      "flex-direction": "column",
      gap: "8px",
      padding: "14px 16px 20px",
    });
    expectDecls(main(".library-trash-row"), {
      display: "flex",
      "align-items": "center",
      gap: "12px",
      padding: "10px 12px",
      border: "1px solid var(--line-soft)",
      "border-radius": "9px",
      background: "var(--surface-subtle)",
    });
    expectDecls(main(".library-trash-row:hover"), {
      "border-color": "var(--line)",
      background: "var(--surface-hover)",
    });
    expectDecls(main(".library-trash-main"), {
      display: "flex",
      flex: "1 1 auto",
      "flex-direction": "column",
      gap: "3px",
      "min-width": "0",
    });
    expectDecls(main(".library-trash-title"), {
      margin: "0",
      color: "var(--ink)",
      "font-size": "13px",
      "font-weight": "500",
      "line-height": "1.45",
      "overflow-wrap": "anywhere",
    });
    expectDecls(main(".library-trash-meta"), {
      margin: "0",
      color: "var(--muted)",
      "font-size": "11.5px",
      "line-height": "1.5",
      "overflow-wrap": "anywhere",
    });
    expectDecls(main(".library-trash-actions"), {
      display: "inline-flex",
      flex: "none",
      "align-items": "center",
      gap: "4px",
    });
    for (const selector of [".library-trash-restore", ".library-trash-purge"]) {
      expectDecls(main(selector), {
        display: "inline-flex",
        flex: "none",
        "align-items": "center",
        gap: "5px",
        "min-height": "28px",
        padding: "3px 8px",
        "font-size": "12px",
      });
      expectDecls(main(`${selector} .icon-svg`), { width: "13px", height: "13px" });
    }
    expectDecls(main(".library-trash-restore"), { color: "var(--blue)" });
    expectDecls(main(".library-trash-purge"), { color: "var(--red)" });
    expectDecls(main(".library-trash-purge:hover"), {
      background: "var(--red-soft)",
      color: "var(--red)",
    });
    expectDecls(main(".library-trash-view .library-empty"), { flex: "1 1 auto" });
    expectDecls(main(".library-row-menu-item.is-danger"), { color: "var(--red)" });
    expectDecls(main(".library-row-menu-item.is-danger .icon-svg"), { color: "currentColor" });
    expectDecls(main(".library-row-menu-item.is-danger:hover"), {
      background: "var(--red-soft)",
      color: "var(--red)",
    });
  });
});
