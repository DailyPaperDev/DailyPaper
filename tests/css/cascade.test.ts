import { describe, expect, it } from "vitest";
import {
  cascadeWinner,
  compareSpecificity,
  expectCascadeWinner,
  expectDecls,
  mainSelector,
  specificity,
} from "./helpers";

describe("CSS specificity 计算", () => {
  it("正确统计 ID、class/属性/伪类与元素/伪元素", () => {
    expect(specificity("*")).toEqual({ a: 0, b: 0, c: 0 });
    expect(specificity("body")).toEqual({ a: 0, b: 0, c: 1 });
    expect(specificity(".pref-line")).toEqual({ a: 0, b: 1, c: 0 });
    expect(specificity("#clear-ratings")).toEqual({ a: 1, b: 0, c: 0 });
    expect(specificity(".library-details .library-details-close")).toEqual({ a: 0, b: 2, c: 0 });
    expect(specificity("html body")).toEqual({ a: 0, b: 0, c: 2 });
    expect(specificity("div.a#main[data-theme=\"dark\"]:hover::before")).toEqual({ a: 1, b: 3, c: 2 });
    expect(specificity("a:hover, .a .b")).toEqual({ a: 0, b: 2, c: 0 });
    expect(specificity("html[data-sidebar=\"collapsed\"]")).toEqual({ a: 0, b: 1, c: 1 });
    expect(specificity("#clear-ratings.is-armed")).toEqual({ a: 1, b: 1, c: 0 });
  });

  it("处理 :not/:is/:has/:where 的 specificity 规则", () => {
    expect(specificity("html:not(.onboarding-window-mode)")).toEqual({ a: 0, b: 1, c: 1 });
    expect(specificity("html:not(.onboarding-window-mode) .icon-btn")).toEqual({ a: 0, b: 2, c: 1 });
    expect(specificity("html:not(.onboarding-window-mode) .icon-btn:hover")).toEqual({ a: 0, b: 3, c: 1 });
    expect(specificity("html:not(.onboarding-window-mode) .pref-line.pref-error")).toEqual({ a: 0, b: 3, c: 1 });
    expect(specificity(":is(#a, .b)")).toEqual({ a: 1, b: 0, c: 0 });
    expect(specificity(":where(#a, .b)")).toEqual({ a: 0, b: 0, c: 0 });
    expect(specificity("a:not(.x, #y)")).toEqual({ a: 1, b: 0, c: 1 });
    expect(specificity("main:has(> .child)")).toEqual({ a: 0, b: 1, c: 1 });
    expect(specificity("html #app > main.page-width:has(#library-view)")).toEqual({ a: 2, b: 1, c: 2 });
  });

  it("复合选择器与后代选择器按 component 累加", () => {
    const base = specificity(mainSelector(".archive-actions .archive-delete"));
    const hover = specificity(mainSelector(".archive-actions .archive-delete:hover"));
    const textButton = specificity(mainSelector(".text-btn"));
    expect(compareSpecificity(hover, base)).toBeGreaterThan(0);
    expect(compareSpecificity(base, textButton)).toBeGreaterThan(0);
    expect(specificity("html.onboarding-window-mode body")).toEqual({ a: 0, b: 1, c: 2 });
    expect(compareSpecificity(
      specificity("html.onboarding-window-mode body"),
      specificity("html body"),
    )).toBeGreaterThan(0);
  });
});

describe("关键覆盖规则在层叠中胜出", () => {
  const main = mainSelector;

  it(".pref-line.pref-error 胜过 .pref-line（错误红）", () => {
    const base = main(".pref-line");
    const error = main(".pref-line.pref-error");
    expect(compareSpecificity(specificity(error), specificity(base))).toBeGreaterThan(0);
    expectDecls(base, { color: "var(--body)" });
    expectCascadeWinner([base, error], "color", error, "var(--red)");
  });

  it("#clear-ratings.is-armed 胜过 #clear-ratings 与 hover 态", () => {
    const base = main("#clear-ratings");
    const hover = main("#clear-ratings:hover");
    const armed = main("#clear-ratings.is-armed");
    expect(compareSpecificity(specificity(armed), specificity(base))).toBeGreaterThan(0);
    expect(specificity(armed)).toEqual(specificity(hover));
    expectDecls(base, { color: "var(--muted)" });
    expectCascadeWinner([base, hover, armed], "color", armed, "var(--red)");
  });

  it(".archive-actions .archive-delete 胜过 .text-btn 且在 hover/armed 时变红", () => {
    const textBase = main(".text-btn");
    const textHover = main(".text-btn:hover");
    const deleteBase = main(".archive-actions .archive-delete");
    const deleteHover = main(".archive-actions .archive-delete:hover");
    const deleteArmed = main(".archive-actions .archive-delete.is-armed");
    expect(compareSpecificity(specificity(deleteBase), specificity(textBase))).toBeGreaterThan(0);
    expectCascadeWinner([textBase, deleteBase], "color", deleteBase, "var(--muted)");
    expectCascadeWinner(
      [textBase, textHover, deleteBase, deleteHover],
      "color",
      deleteHover,
      "var(--red)",
    );
    expectCascadeWinner(
      [textBase, deleteBase, deleteArmed],
      "color",
      deleteArmed,
      "var(--red)",
    );
  });

  it(".library-details .library-details-add-pdf 胜过 .text-btn（普通/悬停态）", () => {
    const textBase = main(".text-btn");
    const textHover = main(".text-btn:hover");
    const addBase = main(".library-details .library-details-add-pdf");
    const addHover = main(".library-details .library-details-add-pdf:hover");
    expect(compareSpecificity(specificity(addBase), specificity(textBase))).toBeGreaterThan(0);
    expectCascadeWinner([textBase, addBase], "color", addBase, "var(--blue)");
    expectCascadeWinner(
      [textBase, textHover, addBase, addHover],
      "color",
      addHover,
      "var(--ink)",
    );
  });

  it(".library-details .library-details-add-collection 同样胜过 .text-btn", () => {
    const textBase = main(".text-btn");
    const addBase = main(".library-details .library-details-add-collection");
    expectCascadeWinner([textBase, addBase], "color", addBase, "var(--blue)");
  });

  it(".library-details .library-details-close 胜过 .icon-btn 的 30px 尺寸", () => {
    const iconBase = main(".icon-btn");
    const close = main(".library-details .library-details-close");
    expect(compareSpecificity(specificity(close), specificity(iconBase))).toBeGreaterThan(0);
    expectDecls(iconBase, { width: "30px", height: "30px" });
    expectCascadeWinner([iconBase, close], "width", close, "28px");
    expectCascadeWinner([iconBase, close], "height", close, "28px");
    expectCascadeWinner([iconBase, close], "border-radius", close, "7px");
  });

  it(".library-attachment-item .library-attachment-delete 胜过 .icon-btn 的尺寸与危险悬停色", () => {
    const iconBase = main(".icon-btn");
    const iconHover = main(".icon-btn:hover");
    const deleteBase = main(".library-attachment-item .library-attachment-delete");
    const deleteHover = main(".library-attachment-item .library-attachment-delete:hover");
    const deleteFocus = main(".library-attachment-item .library-attachment-delete:focus-visible");
    expect(compareSpecificity(specificity(deleteBase), specificity(iconBase))).toBeGreaterThan(0);
    expectCascadeWinner([iconBase, deleteBase], "width", deleteBase, "26px");
    expectCascadeWinner([iconBase, deleteBase], "height", deleteBase, "26px");
    expectCascadeWinner([iconBase, deleteBase], "border-radius", deleteBase, "6px");
    expectCascadeWinner([iconBase, iconHover, deleteBase, deleteHover], "color", deleteHover, "var(--red)");
    expectCascadeWinner(
      [iconBase, iconHover, deleteBase, deleteHover],
      "background",
      deleteHover,
      "var(--red-soft)",
    );
    expectCascadeWinner(
      [iconBase, iconHover, deleteBase, deleteFocus],
      "color",
      deleteFocus,
      "var(--red)",
    );
  });

  it(".library-details .library-details-info-btn.is-active 保持 accent-soft 选中底色", () => {
    const iconActive = main(".icon-btn.is-active");
    const infoActive = main(".library-details .library-details-info-btn.is-active");
    expect(compareSpecificity(specificity(infoActive), specificity(iconActive))).toBeGreaterThan(0);
    expectCascadeWinner(
      [iconActive, infoActive],
      "background",
      infoActive,
      "var(--accent-soft)",
    );
    expectCascadeWinner([iconActive, infoActive], "color", infoActive, "var(--ink)");
  });

  it(".pdf-note-delete 的尺寸/危险色胜过通用 .pdf-icon-btn", () => {
    const iconBase = ".pdf-icon-btn";
    const iconMain = main(".pdf-icon-btn");
    const iconHover = main(".pdf-icon-btn:hover");
    const noteDelete = ".pdf-note-delete";
    const noteDeleteMain = main(".pdf-overlay .pdf-note-delete");
    const noteDeleteHover = main(".pdf-overlay .pdf-note-delete:hover:not(:disabled)");
    expect(compareSpecificity(specificity(noteDeleteMain), specificity(iconMain))).toBeGreaterThan(0);
    expectDecls(iconBase, { width: "30px", "min-width": "30px" });
    // 同 specificity 时后声明的 .pdf-note-delete 覆盖 .pdf-icon-btn 的宽度
    expectCascadeWinner([iconBase, noteDelete], "width", noteDelete, "26px");
    expectCascadeWinner([iconBase, noteDelete], "min-width", noteDelete, "26px");
    expectCascadeWinner([iconBase, iconMain, noteDelete, noteDeleteMain], "color", noteDeleteMain, "var(--pdf-danger)");
    expectCascadeWinner(
      [iconBase, iconMain, iconHover, noteDelete, noteDeleteMain, noteDeleteHover],
      "color",
      noteDeleteHover,
      "var(--pdf-danger)",
    );
    expectCascadeWinner(
      [iconBase, iconMain, iconHover, noteDelete, noteDeleteMain, noteDeleteHover],
      "background",
      noteDeleteHover,
      "var(--red-soft)",
    );
  });

  it(".pdf-note-edit 悬停胜过 .pdf-icon-btn 通用悬停", () => {
    const iconHover = main(".pdf-icon-btn:hover");
    const editHover = main(".pdf-overlay .pdf-note-edit:hover:not(:disabled)");
    expect(compareSpecificity(specificity(editHover), specificity(iconHover))).toBeGreaterThan(0);
    expectCascadeWinner([iconHover, editHover], "background", editHover, "var(--pdf-hover)");
    expectCascadeWinner([iconHover, editHover], "color", editHover, "var(--pdf-ink)");
  });

  it(".pdf-overlay .pdf-overlay-hint.is-error 胜过普通 hint 提示", () => {
    const hintBase = ".pdf-overlay-hint";
    const hintMain = main(".pdf-overlay-hint");
    const hintError = main(".pdf-overlay .pdf-overlay-hint.is-error");
    expect(compareSpecificity(specificity(hintError), specificity(hintMain))).toBeGreaterThan(0);
    expectDecls(hintMain, { color: "var(--muted)" });
    expectCascadeWinner([hintBase, hintMain, hintError], "color", hintError, "var(--pdf-danger)");
  });

  it("html.onboarding-window-mode body 胜过 html body 的主窗口尺寸规则", () => {
    const base = "html body";
    const onboarding = "html.onboarding-window-mode body";
    expect(compareSpecificity(specificity(onboarding), specificity(base))).toBeGreaterThan(0);
    expectDecls(base, { "min-width": "960px", "padding-top": "var(--desktop-titlebar-height)" });
    expectCascadeWinner([base, "body", onboarding], "min-width", onboarding, "0");
    expectCascadeWinner([base, "body", onboarding], "padding-top", onboarding, "0");
    expectCascadeWinner([base, "body", onboarding], "width", onboarding, "100%");
    expectCascadeWinner([base, "body", onboarding], "height", onboarding, "100%");
  });

  it("html.onboarding-window-mode 根节点胜过 html 基础规则", () => {
    const base = "html";
    const onboarding = "html.onboarding-window-mode";
    expect(compareSpecificity(specificity(onboarding), specificity(base))).toBeGreaterThan(0);
    expectCascadeWinner([base, onboarding], "width", onboarding, "100%");
    expectCascadeWinner([base, onboarding], "height", onboarding, "100%");
    expectCascadeWinner([base, onboarding], "overflow", onboarding, "hidden");
  });

  it('html[data-sidebar="collapsed"] 变量覆盖胜过 html 根变量', () => {
    const base = "html";
    const collapsed = 'html[data-sidebar="collapsed"]';
    expect(compareSpecificity(specificity(collapsed), specificity(base))).toBeGreaterThan(0);
    expectDecls(base, { "--desktop-sidebar-width": "200px" });
    expectDecls(collapsed, { "--desktop-sidebar-width": "52px" });
    expectCascadeWinner([base, collapsed], "--desktop-sidebar-width", collapsed, "52px");
  });

  it("主窗口 .page-width 覆盖基础 .page-width 宽度", () => {
    const base = ".page-width";
    const mainWidth = mainSelector(".page-width");
    expect(compareSpecificity(specificity(mainWidth), specificity(base))).toBeGreaterThan(0);
    expectDecls(base, { width: "min(940px, calc(100% - 40px))" });
    expectCascadeWinner([base, mainWidth], "width", mainWidth, "min(1040px, calc(100% - 40px))");
  });


  it("Library 分页/空态与归档首项覆盖通用共享规则", () => {
    const pagination = main(".pagination-bar");
    const libraryPagination = main(".pagination-bar.library-pagination");
    expect(compareSpecificity(specificity(libraryPagination), specificity(pagination))).toBeGreaterThan(0);
    expectCascadeWinner([pagination, libraryPagination], "margin", libraryPagination, "0");
    expectCascadeWinner([pagination, libraryPagination], "font-size", libraryPagination, "12px");
    const paginationTrigger = main(".pagination-bar .app-select__trigger");
    const libraryTrigger = main(".pagination-bar.library-pagination .app-select__trigger");
    expect(compareSpecificity(specificity(libraryTrigger), specificity(paginationTrigger))).toBeGreaterThan(0);
    expectCascadeWinner([paginationTrigger, libraryTrigger], "height", libraryTrigger, "28px");
    expectCascadeWinner([paginationTrigger, libraryTrigger], "font-size", libraryTrigger, "12px");

    const emptyBase = main(".empty-state");
    const libraryEmpty = main(".empty-state.library-empty");
    expect(compareSpecificity(specificity(libraryEmpty), specificity(emptyBase))).toBeGreaterThan(0);
    expectCascadeWinner([emptyBase, libraryEmpty], "padding", libraryEmpty, "32px 20px");

    const archiveItem = main(".archive-item");
    const archiveFirst = main(".archive-item:first-child");
    expect(compareSpecificity(specificity(archiveFirst), specificity(archiveItem))).toBeGreaterThan(0);
    expectCascadeWinner([archiveItem, archiveFirst], "border-top", archiveFirst, "0");
  });

  it("a11y：CSS specificity 相等时由源码顺序决定胜者", () => {
    const winner = cascadeWinner([".pdf-icon-btn", ".pdf-note-delete"], "width");
    expect(winner?.selector).toBe(".pdf-note-delete");
    expect(specificity(".pdf-note-delete")).toEqual(specificity(".pdf-icon-btn"));
  });
});
