import { describe, expect, it } from "vitest";
import {
  allRules,
  cascadeWinner,
  expectCascadeWinner,
  expectDecls,
  expectDeclsInMedia,
  mainSelector as main,
} from "./helpers";

describe("设置页两栏与卡片布局", () => {
  it(".settings-layout 为 grid 两栏且设置目录 sticky", () => {
    expectDecls(".settings-layout", {
      display: "grid",
      "align-items": "start",
    });
    expectDecls(main(".settings-layout"), {
      "grid-template-columns": "196px minmax(0, 1fr)",
      gap: "32px",
    });
    expectDecls(".settings-nav", {
      position: "sticky",
      display: "flex",
      "flex-direction": "column",
    });
    expectDecls(main(".settings-nav"), {
      top: "16px",
      gap: "12px",
      padding: "4px 0",
      border: "0",
      "border-radius": "0",
      background: "transparent",
    });
    expectDecls(main(".settings-nav-item"), {
      height: "36px",
      padding: "0 10px",
      "border-radius": "var(--ui-radius-sm)",
      background: "transparent",
      color: "var(--muted)",
      "font-size": "13.5px",
      "font-weight": "400",
    });
    expectDecls(main(".settings-nav-item.is-active"), {
      background: "transparent",
      color: "var(--ink)",
      "font-weight": "500",
    });
    expectDecls(main(".settings-nav-icon"), { width: "16px", height: "16px" });
    expectDecls(main(".settings-content"), { gap: "16px" });
    expectDecls(".settings-content", { "min-width": "0" });
  });

  it("设置卡片纵向 flex、内边距、边框与背景", () => {
    expectDecls(".settings-card", { display: "flex", "flex-direction": "column" });
    expectDecls(main(".settings-card"), {
      gap: "14px",
      padding: "18px 20px",
      border: "1px solid var(--line-soft)",
      "border-radius": "var(--ui-radius-lg)",
      background: "var(--paper)",
      "box-shadow": "none",
    });
    expectDecls(".settings-card-head", {
      display: "flex",
      "justify-content": "space-between",
      "flex-wrap": "wrap",
    });
    expectDecls(main(".settings-card-head"), {
      "align-items": "center",
      gap: "8px 12px",
    });
    expectDecls(main(".settings-card-title"), {
      margin: "0",
      color: "var(--ink)",
      "font-size": "14px",
      "font-weight": "500",
      "line-height": "1.4",
    });
    expectDecls(".settings-view .settings-panel", {
      display: "flex",
      "flex-direction": "column",
      padding: "0",
      border: "0",
      "border-radius": "0",
      background: "transparent",
    });
    expectDecls(main(".settings-view .settings-panel"), { gap: "16px" });
  });

  it("采集预设区与引导页共用扁平预设样式，不套用卡片背景", () => {
    expectDecls(".collection-preset-section", {
      display: "flex",
      "flex-direction": "column",
      gap: "10px",
      "min-width": "0",
      "max-width": "100%",
    });
    expectDecls(".collection-preset-section .collector-preset-grid", {
      "max-height": "240px",
    });
  });

  it("设置页分段控件与字段列布局", () => {
    expectDecls(".settings-segmented", { display: "inline-flex" });
    expectDecls(main(".settings-segmented"), {
      "align-self": "flex-start",
      gap: "2px",
      padding: "3px",
      border: "0",
      "border-radius": "var(--ui-radius-md)",
      background: "var(--surface-subtle)",
    });
    expectDecls(".settings-segment", { background: "transparent" });
    expectDecls(main(".settings-segment"), {
      height: "30px",
      padding: "0 14px",
      border: "1px solid transparent",
      "border-radius": "var(--ui-radius-sm)",
      color: "var(--muted)",
      "font-size": "12.5px",
      "font-weight": "400",
    });
    expectDecls(main(".settings-segment.is-active"), {
      "border-color": "var(--line-soft)",
      background: "var(--paper)",
      color: "var(--ink)",
      "font-weight": "500",
      "box-shadow": "none",
    });
    expectDecls(".settings-panel .settings-field", {
      display: "flex",
      "flex-direction": "column",
    });
    expectDecls(main(".settings-panel .settings-field"), {
      gap: "6px",
      color: "var(--muted)",
      "font-size": "12px",
      "font-weight": "500",
    });
    expectDecls(".settings-panel .settings-field input", { width: "100%" });
    expectDecls(main(".settings-panel .settings-field input"), {
      height: "36px",
      padding: "0 12px",
      "border-radius": "var(--ui-radius-md)",
      "font-size": "13px",
    });
    expectDecls(".settings-panel label", {
      color: "var(--body)",
      "font-size": "12px",
      "font-weight": "650",
    });
    expectDecls(".settings-field", { "min-width": "0", "max-width": "100%" });
  });

  it("设置页响应式断点：760/560/390", () => {
    const m760 = "max-width: 760px";
    expectDeclsInMedia(m760, ".settings-layout", {
      "grid-template-columns": "minmax(0, 1fr)",
      gap: "12px",
    });
    expectDeclsInMedia(m760, ".settings-nav", {
      position: "static",
      "flex-direction": "row",
      "align-items": "center",
      "overflow-x": "auto",
    });
    expectDeclsInMedia(m760, ".settings-nav-list", {
      "flex-direction": "row",
      "flex-wrap": "nowrap",
    });
    expectDeclsInMedia(m760, ".settings-grid-2", {
      "grid-template-columns": "minmax(0, 1fr)",
    });
    expectDeclsInMedia("max-width: 560px", ".settings-card .provider-grid", {
      "grid-template-columns": "minmax(0, 1fr)",
    });
    expectDeclsInMedia("max-width: 390px", ".schedule-times", {
      "grid-template-columns": "1fr",
    });
  });

  it("项目反馈邮箱行保持可换行且复制按钮可见", () => {
    expectDecls(".settings-feedback-row", {
      display: "flex",
      "align-items": "center",
      "flex-wrap": "wrap",
      gap: "8px",
      "min-width": "0",
    });
    expectDecls(".settings-feedback-label", {
      color: "var(--muted)",
      "font-size": "12.5px",
    });
    expectDecls(".settings-feedback-email", {
      padding: "2px 6px",
      "border-radius": "6px",
      background: "var(--surface-subtle)",
      color: "var(--ink)",
      "font-size": "12px",
      "overflow-wrap": "anywhere",
    });
  });

  it("Provider 表单网格、行布局与 key 输入约束", () => {
    expectDecls(".provider-grid", {
      display: "grid",
      "grid-template-columns": "repeat(2, minmax(0, 1fr))",
      gap: "12px 16px",
      "min-width": "0",
      width: "100%",
    });
    expectDecls(main(".provider-grid"), { gap: "12px" });
    expectCascadeWinner([".provider-grid", main(".provider-grid")], "gap", main(".provider-grid"), "12px");
    expectDecls(".provider-row", {
      display: "flex",
      "justify-content": "space-between",
    });
    expectDecls(main(".provider-row"), {
      padding: "12px 14px",
      border: "1px solid var(--line-soft)",
      "border-radius": "var(--ui-radius-md)",
      gap: "8px 12px",
    });
    expectDecls(".provider-main", {
      display: "flex",
      "flex-direction": "column",
      gap: "2px",
      "min-width": "0",
    });
    expectDecls(".provider-key-field", { display: "flex", "align-items": "center", gap: "6px" });
    expectDecls(".settings-card .provider-grid .provider-key-field input", {
      flex: "1 1 0",
      width: "0",
    });
    expectDecls(main(".provider-actions"), { gap: "2px" });
  });
});

describe("推荐设置与归档样式", () => {
  it("偏好输入框/文本域占满宽度且字段为 block", () => {
    expectDecls(main(".pref-input"), {
      display: "block",
      width: "100%",
      height: "36px",
      "min-height": "36px",
      padding: "0 12px",
      border: "1px solid var(--line)",
      "border-radius": "var(--ui-radius-md)",
      "background-color": "var(--input-bg)",
      color: "var(--ink)",
      "font-size": "13px",
      "line-height": "1.5",
    });
    expectDecls(main(".pref-textarea"), {
      display: "block",
      width: "100%",
      height: "auto",
      "min-height": "72px",
      padding: "10px 12px",
      "line-height": "1.65",
      resize: "vertical",
    });
    expectDecls(main(".pref-field"), {
      display: "block",
      margin: "6px 0 0",
      color: "var(--muted)",
      "font-size": "12px",
      "font-weight": "500",
    });
    expectDecls(".pref-line", { "overflow-wrap": "anywhere" });
    expectDecls(main(".pref-line"), {
      margin: "0",
      color: "var(--body)",
      "font-size": "13.5px",
      "line-height": "1.65",
    });
    expectDecls(".pref-ai-row", {
      display: "flex",
      "align-items": "center",
      "flex-wrap": "wrap",
    });
    expectDecls(main(".pref-ai-row"), { "margin-top": "0", gap: "8px 12px", color: "var(--body)", "font-size": "13px" });
    expectDecls(".provider-check", {
      display: "flex",
      "align-items": "center",
      gap: "6px",
      "font-size": "12.5px",
      cursor: "pointer",
    });
    expectDecls(main(".pref-ai-row .provider-check"), { "font-size": "13px", color: "var(--body)" });
  });

  it("偏好错误、清空评分与归档删除的危险态", () => {
    expectDecls(main(".pref-line.pref-error"), { color: "var(--red)" });
    expectDecls(main("#clear-ratings"), {
      background: "transparent",
      color: "var(--muted)",
      "text-decoration": "none",
    });
    expectDecls(main("#clear-ratings:hover"), { color: "var(--ink)" });
    expectDecls(main("#clear-ratings.is-armed"), { color: "var(--red)" });
    expectDecls("#clear-ratings", {
      "margin-left": "5px",
      padding: "0",
      border: "0",
      "font-size": "12px",
    });
    expectDecls(".pref-actions #clear-ratings", { "margin-left": "0", "font-size": "12.5px" });
    expectDecls(main(".archive-actions .archive-delete"), { color: "var(--muted)" });
    expectDecls(main(".archive-actions .archive-delete:hover"), { color: "var(--red)" });
    expectDecls(main(".archive-actions .archive-delete.is-armed"), { color: "var(--red)" });
  });

  it("归档列表/操作区、偏好操作区布局", () => {
    expectDecls(".archive-list", { "list-style": "none", margin: "0", padding: "0" });
    expectDecls(".archive-item", {
      display: "flex",
      "flex-wrap": "wrap",
      "align-items": "center",
      "justify-content": "space-between",
      gap: "6px 12px",
    });
    expectDecls(main(".archive-item"), {
      padding: "10px 0",
      "border-top": "1px solid var(--line-soft)",
    });
    expectDecls(".archive-item:first-child", { "border-top": "0" });
    expectDecls(".archive-main", { display: "flex", "flex-direction": "column", gap: "1px" });
    expectDecls(".archive-actions", { display: "flex", "flex-wrap": "wrap" });
    expectDecls(main(".archive-actions"), { gap: "2px" });
    expectDecls(".provider-actions", { display: "flex", "flex-wrap": "wrap" });
    expectDecls(".pref-actions", {
      display: "flex",
      "align-items": "center",
      "flex-wrap": "wrap",
    });
    expectDecls(main(".pref-actions"), { margin: "4px 0 0", gap: "8px" });
    expectDecls(".settings-actions", {
      display: "flex",
      "align-items": "center",
      "flex-wrap": "wrap",
    });
    expectDecls(main(".settings-actions"), { gap: "8px", "margin-top": "2px" });
  });

  it("推荐视图分段、分组标题、摘要/解读折叠与收藏工具", () => {
    expectDecls(".view-tab", {
      background: "transparent",
      "line-height": "1.6",
      "white-space": "nowrap",
    });
    expectDecls(".tab-count", { "font-weight": "500" });
    expectDecls(".rec-group-title", {
      margin: "0",
      padding: "0 2px",
      color: "var(--muted)",
      "font-size": "13px",
      "font-weight": "650",
      "line-height": "1.6",
    });
    expectDecls("#recommend-view .recommend-groups", { "margin-top": "12px" });
    expectDecls("#recommend-view .recommend-group + .recommend-group", { "margin-top": "22px" });
    expectDecls("#recommend-view .recommend-group .paper-list", { "margin-top": "8px" });
    expectDecls("#recommend-view .paper-list", { "margin-top": "12px" });
    expectDecls("#favorites-view .paper-list", { "margin-top": "12px" });
    expectDecls(".favorite-tool-row", {
      display: "flex",
      "align-items": "center",
      "flex-wrap": "wrap",
      gap: "2px 4px",
    });
    expectDecls(".favorite-note", { display: "block", width: "100%" });
    expectDecls(".favorite-note-actions", {
      display: "flex",
      "align-items": "center",
      "flex-wrap": "wrap",
      gap: "4px 10px",
    });
    expectDecls(main(".favorite-note"), {
      "margin-top": "6px",
      background: "var(--surface-subtle)",
      "border-color": "transparent",
    });
    expectDecls(main(".favorite-note:focus"), {
      background: "var(--input-bg)",
      "border-color": "var(--ink)",
    });
    expectDecls(".abstract-text", {
      display: "-webkit-box",
      "-webkit-box-orient": "vertical",
      "-webkit-line-clamp": "6",
      overflow: "hidden",
    });
    expectDecls(".abstract-text.is-expanded", {
      display: "inline",
      overflow: "visible",
      "-webkit-line-clamp": "unset",
    });
    expectDecls(".abstract-actions", {
      display: "flex",
      "align-items": "center",
      "flex-wrap": "wrap",
      gap: "2px 4px",
      "margin-top": "1px",
    });
    expectDecls(".insight-points", {
      display: "-webkit-box",
      "-webkit-box-orient": "vertical",
      "-webkit-line-clamp": "6",
      overflow: "hidden",
    });
    expectDecls(".insight-points.is-expanded", {
      display: "block",
      overflow: "visible",
      "-webkit-line-clamp": "unset",
    });
    expectDecls(".fav-btn", {
      "--icon-hover-color": "var(--fav-hover)",
      "--icon-hover-bg": "var(--amber-soft)",
    });
    expectDecls(".fav-btn.is-favorite .icon-svg svg", { fill: "currentColor" });
  });

  it("采集时间与调度/路径编辑区基础布局", () => {
    expectDecls(".schedule-times", {
      display: "grid",
      "grid-template-columns": "repeat(auto-fill, minmax(150px, 1fr))",
    });
    expectDecls(".schedule-row", {
      display: "flex",
      "align-items": "center",
    });
    expectDecls(main(".schedule-row"), { gap: "6px" });
    expectDecls(".schedule-row input[type=\"time\"]", { flex: "1", "min-width": "0" });
    expectDecls(".settings-path-picker", { display: "flex", "align-items": "center" });
    expectDecls(main(".settings-path-picker"), { gap: "8px" });
    expectDecls(".settings-path code", {
      display: "block",
      "white-space": "normal",
    });
    expectDecls(main(".settings-path code"), {
      width: "100%",
      padding: "10px 12px",
      border: "0",
      "border-radius": "var(--ui-radius-md)",
      background: "var(--surface-subtle)",
      color: "var(--body)",
      "font-size": "12.5px",
      "line-height": "1.6",
    });
    expectDecls(".settings-picked-path", { flex: "1 1 100%", margin: "0" });
    expectDecls(".settings-picked-path code", {
      display: "inline",
      padding: "1px 4px",
      border: "0",
      background: "var(--surface-subtle)",
      "font-size": "12px",
      "overflow-wrap": "anywhere",
      "word-break": "break-all",
    });
  });
});

describe("论文卡片、论文池与收藏列表样式", () => {
  it("卡片列表容器与单卡片分隔/内边距", () => {
    expectDecls(main(".paper-list"), {
      "margin-top": "14px",
      border: "1px solid var(--line-soft)",
      "border-radius": "var(--ui-radius-lg)",
      background: "var(--paper)",
      overflow: "hidden",
      "box-shadow": "none",
    });
    expectDecls(main(".paper-entry"), {
      padding: "22px 24px 18px",
      "border-top": "1px solid var(--line-soft)",
      background: "transparent",
    });
    expectDecls(main(".paper-entry:first-child"), { "border-top": "0" });
    expectDecls(".entry-head", {
      display: "flex",
      "flex-wrap": "wrap",
      "justify-content": "space-between",
    });
    expectDecls(main(".entry-head"), { "align-items": "center", gap: "6px 12px" });
    expectDecls(".entry-meta", {
      display: "flex",
      "flex-wrap": "wrap",
      "line-height": "1.65",
    });
    expectDecls(main(".entry-meta"), { "align-items": "center", gap: "4px", color: "var(--muted)", "font-size": "12px" });
  });

  it("论文标题、元信息链接与标签行", () => {
    expectDecls(".entry-title", { "overflow-wrap": "anywhere" });
    expectDecls(main(".entry-title"), {
      margin: "8px 0 12px",
      color: "var(--ink)",
      "font-size": "17.5px",
      "font-weight": "500",
      "line-height": "1.55",
      "letter-spacing": "-0.006em",
    });
    expectDecls(main(".entry-title a"), { color: "inherit", "text-decoration": "none" });
    expectDecls(".entry-title .title-external-icon", {
      display: "inline-flex",
      width: "14px",
      height: "14px",
      "margin-left": "4px",
      "vertical-align": "-1px",
    });
    expectDecls(main(".entry-title .title-external-icon"), {
      opacity: "0.35",
      transform: "none",
      color: "var(--muted)",
    });
    expectDecls(main(".entry-link"), {
      display: "inline-flex",
      "align-items": "center",
      margin: "0",
      padding: "1px 5px",
      border: "0",
      "border-radius": "6px",
      background: "transparent",
      color: "var(--muted)",
      "font-size": "12px",
      "font-weight": "400",
      "line-height": "1.5",
      "text-decoration": "none",
    });
    expectDecls(main(".entry-link.is-journal"), { color: "var(--blue)", "font-weight": "500" });
    expectDecls(main(".entry-link.is-date"), { color: "var(--muted)" });
    expectDecls(main(".entry-link:hover"), {
      background: "var(--surface-hover)",
      color: "var(--ink)",
      "text-decoration": "none",
    });
    expectDecls(".entry-tags", {
      display: "flex",
      "flex-wrap": "wrap",
      "align-items": "center",
      "line-height": "1.65",
    });
    expectDecls(main(".entry-tags"), { gap: "4px", color: "var(--muted)", "font-size": "11.5px" });
    expectDecls(".entry-tag-btn", {
      display: "inline-flex",
      "align-items": "center",
      "max-width": "15em",
      border: "0",
      background: "transparent",
      "font": "inherit",
      "line-height": "inherit",
    });
    expectDecls(main(".entry-tag-btn"), {
      padding: "2px 6px",
      "border-radius": "6px",
      color: "var(--muted)",
    });
    expectDecls(".entry-tag-btn > span", {
      overflow: "hidden",
      "text-overflow": "ellipsis",
      "white-space": "nowrap",
    });
  });

  it("论文卡片标题操作默认隐藏，卡片悬停或键盘聚焦时显示", () => {
    expectDecls(".entry-title-actions", {
      opacity: "0",
      "pointer-events": "none",
    });
    expectDecls(".paper-entry:hover .entry-title-actions", {
      opacity: "1",
      "pointer-events": "auto",
    });
    expectDecls(".paper-entry:focus-within .entry-title-actions", {
      opacity: "1",
      "pointer-events": "auto",
    });
    expectDeclsInMedia("hover: none", ".entry-title-actions", {
      opacity: "1",
      "pointer-events": "auto",
    });
  });

  it("摘要/方法/贡献行 grid 与中英文列宽", () => {
    expectDecls(".entry-line", { display: "grid" });
    expectDecls(main(".entry-line"), {
      "grid-template-columns": "2.75em minmax(0, 1fr)",
      gap: "10px",
      margin: "0 0 7px",
      color: "var(--body)",
      "font-size": "13.5px",
      "line-height": "1.75",
    });
    expectDecls('html[data-language="en-US"]:not(.onboarding-window-mode) .entry-line', {
      "grid-template-columns": "4.4em minmax(0, 1fr)",
    });
    expectDecls(".entry-label", { "white-space": "nowrap" });
    expectDecls(main(".entry-label"), {
      "padding-top": "2px",
      color: "var(--muted)",
      "font-size": "11px",
      "font-weight": "500",
      "letter-spacing": "0.06em",
    });
    expectDecls(main(".entry-label.is-contribution"), { color: "var(--contribution)" });
    expectDecls(".entry-text", { "min-width": "0", "overflow-wrap": "anywhere" });
  });

  it("匹配度与维度标签样式", () => {
    expectDecls(main(".entry-fit"), {
      display: "flex",
      "flex-wrap": "wrap",
      "align-items": "baseline",
      gap: "4px 10px",
      margin: "0 0 10px",
      padding: "8px 12px",
      border: "0",
      "border-radius": "var(--ui-radius-md)",
      background: "var(--surface-subtle)",
      color: "var(--muted)",
      "font-size": "12px",
      "line-height": "1.6",
    });
    expectDecls(main(".entry-fit .fit-score"), { color: "var(--ink)", "font-weight": "500" });
    expectDecls(main(".entry-fit.is-negative .fit-score"), { color: "var(--red)" });
    expectDecls(".fit-dimensions", { display: "flex", "flex-wrap": "wrap" });
    expectDecls(main(".fit-dimensions"), { gap: "5px", margin: "0 0 10px" });
    expectDecls(".fit-dimension", { display: "inline-flex", "align-items": "baseline" });
    expectDecls(main(".fit-dimension"), {
      gap: "4px",
      padding: "2px 8px",
      border: "1px solid var(--line-soft)",
      "border-radius": "var(--ui-radius-pill)",
      background: "transparent",
      color: "var(--muted)",
      "font-size": "11px",
      "line-height": "1.6",
    });
    expectDecls(".fit-dimension .fit-dim-label", { "white-space": "nowrap" });
    expectDecls(main(".fit-dimension strong"), { color: "var(--ink)", "font-weight": "500" });
    expectDecls(main(".fit-dimension.is-negative strong"), { color: "var(--red)" });
    expectDecls(".entry-fit .fit-score", { "white-space": "nowrap" });
  });

  it("评分小花按钮与填充态", () => {
    expectDecls(".entry-rate", {
      display: "inline-flex",
      flex: "none",
      "align-items": "center",
      "min-height": "24px",
    });
    expectDecls(".rate-toggle", {
      display: "inline-flex",
      "align-items": "center",
      "justify-content": "center",
      gap: "1px",
      "min-height": "24px",
      padding: "2px 3px",
      border: "0",
      "border-radius": "6px",
      background: "transparent",
      cursor: "pointer",
    });
    expectDecls(".rate-flower-btn", {
      display: "inline-flex",
      "align-items": "center",
      "justify-content": "center",
      width: "26px",
      height: "26px",
      padding: "2px",
      border: "0",
      "border-radius": "50%",
      background: "transparent",
    });
    expectDecls(".rate-flower", {
      display: "block",
      width: "18px",
      height: "18px",
      flex: "none",
      overflow: "visible",
    });
    expectDecls(".flower-petal", {
      fill: "transparent",
      stroke: "var(--flower-red)",
      "stroke-width": "1.6",
    });
    expectDecls(".flower-center", {
      fill: "var(--paper)",
      stroke: "var(--flower-red)",
      "stroke-width": "1.5",
    });
    expectDecls(".is-filled .flower-petal", {
      fill: "var(--flower-red)",
      stroke: "var(--flower-red-deep)",
    });
    expectDecls(".is-filled .flower-center", {
      fill: "var(--flower-yellow)",
      stroke: "var(--flower-red-deep)",
    });
  });

  it("卡片底部操作区、工具区与收藏工具", () => {
    expectDecls(".entry-actions", {
      display: "flex",
      "flex-wrap": "wrap",
      "align-items": "center",
      "justify-content": "space-between",
    });
    expectDecls(main(".entry-actions"), {
      gap: "8px 12px",
      "margin-top": "12px",
      "padding-top": "12px",
      "border-top": "1px solid var(--line-soft)",
    });
    expectDecls(".entry-tools", {
      display: "flex",
      "flex-wrap": "wrap",
      "align-items": "center",
      "margin-left": "auto",
    });
    expectDecls(main(".entry-tools"), { gap: "2px" });
    expectDecls(main(".favorite-tools"), {
      "margin-top": "12px",
      "padding-top": "12px",
      "border-top": "1px solid var(--line-soft)",
    });
    expectDecls(".paper-send-btn", {
      display: "inline-flex",
      flex: "none",
      "align-items": "center",
      "justify-content": "center",
      gap: "0",
      width: "28px",
      height: "28px",
      padding: "0",
      border: "0",
      "border-radius": "6px",
      background: "transparent",
      color: "var(--muted)",
      cursor: "pointer",
    });
    expectDecls('.paper-send-btn[aria-disabled="true"]', {
      cursor: "default",
      opacity: "0.72",
    });
    expectDecls('.paper-send-btn[aria-disabled="true"]:hover', {
      background: "transparent",
      color: "var(--muted)",
    });
  });

  it("工具条、筛选 chip、标题与空态契约", () => {
    expectDecls(main(".controls"), {
      padding: "12px",
      border: "1px solid var(--line-soft)",
      "border-radius": "var(--ui-radius-lg)",
      background: "var(--paper)",
      "box-shadow": "none",
    });
    expectDecls(".control-row", {
      display: "flex",
      "align-items": "center",
      "flex-wrap": "wrap",
    });
    expectDecls(main(".control-row"), { gap: "8px" });
    expectDecls(".search-wrap", { flex: "1 1 260px", "min-width": "0" });
    expectDecls("#search-input", { width: "100%" });
    expectDecls(main("#search-input"), { height: "36px" });
    expectDecls(main(".keyword-filter"), {
      display: "flex",
      "align-items": "center",
      "flex-wrap": "wrap",
      gap: "6px",
      "margin-top": "10px",
      "padding-top": "10px",
      "border-top": "1px solid var(--line-soft)",
      color: "var(--muted)",
      "font-size": "12px",
    });
    expectDecls(".keyword-filter-chip", { "overflow-wrap": "anywhere" });
    expectDecls(main(".keyword-filter-chip"), {
      padding: "0",
      border: "0",
      "border-radius": "0",
      background: "transparent",
      color: "var(--ink)",
      "font-weight": "500",
    });
    expectDecls(main(".pool-keyword-add-btn"), {
      width: "24px",
      height: "24px",
      opacity: "0",
      "pointer-events": "none",
    });
    expectDecls(main(".keyword-filter:hover .pool-keyword-add-btn"), {
      opacity: "1",
      "pointer-events": "auto",
    });
    expectDecls(main(".keyword-filter:focus-within .pool-keyword-add-btn"), {
      opacity: "1",
      "pointer-events": "auto",
    });
    expectDecls(main(".keyword-filter .pool-keyword-add-btn:disabled"), {
      cursor: "default",
      opacity: "0.32",
    });
    expectDeclsInMedia("hover: none", main(".keyword-filter .pool-keyword-add-btn"), {
      opacity: "1",
      "pointer-events": "auto",
    });
    expectDecls(main(".view-head"), {
      display: "flex",
      "align-items": "center",
      "justify-content": "space-between",
      "flex-wrap": "wrap",
      gap: "12px 20px",
      margin: "0 0 14px",
    });
    expectDecls(main(".view-head > div"), {
      display: "flex",
      "flex-direction": "column",
      gap: "10px",
      "min-width": "0",
    });
    expectDecls(main(".section-title"), {
      margin: "0",
      color: "var(--ink)",
      "font-size": "22px",
      "font-weight": "500",
      "line-height": "1.3",
      "letter-spacing": "-0.015em",
    });
    expectDecls(".empty-state", { "text-align": "center" });
    expectDecls(main(".empty-state"), {
      padding: "56px 24px",
      color: "var(--muted)",
    });
    expectDecls(main(".empty-state p"), {
      "max-width": "420px",
      "font-size": "13.5px",
      "line-height": "1.7",
    });
    expectDecls(main(".empty-state .empty-title"), {
      "margin-bottom": "8px",
      color: "var(--ink)",
      "font-size": "16px",
      "font-weight": "500",
    });
  });

  it("设置页输入框 hover 规则不会把 AI 功能复选框撑成块级白条", () => {
    const bad = allRules.filter((rule) => (
      /\.settings-panel input:hover\b/.test(rule.selector)
      || (
        rule.selector.includes(".ai-feature-toggle input")
        && rule.selector.includes(":hover")
        && (rule.declarations.get("display") === "block" || rule.declarations.get("width") === "100%")
      )
    ));
    expect(bad).toEqual([]);
    expectDecls(main(".ai-feature-toggle input"), {
      width: "16px",
      height: "16px",
      background: "transparent",
    });
    expectDecls(main(".pref-input"), { display: "block", width: "100%" });
  });
});
