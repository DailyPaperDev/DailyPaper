import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { expectCascadeWinner, expectDecls, expectDeclsInMedia, mainSelector, rootDir } from "./helpers";

describe("共享图标按钮与弹窗", () => {
  it(".icon-btn 具备内联居中重置与默认 30px 尺寸", () => {
    expectDecls(".icon-btn", {
      position: "relative",
      display: "inline-flex",
      "align-items": "center",
      "justify-content": "center",
      flex: "none",
      padding: "0",
      border: "0",
      background: "transparent",
      "line-height": "1",
      "text-decoration": "none",
    });
    expectDecls(mainSelector(".icon-btn"), {
      width: "30px",
      height: "30px",
      "border-radius": "var(--ui-radius-sm)",
      color: "var(--muted)",
    });
    expectDecls(".icon-btn:disabled", {
      cursor: "not-allowed",
      opacity: "0.5",
    });
    const hover = mainSelector(".icon-btn:hover");
    expectDecls(hover, {
      background: "var(--icon-hover-bg, var(--surface-hover))",
      color: "var(--icon-hover-color, var(--ink))",
    });
  });

  it("Library 详情链接静止态使用彩色图标 token 并保留 hover 规则", () => {
    const link = mainSelector(
      '.library-details-links .icon-btn[class*="icon-color-"]:not(.icon-color-action)',
    );
    expectDecls(link, { color: "var(--icon-hover-color, var(--muted))" });
    expectCascadeWinner(
      [mainSelector(".icon-btn"), link],
      "color",
      link,
      "var(--icon-hover-color, var(--muted))",
    );
  });

  it("AppModal 遮罩固定居中、对话框宽度与内边距契约", () => {
    const overlay = mainSelector(".app-modal-overlay");
    expectDecls(overlay, {
      position: "fixed",
      inset: "0",
      "z-index": "200",
      display: "flex",
      "align-items": "center",
      "justify-content": "center",
      padding: "24px",
      background: "rgba(0, 0, 0, 0.42)",
    });
    const dialog = mainSelector(".app-modal-dialog");
    expectDecls(dialog, {
      "box-sizing": "border-box",
      width: "min(420px, 100%)",
      "max-width": "calc(100vw - 48px)",
      padding: "16px 18px 14px",
      border: "1px solid var(--line-strong)",
      "border-radius": "12px",
      background: "var(--paper)",
      color: "var(--body)",
    });
    expectDecls(mainSelector(".app-modal-head"), {
      display: "flex",
      "align-items": "center",
      "justify-content": "space-between",
      gap: "10px",
      "margin-bottom": "8px",
    });
    expectDecls(mainSelector(".app-modal-head h2"), {
      margin: "0",
      color: "var(--ink)",
      "font-size": "15px",
      "font-weight": "650",
      "line-height": "1.4",
    });
    expectDecls(mainSelector(".app-modal-actions"), {
      display: "flex",
      "justify-content": "flex-end",
      gap: "8px",
      "margin-top": "16px",
    });
    expectDecls(mainSelector(".app-modal-close"), {
      flex: "none",
      width: "28px",
      height: "28px",
      "border-radius": "6px",
    });
    expectCascadeWinner(
      [mainSelector(".icon-btn"), mainSelector(".app-modal-close")],
      "width",
      mainSelector(".app-modal-close"),
      "28px",
    );
  });

  it("确认弹窗按钮与危险操作样式", () => {
    const btn = mainSelector(".confirm-dialog-btn");
    expectDecls(btn, {
      display: "inline-flex",
      "align-items": "center",
      "justify-content": "center",
      "min-width": "72px",
      height: "32px",
      padding: "0 13px",
      border: "1px solid var(--line)",
      "border-radius": "8px",
      background: "var(--paper)",
      color: "var(--body)",
      "font-size": "12.5px",
      "font-weight": "500",
    });
    expectDecls(mainSelector(".confirm-dialog-accept"), {
      "border-color": "transparent",
      background: "var(--ink)",
      color: "var(--paper)",
    });
    expectDecls(mainSelector(".confirm-dialog-accept.is-danger"), {
      background: "var(--red)",
      color: "#fff",
    });
    expectDecls(':root[data-theme="dark"] .confirm-dialog-accept.is-danger', {
      background: "#c9554b",
    });
  });

  it("通用右键菜单 fixed 定位、滚动与阴影", () => {
    const menu = mainSelector(".context-menu");
    expectDecls(menu, {
      position: "fixed",
      "z-index": "75",
      display: "flex",
      "flex-direction": "column",
      gap: "1px",
      "box-sizing": "border-box",
      "max-height": "min(320px, calc(100vh - 16px))",
      padding: "5px",
      "overflow-y": "auto",
      border: "1px solid var(--line-strong)",
      "border-radius": "9px",
      background: "var(--paper)",
    });
  });
});

describe("AppSwitch 与 ToggleRow", () => {
  it("AppSwitch 为 40×24 轨道与 18px 圆点", () => {
    expectDecls(".app-switch", {
      position: "relative",
      display: "inline-flex",
      "align-items": "center",
      flex: "none",
      gap: "8px",
    });
    expectDecls(".app-switch input", {
      position: "absolute",
      top: "0",
      left: "0",
      "z-index": "1",
      width: "40px",
      height: "24px",
      margin: "0",
      padding: "0",
      opacity: "0",
      cursor: "pointer",
    });
    expectDecls(".app-switch-track", {
      position: "relative",
      display: "block",
      flex: "none",
      width: "40px",
      height: "24px",
      "border-radius": "var(--ui-radius-pill)",
      background: "var(--line-control)",
    });
    expectDecls(".app-switch-track::after", {
      content: '""',
      position: "absolute",
      top: "3px",
      left: "3px",
      width: "18px",
      height: "18px",
      border: "1px solid var(--line-soft)",
      "border-radius": "50%",
      background: "var(--paper)",
      "box-sizing": "border-box",
    });
    expectDecls(".app-switch input:checked + .app-switch-track", {
      background: "var(--ink)",
    });
    expectDecls(".app-switch input:checked + .app-switch-track::after", {
      transform: "translateX(16px)",
    });
    expectDecls(".app-switch input:focus-visible + .app-switch-track", {
      outline: "2px solid var(--focus-ring)",
      "outline-offset": "2px",
    });
    expectDecls(".app-switch input:disabled", { cursor: "not-allowed" });
    expectDecls(".app-switch input:disabled + .app-switch-track", { opacity: "0.45" });
    expectDecls(".app-switch-label", {
      color: "var(--body)",
      "font-size": "13px",
      cursor: "pointer",
    });
    expectDecls(':root[data-theme="dark"] .app-switch-track::after', {
      background: "var(--ink)",
    });
    expectDecls(':root[data-theme="dark"] .app-switch input:checked + .app-switch-track::after', {
      background: "var(--paper)",
    });
  });

  it(".settings-row-toggle 为左右分布的 label 行", () => {
    expectDecls(".settings-row-toggle", {
      display: "flex",
      "align-items": "center",
      "justify-content": "space-between",
      gap: "16px",
      cursor: "pointer",
    });
    expectDecls(mainSelector(".settings-row-toggle"), {
      "min-height": "36px",
      padding: "2px 0",
      color: "var(--body)",
      "font-size": "13.5px",
      "font-weight": "400",
    });
    expectDecls(".settings-row-toggle > strong", {
      "min-width": "0",
      "overflow-wrap": "anywhere",
    });
  });
});

describe("分页、进度与自定义下拉", () => {
  it("分页条与分页信息布局", () => {
    expectDecls(".pagination-bar", {
      display: "flex",
      "flex-wrap": "wrap",
      "align-items": "center",
    });
    expectDecls(mainSelector(".pagination-bar"), {
      gap: "8px",
      margin: "12px 0 14px",
      color: "var(--muted)",
      "font-size": "12.5px",
    });
    expectDecls(".pagination-info", { "margin-right": "auto" });
    expectDecls(mainSelector(".pagination-info"), {
      color: "var(--faint)",
      "font-size": "12px",
    });
    expectDecls(".pagination-size", { color: "var(--muted)" });
    expectDecls(".view-head + .controls", { "margin-top": "10px" });
  });

  it("采集进度条纵向布局与进度/来源状态", () => {
    expectDecls(".collection-progress", {
      display: "flex",
      "flex-direction": "column",
      gap: "6px",
      "max-width": "520px",
      margin: "10px auto 0",
      "text-align": "left",
    });
    expectDecls(".progress-meta", {
      display: "flex",
      "align-items": "baseline",
      "justify-content": "space-between",
      gap: "10px",
      color: "var(--muted)",
      "font-size": "12px",
      "line-height": "1.6",
    });
    expectDecls(".progress-track", {
      height: "5px",
      overflow: "hidden",
      "border-radius": "3px",
      background: "var(--progress-track)",
    });
    expectDecls(".progress-fill", {
      width: "0",
      height: "100%",
      "border-radius": "3px",
      background: "var(--accent)",
    });
    expectDecls(".progress-fill.is-error", { background: "var(--red)" });
    expectDecls(".progress-sources", {
      display: "flex",
      "flex-direction": "column",
      gap: "2px",
      margin: "0",
      padding: "0",
      "list-style": "none",
      color: "var(--muted)",
      "font-size": "11.5px",
      "line-height": "1.6",
    });
    expectDecls(".progress-sources li.is-failed", { color: "var(--red)" });
  });

  it(".app-select 相对定位、触发器、菜单与选中态", () => {
    expectDecls(".app-select", {
      position: "relative",
      display: "inline-grid",
      "grid-template-columns": "minmax(0, 1fr)",
      "min-width": "0",
      "max-width": "100%",
    });
    const trigger = ".app-select__trigger";
    expectDecls(trigger, {
      display: "flex",
      "align-items": "center",
      "justify-content": "space-between",
      gap: "8px",
      "grid-area": "1 / 1",
      width: "100%",
      "min-width": "0",
      height: "36px",
      padding: "0 10px 0 12px",
      border: "1px solid var(--line)",
      "border-radius": "var(--ui-radius-md, 10px)",
      "background-color": "var(--input-bg)",
      color: "var(--ink)",
      "font-size": "13px",
      "font-weight": "400",
      "line-height": "1.4",
      "text-align": "left",
      cursor: "pointer",
      "box-sizing": "border-box",
    });
    expectDecls(`${trigger}:hover`, { "border-color": "var(--line-strong)" });
    expectDecls(`${trigger}:focus-visible`, {
      "border-color": "var(--ink)",
      outline: "2px solid var(--focus-ring)",
      "outline-offset": "0",
    });
    expectDecls(`${trigger}[aria-expanded="true"]`, { "border-color": "var(--ink)" });
    expectDecls(`${trigger}:disabled`, { opacity: "0.45", cursor: "not-allowed" });
    expectDecls(".app-select__label", {
      "min-width": "0",
      overflow: "hidden",
      "text-overflow": "ellipsis",
      "white-space": "nowrap",
    });
    expectDecls(".app-select__chevron", {
      flex: "none",
      width: "14px",
      height: "14px",
      color: "var(--muted)",
      transition: "transform 0.16s ease",
    });
    expectDecls(`${trigger}[aria-expanded="true"] .app-select__chevron`, {
      transform: "rotate(180deg)",
    });
    expectDecls(".app-select-menu", {
      position: "fixed",
      "z-index": "3000",
      display: "flex",
      "flex-direction": "column",
      gap: "2px",
      padding: "4px",
      "overflow-y": "auto",
      "overscroll-behavior": "contain",
      border: "1px solid var(--line-strong)",
      "border-radius": "var(--ui-radius-md, 10px)",
      background: "var(--paper)",
      color: "var(--body)",
      "box-sizing": "border-box",
    });
    expectDecls(".app-select-option", {
      display: "flex",
      "align-items": "center",
      "justify-content": "space-between",
      gap: "8px",
      flex: "none",
      width: "100%",
      "min-height": "32px",
      padding: "0 9px",
      border: "0",
      "border-radius": "6px",
      background: "transparent",
      color: "var(--body)",
      "font-size": "13px",
      "font-weight": "400",
      "text-align": "left",
      cursor: "pointer",
    });
    expectDecls(".app-select-option:hover", {
      background: "var(--surface-hover)",
      color: "var(--ink)",
    });
    expectDecls(".app-select-option.is-selected", {
      color: "var(--ink)",
      "font-weight": "500",
    });
    expectDecls(".app-select-check", {
      flex: "none",
      width: "14px",
      height: "14px",
      color: "var(--blue)",
    });
  });

  it("AppSelect 在不同工具栏/分页场景的宽度与尺寸约束", () => {
    expectDecls(".view-tools .app-select.is-date-select", { "min-width": "176px" });
    expectDecls(".view-tools .app-select.is-page-size", { "min-width": "108px" });
    expectDecls(".pagination-bar .app-select.is-page-size.is-compact", { "min-width": "84px" });
    expectDecls(".pagination-bar .app-select__trigger", {
      height: "30px",
      padding: "0 8px 0 10px",
      "border-radius": "8px",
      "font-size": "12.5px",
    });
    expectDecls(".pagination-bar .app-select__chevron", { width: "13px", height: "13px" });
    expectDecls(".control-row .app-select.is-run", { width: "205px", "max-width": "100%" });
    expectDecls(".control-row .app-select.is-journal", { width: "210px", "max-width": "100%" });
    expectDecls(".control-row .app-select.is-sort", { width: "190px", "max-width": "100%" });
    expectDecls(".provider-grid .app-select", { width: "100%" });
  });
});

describe("Tooltip / Toast / BackToTop / 共享复选框", () => {
  it("Tooltip 默认隐藏并可显示", () => {
    expectDecls(".app-tooltip", {
      position: "fixed",
      "z-index": "100",
      "max-width": "min(250px, calc(100vw - 16px))",
      "line-height": "1.55",
      "text-align": "left",
      "overflow-wrap": "anywhere",
      "pointer-events": "none",
      opacity: "0",
      visibility: "hidden",
      transform: "translateY(2px)",
    });
    expectDecls(".app-tooltip.is-visible", {
      opacity: "1",
      visibility: "visible",
      transform: "translateY(0)",
    });
    expectDecls(mainSelector(".app-tooltip"), {
      padding: "6px 9px",
      border: "1px solid transparent",
      "border-radius": "var(--ui-radius-sm)",
      background: "var(--tooltip-bg)",
      color: "var(--tooltip-ink)",
      "font-size": "11.5px",
      "font-weight": "400",
      "box-shadow": "none",
    });
  });

  it("Toast 固定在底部居中且支持显示/错误态", () => {
    expectDecls(".toast", {
      position: "fixed",
      left: "50%",
      bottom: "20px",
      "z-index": "20",
      "max-width": "calc(100vw - 32px)",
      "line-height": "1.6",
      opacity: "0",
      "pointer-events": "none",
      transform: "translate(-50%, 8px)",
      transition: "opacity 0.16s ease, transform 0.16s ease",
    });
    expectDecls(".toast.is-visible", {
      opacity: "1",
      transform: "translate(-50%, 0)",
    });
    expectDecls(mainSelector(".toast"), {
      padding: "9px 14px",
      border: "1px solid var(--toast-border)",
      "border-radius": "var(--ui-radius-md)",
      background: "var(--toast-bg)",
      color: "var(--tooltip-ink)",
      "font-size": "12.5px",
      "font-weight": "400",
      "box-shadow": "none",
    });
    expectDecls(mainSelector(".toast.is-error"), {
      "border-color": "var(--toast-error-border)",
      background: "var(--toast-error-bg)",
      color: "#ffd9d5",
    });
  });

  it("BackToTop 固定在右下角且为 36px 圆形按钮", () => {
    expectDecls(".back-to-top", { position: "fixed", "z-index": "25" });
    expectDecls(mainSelector(".back-to-top"), {
      width: "36px",
      height: "36px",
      border: "1px solid var(--line)",
      "border-radius": "var(--ui-radius-pill)",
      background: "var(--paper)",
      color: "var(--muted)",
      "box-shadow": "none",
    });
    expectDecls("html .back-to-top", { right: "28px", bottom: "28px" });
    expectDecls(".back-to-top .icon-svg", { width: "18px", height: "18px" });
  });

  it("共享复选框 16px、自定义勾选及深色主题对勾", () => {
    const selectors = [
      ".provider-check input",
      ".ai-feature-toggle input",
      ".collector-journal-item input",
    ];
    for (const base of selectors) {
      expectDecls(mainSelector(base), {
        position: "relative",
        flex: "none",
        width: "16px",
        height: "16px",
        margin: "0",
        border: "1.5px solid var(--line-strong)",
        "border-radius": "5px",
        background: "transparent",
        appearance: "none",
        cursor: "pointer",
      });
      expectDecls(mainSelector(base + ":checked"), {
        "border-color": "var(--ink)",
        background: "var(--ink)",
      });
      expectDecls(mainSelector(base + ":checked::after"), {
        content: '""',
        position: "absolute",
        inset: "0",
        width: "11px",
        height: "11px",
        margin: "auto",
        border: "0",
        transform: "none",
      });
    }
    expectDecls(
      mainSelector(".provider-check input:checked::after"),
      { background: `url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='24' height='24' viewBox='0 0 24 24'%3E%3Cpath d='M20 6 9 17l-5-5' fill='none' stroke='%23fffdf8' stroke-width='3' stroke-linecap='round' stroke-linejoin='round'/%3E%3C/svg%3E") center / 11px 11px no-repeat` },
    );
    expectDecls(
      'html:not(.onboarding-window-mode)[data-theme="dark"] .provider-check input:checked::after',
      { "background-image": `url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='24' height='24' viewBox='0 0 24 24'%3E%3Cpath d='M20 6 9 17l-5-5' fill='none' stroke='%231c1d1f' stroke-width='3' stroke-linecap='round' stroke-linejoin='round'/%3E%3C/svg%3E")` },
    );
  });

  it("[hidden] 强制隐藏且 reduced-motion 全局缩短动画", () => {
    expectDecls("[hidden]", { display: "none !important" });
    expectDeclsInMedia("prefers-reduced-motion: reduce", "html", {
      "scroll-behavior": "auto",
    });
    for (const selector of ["*", "*::before", "*::after"]) {
      expectDeclsInMedia("prefers-reduced-motion: reduce", selector, {
        "animation-duration": "0.01ms !important",
        "animation-iteration-count": "1 !important",
        "transition-duration": "0.01ms !important",
      });
    }
  });
});

describe("CollectRangePicker 共享样式", () => {
  it("纵向布局、模式切换与 chip 激活态", () => {
    expectDecls(".collect-range", {
      display: "flex",
      "flex-direction": "column",
      gap: "10px",
      "min-width": "0",
      color: "var(--cr-body)",
      "--cr-danger": "var(--red)",
      "--cr-focus": "var(--accent)",
      "--cr-focus-width": "2px",
    });
    expectDecls(".collect-range-modes", {
      display: "inline-flex",
      gap: "2px",
      padding: "3px",
      "border-radius": "var(--ui-radius-md, 10px)",
      background: "var(--cr-subtle)",
    });
    expectDecls(".collect-range-mode", {
      height: "30px",
      padding: "0 13px",
      border: "1px solid transparent",
      "border-radius": "var(--ui-radius-sm, 8px)",
      background: "transparent",
      color: "var(--cr-muted)",
      "font-size": "12.5px",
      "line-height": "1",
    });
    expectDecls(".collect-range-mode.is-active", {
      "border-color": "var(--cr-line-soft)",
      background: "var(--cr-paper)",
      color: "var(--cr-ink)",
      "font-weight": "500",
    });
    expectDecls(".collect-range-chip", {
      height: "30px",
      padding: "0 12px",
      "border-radius": "999px",
      "font-size": "12.5px",
      "line-height": "1",
    });
    expectDecls(".collect-range-chip.is-active", {
      "border-color": "var(--cr-line)",
      background: "var(--cr-subtle)",
      color: "var(--cr-ink)",
      "font-weight": "var(--cr-chip-weight)",
    });
    expectDecls(".collect-range-summary.is-error", { color: "var(--cr-danger)" });
    expectDecls(".collect-range-days-input", {
      width: "78px",
      height: "32px",
      padding: "0 8px",
      "text-align": "center",
    });
    expectDecls(".collect-range-date input", {
      width: "100%",
      height: "34px",
      "min-width": "0",
      padding: "0 10px",
    });
  });
});

describe("AI Provider 设置主题契约", () => {
  const files = [
    "src/components/settings/AiProviderEditor.vue",
    "src/components/settings/AiProvidersSection.vue",
    "src/components/settings/ProviderModelDiscovery.vue",
    "src/components/settings/ProviderModelList.vue",
    "src/components/settings/ProviderForm.vue",
    "src/components/settings/SettingsFoldSection.vue",
  ];

  it("只使用 DailyPaper 主题令牌，不引入 DeepSeek 变量或硬编码颜色", () => {
    for (const file of files) {
      const source = readFileSync(resolve(rootDir, file), "utf8");
      expect(source, file).not.toMatch(/--dsw-/);
      expect(source, file).not.toMatch(/#[0-9a-f]{3,8}\b/i);
      expect(source, file).not.toMatch(/\b(?:rgb|rgba|hsl|hsla)\(/i);
    }
  });

  it("Provider 状态、容器与操作继续复用 DailyPaper 语义色", () => {
    const providers = readFileSync(resolve(rootDir, "src/components/settings/AiProvidersSection.vue"), "utf8");
    expect(providers).toContain("var(--green)");
    expect(providers).toContain("var(--surface-subtle)");
    expect(providers).toContain("var(--red-soft)");
    expect(providers).toContain("var(--red)");
    const editor = readFileSync(resolve(rootDir, "src/components/settings/AiProviderEditor.vue"), "utf8");
    expect(editor).toContain("var(--surface-subtle)");
    expect(editor).toContain("var(--blue)");
  });
});
