import { describe, expect, it } from "vitest";
import { decl, expectDecls, expectDeclsInMedia, keyframes } from "./helpers";

describe("首次引导窗口根页面与面板", () => {
  it("引导窗口模式覆盖 html/body/#app 尺寸与顶栏 padding", () => {
    for (const selector of [
      "html.onboarding-window-mode",
      "html.onboarding-window-mode body",
      "html.onboarding-window-mode #app",
    ]) {
      expectDecls(selector, {
        width: "100%",
        height: "100%",
        "min-width": "0",
        "padding-top": "0",
        overflow: "hidden",
      });
    }
  });

  it(".onboarding-page 提供全窗口暖色背景、居中布局与字体", () => {
    expectDecls(".onboarding-page", {
      display: "flex",
      "align-items": "center",
      "justify-content": "center",
      width: "100%",
      height: "100%",
      padding: "20px 28px",
      overflow: "hidden",
      background: "var(--ob-bg)",
      "background-image": "var(--ob-bg-gradient)",
      color: "var(--ob-primary)",
      "font-weight": "300",
      "user-select": "none",
      "--ob-bg": "#f5f2eb",
      "--ob-primary": "#1f1c18",
      "--ob-secondary": "#625b51",
      "--ob-tertiary": "#8f877b",
      "--ob-border": "rgba(31, 28, 24, 0.16)",
      "--ob-elevated": "#fffdf8",
      "--ob-button": "#1f1c18",
      "--ob-button-ink": "#fffdf8",
      "--ob-danger": "#bf4a3d",
    });
    expect(decl(".onboarding-page", "font-family")).toContain("SF Pro Text");
    expect(decl(".onboarding-page", "font-family")).toContain("PingFang SC");
  });

  it("引导页深色主题覆盖 --ob-* 变量", () => {
    expectDecls('html[data-theme="dark"] .onboarding-page', {
      "--ob-bg": "#151517",
      "--ob-primary": "#f9fafb",
      "--ob-secondary": "#c7cbd2",
      "--ob-tertiary": "#9298a1",
      "--ob-elevated": "#232324",
      "--ob-button": "#f9fafb",
      "--ob-button-hover": "#dfe2e7",
      "--ob-button-ink": "#151517",
      "--ob-danger": "#f28b82",
      "--ob-focus-ring": "rgba(255, 255, 255, 0.14)",
    });
  });

  it(".onboarding-panel 与 header/stage 构成固定高度的纵向布局", () => {
    expectDecls(".onboarding-panel", {
      position: "relative",
      display: "flex",
      flex: "none",
      "flex-direction": "column",
      gap: "16px",
      width: "100%",
      height: "100%",
      "min-width": "0",
      "min-height": "0",
      overflow: "hidden",
    });
    expectDecls(".onboarding-header", {
      display: "flex",
      flex: "0 0 44px",
      "align-items": "center",
      "justify-content": "space-between",
      gap: "16px",
      "min-width": "0",
    });
    expectDecls(".onboarding-stage", {
      display: "flex",
      flex: "1 1 auto",
      "align-items": "center",
      "justify-content": "center",
      width: "100%",
      "min-height": "0",
      overflow: "hidden",
    });
  });

  it(".onboarding-step 带入场动画并限制在 stage 内", () => {
    expectDecls(".onboarding-step", {
      width: "100%",
      "min-width": "0",
      "min-height": "0",
      "max-height": "100%",
      animation: "onboardingStepIn 200ms cubic-bezier(0.2, 0.7, 0.2, 1) both",
    });
    const frames = keyframes("onboardingStepIn");
    expect(frames.map((frame) => frame.selector)).toEqual(["from", "to"]);
    expect(frames[0]!.declarations).toEqual({ opacity: "0", transform: "translateY(6px)" });
    expect(frames[1]!.declarations).toEqual({ opacity: "1", transform: "translateY(0)" });
  });

  it("头部图标按钮、错误提示与焦点样式完整", () => {
    expectDecls(".onboarding-icon-btn", {
      display: "inline-flex",
      "align-items": "center",
      "justify-content": "center",
      border: "0",
      background: "transparent",
      width: "30px",
      height: "30px",
      padding: "0",
      "border-radius": "999px",
      color: "var(--ob-tertiary)",
      cursor: "pointer",
    });
    expectDecls(".onboarding-close-btn", { "margin-left": "2px" });
    expectDecls(".onboarding-error", {
      position: "absolute",
      top: "49px",
      right: "0",
      left: "0",
      "z-index": "3",
      margin: "0",
      color: "var(--ob-danger)",
      "font-size": "13px",
      "text-align": "center",
      "pointer-events": "none",
    });
    expectDecls(".onboarding-page button:focus-visible", {
      outline: "2px solid var(--ob-primary)",
      "outline-offset": "3px",
    });
    expectDecls(".onboarding-page input:focus-visible", { outline: "none" });
  });
});

describe("引导步骤与采集范围布局", () => {
  it("数据目录步骤居中并限制提示宽度", () => {
    expectDecls(".onboarding-step-path", {
      display: "flex",
      "flex-direction": "column",
      "align-items": "center",
      "justify-content": "center",
      gap: "26px",
      "text-align": "center",
    });
    expectDecls(".onboarding-current", {
      "max-width": "620px",
      margin: "0",
      color: "var(--ob-primary)",
      "font-size": "22px",
      "font-weight": "300",
      "line-height": "34px",
      "text-align": "center",
      "overflow-wrap": "anywhere",
    });
    expectDecls(".onboarding-picked-path", {
      "max-width": "620px",
      "overflow-wrap": "anywhere",
      "word-break": "break-all",
    });
    expectDecls(".onboarding-pick-dir", {
      display: "inline-flex",
      "align-items": "center",
      "justify-content": "center",
      width: "200px",
      height: "44px",
      padding: "0 24px",
      border: "1px solid var(--ob-input-border)",
      "border-radius": "12px",
      background: "transparent",
      color: "var(--ob-primary)",
      "font-family": "inherit",
      "font-size": "14px",
      "font-weight": "500",
      "line-height": "22px",
      cursor: "pointer",
    });
  });

  it("期刊与分区选择器的网格/滚动/勾选框规则", () => {
    expectDecls(".onboarding-journals", {
      display: "flex",
      flex: "none",
      "flex-direction": "column",
      gap: "16px",
      width: "100%",
      "min-width": "0",
    });
    expect(decl(".onboarding-journals", "overflow-y")).toBeUndefined();
    expect(decl(".onboarding-journals", "max-height")).toBeUndefined();
    expectDecls(".onboarding-journals .journal-group", {
      display: "flex",
      "flex-direction": "column",
      gap: "8px",
    });
    expectDecls(".onboarding-journals .collector-journal-list", {
      display: "grid",
      "grid-template-columns": "repeat(3, minmax(0, 1fr))",
      gap: "3px 8px",
    });
    expectDecls(".onboarding-journals .collector-journal-item", {
      "align-items": "center",
      gap: "9px",
      padding: "7px 9px",
      "border-radius": "8px",
      color: "var(--ob-secondary)",
      "font-size": "13px",
      "font-weight": "400",
      "line-height": "20px",
    });
    expectDecls(".onboarding-journals .collector-journal-item input", {
      position: "relative",
      flex: "none",
      width: "16px",
      height: "16px",
      margin: "0",
      border: "1.5px solid var(--ob-border)",
      background: "transparent",
      appearance: "none",
      cursor: "pointer",
      "border-radius": "5px",
    });
    expectDecls(".onboarding-journals .collector-journal-item input:checked", {
      "border-color": "var(--ob-button)",
      background: "var(--ob-button)",
    });
    expectDecls(".onboarding-journals .collector-journal-item input:checked::after", {
      content: '""',
      position: "absolute",
      border: "solid var(--ob-button-ink)",
      transform: "rotate(45deg)",
      top: "1.5px",
      left: "4.5px",
      width: "4.5px",
      height: "8.5px",
      "border-width": "0 1.6px 1.6px 0",
    });
    expectDecls(".onboarding-journal-actions", {
      display: "flex",
      flex: "none",
      "align-items": "center",
      "justify-content": "center",
      gap: "2px",
      width: "100%",
    });
    expectDecls(".onboarding-journal-actions .text-btn", {
      display: "inline-flex",
      "align-items": "center",
      "justify-content": "center",
      border: "0",
      background: "transparent",
      "min-height": "30px",
      padding: "4px 10px",
      "border-radius": "8px",
      color: "var(--ob-secondary)",
      "font-size": "12.5px",
      "font-weight": "400",
      "line-height": "20px",
    });
  });

  it("采集来源步骤与范围块布局", () => {
    expectDecls(".onboarding-step-sources", {
      display: "flex",
      "flex-direction": "column",
      "align-items": "center",
      "justify-content": "center",
      gap: "16px",
      width: "100%",
      "max-width": "560px",
      "max-height": "100%",
      margin: "0 auto",
      "overflow-y": "auto",
    });
    expectDecls(".onboarding-step-preset", {
      display: "flex",
      "flex-direction": "column",
      "align-items": "stretch",
      "justify-content": "flex-start",
      gap: "16px",
      width: "100%",
      "max-width": "620px",
      height: "100%",
      "max-height": "100%",
      margin: "0 auto",
      overflow: "hidden",
    });
    expectDecls(".onboarding-step-preset .collector-preset-picker--onboarding", {
      flex: "1 1 auto",
      width: "100%",
      "min-height": "0",
    });
    expectDecls(".collector-preset-picker", {
      display: "flex",
      "flex-direction": "column",
      gap: "8px",
      "min-width": "0",
    });
    expectDecls(".collector-preset-fields", {
      display: "flex",
      flex: "none",
      "flex-wrap": "wrap",
      gap: "6px",
      "min-width": "0",
    });
    expectDecls(".collector-preset-field", {
      height: "28px",
      padding: "0 12px",
      border: "0",
      background: "transparent",
    });
    expectDecls(".collector-preset-field:hover:not(.is-active)", {
      background: "var(--surface-hover)",
      color: "var(--ink)",
    });
    expectDecls(".collector-preset-field.is-active", {
      background: "var(--accent)",
      color: "var(--paper)",
      "font-weight": "500",
    });
    expectDecls(".collector-preset-grid", {
      "align-content": "start",
      gap: "8px",
      "min-height": "0",
      "padding-right": "6px",
      "overflow-y": "auto",
      "overscroll-behavior": "contain",
      "scrollbar-gutter": "stable",
    });
    expectDecls(".collector-preset-option", {
      display: "flex",
      "flex-direction": "column",
      "align-items": "center",
      "justify-content": "center",
      gap: "4px",
      "min-height": "64px",
      padding: "10px 12px",
      background: "transparent",
      "text-align": "center",
    });
    expectDecls(".collector-preset-option:hover:not(:disabled):not(.is-active)", {
      "border-color": "var(--muted)",
      background: "var(--surface-hover)",
    });
    expectDecls(".collector-preset-option.is-active", {
      "border-color": "var(--accent)",
      background: "var(--surface-hover)",
    });
    expectDecls(".collector-preset-option.is-active:hover:not(:disabled)", {
      "border-color": "var(--accent)",
      background: "var(--surface-hover)",
    });
    expectDecls(".collector-preset-option strong", {
      "font-size": "13px",
    });
    expectDecls(".collector-preset-option span", {
      color: "var(--muted)",
      "font-size": "11px",
    });
    expectDecls(".collector-preset-picker--onboarding", {
      flex: "1 1 auto",
      "min-height": "0",
    });
    expectDecls(".collector-preset-picker--onboarding .collector-preset-field", {
      color: "var(--ob-tertiary)",
    });
    expectDecls(".collector-preset-picker--onboarding .collector-preset-field:hover:not(.is-active)", {
      background: "var(--ob-hover)",
      color: "var(--ob-primary)",
    });
    expectDecls(".collector-preset-picker--onboarding .collector-preset-field.is-active", {
      background: "var(--ob-primary)",
      color: "var(--ob-button-ink)",
    });
    expectDecls(".collector-preset-picker--onboarding .collector-preset-grid", {
      flex: "1 1 auto",
    });
    expectDecls(".collector-preset-picker--onboarding .collector-preset-option", {
      "border-color": "var(--ob-border-soft)",
      color: "var(--ob-primary)",
    });
    expectDecls(".collector-preset-picker--onboarding .collector-preset-option:hover:not(:disabled):not(.is-active)", {
      "border-color": "var(--ob-secondary)",
      background: "var(--ob-hover)",
    });
    expectDecls(".collector-preset-picker--onboarding .collector-preset-option.is-active", {
      "border-color": "var(--ob-primary)",
      background: "var(--ob-hover)",
    });
    expectDecls(".collector-preset-picker--onboarding .collector-preset-option.is-active:hover:not(:disabled)", {
      "border-color": "var(--ob-primary)",
      background: "var(--ob-hover)",
    });
    expectDecls(".collector-preset-picker--onboarding .collector-preset-option span", {
      color: "var(--ob-tertiary)",
    });
    expectDecls(".onboarding-step-collect", {
      display: "flex",
      "flex-direction": "column",
      "align-items": "center",
      "justify-content": "flex-start",
      gap: "24px",
      width: "100%",
      "max-width": "560px",
      "max-height": "100%",
      margin: "0 auto",
      padding: "2px 6px 2px 0",
      "overflow-y": "auto",
    });
    expectDecls(".onboarding-source-block", {
      display: "flex",
      "flex-direction": "column",
      "align-items": "center",
      gap: "14px",
      width: "100%",
    });
    expectDecls(".onboarding-scope-block", {
      display: "flex",
      "flex-direction": "column",
      "align-items": "center",
      gap: "10px",
      width: "100%",
      "max-width": "100%",
    });
    expectDecls(".onboarding-source-list", {
      display: "flex",
      "flex-wrap": "wrap",
      "align-items": "center",
      "justify-content": "center",
      gap: "10px",
      width: "100%",
    });
    expectDecls(".onboarding-source-item", {
      display: "inline-flex",
      "align-items": "center",
      gap: "9px",
      height: "42px",
      padding: "0 18px",
      border: "1px solid var(--ob-border-soft)",
      "border-radius": "999px",
      background: "transparent",
      color: "var(--ob-secondary)",
      "font-size": "13.5px",
      "line-height": "20px",
      cursor: "pointer",
    });
    expectDecls(".onboarding-source-item.is-checked", {
      "border-color": "var(--ob-border)",
      color: "var(--ob-primary)",
    });
    expectDecls(".onboarding-source-item input", {
      position: "relative",
      flex: "none",
      width: "16px",
      height: "16px",
      margin: "0",
      border: "1.5px solid var(--ob-border)",
      background: "transparent",
      appearance: "none",
      "border-radius": "50%",
    });
    expectDecls(".onboarding-arxiv-block", {
      display: "flex",
      "flex-direction": "column",
      gap: "10px",
      width: "100%",
      "max-width": "100%",
    });
    expectDecls(".onboarding-biorxiv-block", {
      display: "flex",
      "flex-direction": "column",
      gap: "10px",
      width: "100%",
      "max-width": "100%",
    });
    expect(decl(".onboarding-arxiv-block .onboarding-journals", "overflow-y")).toBeUndefined();
    expect(decl(".onboarding-biorxiv-block .onboarding-journals", "overflow-y")).toBeUndefined();
    expect(decl(".onboarding-arxiv-block .collector-journal-list", "grid-template-columns")).toBeUndefined();
    expect(decl(".onboarding-biorxiv-block .collector-journal-list", "grid-template-columns")).toBeUndefined();
    expectDecls(".onboarding-range-block", {
      display: "flex",
      "flex-direction": "column",
      "align-items": "center",
      gap: "14px",
      width: "100%",
      "max-width": "480px",
    });
    expectDecls(".onboarding-range-block .collect-range", {
      width: "100%",
      "text-align": "left",
    });
    expectDecls(".collection-progress", {
      display: "flex",
      "flex-direction": "column",
    });
    expectDecls(".onboarding-step-collect .collection-progress", {
      width: "100%",
      "max-width": "460px",
      margin: "0 auto",
      gap: "10px",
    });
    expectDecls(".onboarding-step-collect .progress-track", {
      height: "4px",
      "border-radius": "999px",
      background: "var(--ob-border-soft)",
    });
    expectDecls(".onboarding-step-collect .progress-fill", {
      "border-radius": "999px",
      background: "var(--ob-button)",
    });
    expectDecls(".onboarding-page .collector-category-hint.is-error", {
      color: "var(--ob-danger)",
    });
  });

  it("底栏操作靠右，主/次按钮尺寸一致", () => {
    expectDecls(".onboarding-footer", {
      display: "flex",
      flex: "0 0 44px",
      "align-items": "center",
      width: "100%",
    });
    expectDecls(".onboarding-footer .onboarding-actions", {
      display: "flex",
      "align-items": "center",
      "justify-content": "flex-end",
      "flex-wrap": "nowrap",
      gap: "10px",
      width: "100%",
    });
    expectDecls(".onboarding-actions .primary-btn", {
      display: "inline-flex",
      "align-items": "center",
      "justify-content": "center",
      width: "176px",
      "min-width": "176px",
      height: "44px",
      padding: "0 24px",
      border: "1px solid transparent",
      "border-radius": "12px",
      background: "var(--ob-button)",
      color: "var(--ob-button-ink)",
      "font-size": "14px",
      "font-weight": "500",
      "line-height": "22px",
    });
    expectDecls(".onboarding-actions .primary-btn:hover:not(:disabled)", {
      background: "var(--ob-button-hover)",
    });
    expectDecls(".onboarding-actions .primary-btn:disabled", { opacity: "0.35" });
    expectDecls(".onboarding-actions .text-btn", {
      display: "inline-flex",
      "align-items": "center",
      "justify-content": "center",
      border: "0",
      background: "transparent",
      "min-height": "40px",
      padding: "8px 14px",
      "border-radius": "10px",
      color: "var(--ob-tertiary)",
      "font-size": "14px",
      "font-weight": "400",
      "line-height": "22px",
    });
    expectDecls(".onboarding-actions .text-btn:disabled", { opacity: "0.4" });
  });
});

describe("引导步骤三：AI provider 表单", () => {
  it("provider 滚动容器与内部纵向间距", () => {
    expectDecls(".onboarding-provider", {
      display: "block",
      width: "100%",
      "max-width": "520px",
      "max-height": "100%",
      margin: "0 auto",
      padding: "2px 6px 2px 2px",
      "overflow-y": "auto",
      "overscroll-behavior": "contain",
    });
    expectDecls(".onboarding-provider-inner", {
      display: "flex",
      "flex-direction": "column",
      gap: "18px",
      width: "100%",
    });
    expectDecls(".provider-grid", {
      display: "grid",
      "grid-template-columns": "repeat(2, minmax(0, 1fr))",
      gap: "12px 16px",
      width: "100%",
    });
    expectDecls(".onboarding-provider .provider-grid", {
      gap: "14px 16px",
    });
    expectDecls(".provider-grid label", {
      display: "flex",
      "flex-direction": "column",
      gap: "6px",
      "min-width": "0",
    });
    expectDecls(".onboarding-provider .provider-grid label", {
      gap: "7px",
      "min-width": "0",
      color: "var(--ob-secondary)",
      "font-weight": "500",
      "line-height": "18px",
      "letter-spacing": "0.01em",
    });
  });

  it("provider 输入框与 AppSelect 触发器为 46px 高度", () => {
    const input = ".onboarding-provider .provider-grid input";
    const trigger = ".onboarding-provider .provider-grid .app-select__trigger";
    for (const selector of [input, trigger]) {
      expectDecls(selector, {
        height: "46px",
        border: "1px solid var(--ob-input-border)",
        "border-radius": "12px",
        background: "transparent",
        color: "var(--ob-primary)",
        "font-size": "14px",
        "font-weight": "400",
        "line-height": "22px",
      });
    }
    expectDecls(input, {
      width: "100%",
      "min-width": "0",
      padding: "10px 14px",
      outline: "none",
    });
    expectDecls(trigger, { padding: "0 38px 0 14px" });
    expectDecls(input + "::placeholder", { color: "var(--ob-caption)", opacity: "1" });
    expectDecls(input + ":focus", {
      "border-color": "var(--ob-primary)",
      "background-color": "var(--ob-elevated)",
      outline: "none",
      "box-shadow": "0 0 0 3px var(--ob-focus-ring)",
    });
    expectDecls('.onboarding-provider .provider-grid .app-select__trigger[aria-expanded="true"]', {
      "border-color": "var(--ob-primary)",
      "background-color": "var(--ob-elevated)",
      outline: "none",
    });
    expectDecls(".onboarding-provider .provider-grid .app-select__chevron", {
      width: "14px",
      height: "14px",
      color: "var(--ob-tertiary)",
    });
  });

  it("高级选项与引导页 CollectRange 变量覆盖存在", () => {
    expectDecls(".onboarding-provider .advanced-details", {
      display: "flex",
      "flex-direction": "column",
      "align-items": "stretch",
      gap: "12px",
      "padding-top": "14px",
      "border-top": "1px solid var(--ob-border-soft)",
      color: "var(--ob-tertiary)",
      "font-size": "13px",
      "line-height": "20px",
    });
    expectDecls(".onboarding-provider .advanced-details summary", {
      display: "inline-flex",
      "align-items": "center",
      gap: "6px",
      width: "fit-content",
      color: "var(--ob-secondary)",
      "font-size": "12.5px",
      "font-weight": "500",
      "line-height": "20px",
      "list-style": "none",
      cursor: "pointer",
    });
    expectDecls("html.onboarding-window-mode .collect-range", {
      "--cr-body": "var(--ob-primary)",
      "--cr-ink": "var(--ob-primary)",
      "--cr-muted": "var(--ob-secondary)",
      "--cr-faint": "var(--ob-tertiary)",
      "--cr-line": "var(--ob-border)",
      "--cr-paper": "var(--ob-elevated)",
      "--cr-input": "transparent",
      "--cr-focus": "var(--ob-primary)",
      "--cr-focus-width": "3px",
      "--cr-danger": "var(--ob-danger)",
      "--cr-chip-weight": "500",
    });
  });

  it("引导页共享模型列表沿用 onboarding 主题变量", () => {
    const row = "html.onboarding-window-mode .onboarding-provider .ai-model-row";
    expectDecls(row, {
      "border-color": "var(--ob-border-soft)",
      background: "var(--ob-elevated)",
    });
    expectDecls("html.onboarding-window-mode .onboarding-provider .settings-fold", {
      "border-top-color": "var(--ob-border-soft)",
    });
    expectDecls("html.onboarding-window-mode .onboarding-provider .ai-model-list__count", {
      color: "var(--ob-caption)",
    });
    const input = "html.onboarding-window-mode .onboarding-provider .ai-model-row input.ai-input";
    expectDecls(input, {
      height: "38px",
      border: "1px solid var(--ob-input-border)",
      "border-radius": "10px",
      background: "var(--ob-bg)",
      color: "var(--ob-primary)",
    });
    expectDecls(input + ":focus", {
      "border-color": "var(--ob-primary)",
      background: "var(--ob-elevated)",
      "box-shadow": "0 0 0 3px var(--ob-focus-ring)",
    });
  });
});

describe("引导页 reduced-motion", () => {
  it("prefers-reduced-motion 下关闭引导页动画与过渡", () => {
    const media = "prefers-reduced-motion: reduce";
    for (const selector of [
      ".onboarding-page *",
      ".onboarding-page *::before",
      ".onboarding-page *::after",
    ]) {
      expectDeclsInMedia(media, selector, {
        animation: "none !important",
        transition: "none !important",
      });
    }
  });
});
