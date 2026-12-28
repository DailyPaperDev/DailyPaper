import { describe, expect, it } from "vitest";
import {
  decl,
  expectCascadeWinner,
  expectDecls,
  mainSelector,
  specificity,
} from "./helpers";

describe("全局主题与基础布局", () => {
  it("浅色主题定义关键设计 token", () => {
    expectDecls(":root", {
      "--bg": "#f5f2eb",
      "--paper": "#fffdf8",
      "--ink": "#1f1c18",
      "--body": "#38332c",
      "--muted": "#726b61",
      "--line": "rgba(31, 28, 24, 0.12)",
      "--red": "#bf4a3d",
      "--blue": "#2d6289",
      "--accent": "#1f1c18",
      "--flower-red": "#dc3e46",
      "--flower-yellow": "#f2c14e",
      "--input-bg": "#fffdf8",
      "--surface-subtle": "#efebe2",
      "--surface-hover": "#e7e1d5",
      "--tooltip-bg": "#27231e",
      "--toast-bg": "#27231e",
      "--ui-radius-sm": "8px",
      "--ui-radius-md": "10px",
      "--ui-radius-lg": "16px",
      "--ui-radius-pill": "999px",
      "--ui-ring": "0 0 0 3px var(--focus-ring)",
    });
    expect(decl(":root", "--sans")).toContain('"Inter"');
  });

  it("深色主题定义对应关键 token 并启用 color-scheme: dark", () => {
    expectDecls(':root[data-theme="dark"]', {
      "--bg": "#151517",
      "--paper": "#1c1d1f",
      "--ink": "#f9fafb",
      "--body": "#d7d9de",
      "--muted": "#979da6",
      "--line": "rgba(255, 255, 255, 0.12)",
      "--red": "#f28b82",
      "--blue": "#8ab4f8",
      "--accent": "#f9fafb",
      "--flower-red": "#ef5159",
      "--flower-yellow": "#f4ca67",
      "--input-bg": "#191a1c",
      "--surface-subtle": "#232324",
      "--surface-hover": "#2c2c2e",
      "--tooltip-bg": "#f0f1f5",
      "--toast-bg": "#f0f1f5",
      "color-scheme": "dark",
    });
  });

  it("基础重置：box-sizing、根高度、body 滚动与字体回退", () => {
    expectDecls("*", { "box-sizing": "border-box" });
    expectDecls("html", { height: "100%", "color-scheme": "light", overflow: "hidden" });
    expectDecls("body", {
      height: "100%",
      margin: "0",
      overflow: "hidden",
      background: "var(--bg)",
      color: "var(--body)",
      "font-family": "var(--app-font-family, var(--sans))",
      "font-size": "var(--app-font-size, 15px)",
      "line-height": "1.6",
    });
    expectDecls("#app", {
      height: "100%",
      "overflow-x": "hidden",
      "overflow-y": "auto",
      "overscroll-behavior": "contain",
      "scroll-behavior": "smooth",
    });
    expectDecls(mainSelector("body"), {
      background: "var(--bg)",
      color: "var(--body)",
      "line-height": "1.6",
      "font-weight": "400",
      "user-select": "none",
    });
  });

  it("焦点、选区与页面宽度基线存在", () => {
    expectDecls(":focus-visible", {
      outline: "2px solid var(--accent)",
      "outline-offset": "2px",
    });
    expectDecls("::selection", {
      background: "var(--selection-bg)",
      color: "var(--ink)",
    });
    expectDecls(".page-width", {
      width: "min(940px, calc(100% - 40px))",
      "margin-inline": "auto",
    });
    expectDecls(mainSelector(".page-width"), {
      width: "min(1040px, calc(100% - 40px))",
    });
    expectDecls(".sr-only", {
      position: "absolute",
      width: "1px",
      height: "1px",
      overflow: "hidden",
      "white-space": "nowrap",
    });
  });
});

describe("桌面标题栏与侧栏布局", () => {
  it("根变量与主窗口 body 留出标题栏高度", () => {
    expectDecls("html", {
      "--desktop-titlebar-height": "40px",
      "--desktop-sidebar-width": "200px",
    });
    expectDecls('html[data-sidebar="collapsed"]', {
      "--desktop-sidebar-width": "52px",
    });
    expectDecls("html body", {
      "min-width": "960px",
      "padding-top": "var(--desktop-titlebar-height)",
    });
  });

  it("标题栏固定定位、尺寸与内容交互规则", () => {
    expectDecls("html .desktop-titlebar", {
      position: "fixed",
      inset: "0 0 auto 0",
      "z-index": "50",
      display: "flex",
      "align-items": "center",
      height: "var(--desktop-titlebar-height)",
      "padding-left": "14px",
      "border-bottom": "1px solid var(--line)",
      background: "var(--paper)",
      "user-select": "none",
    });
    expectDecls(mainSelector(".desktop-titlebar"), {
      background: "var(--paper)",
      "border-bottom": "1px solid var(--line-soft)",
      color: "var(--muted)",
    });
    expectDecls("html .desktop-titlebar-actions", {
      display: "flex",
      "align-items": "center",
      "align-self": "stretch",
      gap: "1px",
      "padding-right": "4px",
    });
    expectDecls("html .desktop-titlebar-progress", {
      display: "inline-flex",
      "align-items": "center",
      gap: "6px",
      "margin-right": "4px",
      "font-size": "11px",
      "line-height": "1",
      "font-variant-numeric": "tabular-nums",
    });
    expectDecls(mainSelector(".desktop-titlebar-btn.window-control"), {
      width: "40px",
      height: "auto",
      "border-radius": "0",
    });
  });

  it("macOS 标题栏使用左侧红绿灯并保持 Windows 右侧控制样式", () => {
    expectDecls("html .desktop-titlebar.is-macos", {
      "--mac-traffic-close": "#ff5f57",
      "--mac-traffic-minimize": "#ffbd2e",
      "--mac-traffic-maximize": "#28c840",
      "--mac-traffic-symbol": "rgba(0, 0, 0, 0.56)",
      "padding-left": "10px",
    });
    expectCascadeWinner(
      ["html .desktop-titlebar", "html .desktop-titlebar.is-macos"],
      "padding-left",
      "html .desktop-titlebar.is-macos",
      "10px",
    );
    expectDecls("html .desktop-titlebar.is-macos .desktop-titlebar-brand", {
      "margin-left": "6px",
    });
    expectDecls("html .desktop-titlebar-traffic-lights", {
      display: "inline-flex",
      flex: "none",
      "align-items": "center",
      gap: "2px",
    });
    expectDecls("html .desktop-traffic-light", {
      position: "relative",
      display: "inline-flex",
      "align-items": "center",
      "justify-content": "center",
      width: "18px",
      height: "18px",
      padding: "0",
      border: "0",
      "border-radius": "50%",
      background: "transparent",
      color: "var(--mac-traffic-symbol)",
      appearance: "none",
      "-webkit-appearance": "none",
      cursor: "default",
    });
    expectDecls("html .desktop-traffic-light::before", {
      content: '""',
      position: "absolute",
      inset: "3px",
      "border-radius": "50%",
      background: "var(--mac-traffic-color)",
    });
    expectDecls("html .desktop-traffic-light.is-close", {
      "--mac-traffic-color": "var(--mac-traffic-close)",
    });
    expectDecls("html .desktop-traffic-light.is-minimize", {
      "--mac-traffic-color": "var(--mac-traffic-minimize)",
    });
    expectDecls("html .desktop-traffic-light.is-maximize", {
      "--mac-traffic-color": "var(--mac-traffic-maximize)",
    });
    expectDecls("html .desktop-traffic-light .icon-svg", {
      position: "relative",
      width: "9px",
      height: "9px",
      opacity: "0",
    });
    expectDecls("html .desktop-traffic-light:hover .icon-svg", { opacity: "1" });
    expectDecls("html .desktop-traffic-light:focus-visible .icon-svg", { opacity: "1" });
    expectDecls(mainSelector(".desktop-titlebar-btn.window-control"), {
      width: "40px",
      height: "auto",
      "border-radius": "0",
    });
  });

  it("侧栏固定宽度变量、顶部偏移与纵向 flex 容器", () => {
    expectDecls("html #sticky-bar", {
      position: "fixed",
      inset: "var(--desktop-titlebar-height) auto 0 0",
      "z-index": "30",
      width: "var(--desktop-sidebar-width)",
      "border-bottom": "0",
      "backdrop-filter": "none",
    });
    expectDecls(mainSelector("#sticky-bar"), {
      "border-right": "1px solid var(--line-soft)",
      background: "var(--paper)",
    });
    expectDecls("html .sticky-bar-inner", {
      "box-sizing": "border-box",
      display: "flex",
      gap: "10px",
      width: "100%",
      height: "100%",
      margin: "0",
      "align-items": "stretch",
      "flex-direction": "column",
      "justify-content": "flex-start",
    });
    expectDecls(mainSelector(".sticky-bar-inner"), {
      padding: "14px 10px 12px",
    });
    expectDecls("html .sticky-bar .view-tabs", {
      display: "flex",
      "flex-direction": "column",
      "align-items": "stretch",
      "min-width": "0",
      "border-bottom": "0",
    });
    expectDecls(mainSelector(".sticky-bar .view-tab"), {
      display: "flex",
      "align-items": "center",
      "justify-content": "flex-start",
      gap: "10px",
      width: "100%",
      height: "38px",
      padding: "0 10px",
      "border-radius": "var(--ui-radius-md)",
      "font-size": "13.5px",
    });
  });

  it("折叠态隐藏文字标签与计数", () => {
    const collapsed = 'html[data-sidebar="collapsed"]';
    expectDecls(`${collapsed} .sticky-bar .view-tab .tab-label`, { display: "none" });
    expectDecls(`${collapsed} .sticky-bar .view-tab .tab-count`, { display: "none" });
    expectDecls(`${collapsed} .sidebar-collapse-label`, { display: "none" });
  });

  it("侧栏折叠按钮重置原生背景并保持 muted/hover 配色与图标继承", () => {
    expectDecls(mainSelector(".sidebar-collapse-btn"), {
      border: "0",
      background: "transparent",
      color: "var(--muted)",
    });
    expectDecls(mainSelector(".sidebar-collapse-btn .icon-svg"), { color: "inherit" });
    expectDecls(mainSelector(".sidebar-collapse-btn:hover"), {
      background: "var(--surface-hover)",
      color: "var(--ink)",
    });
    expectDecls(mainSelector(".sidebar-collapse-btn:focus-visible"), {
      background: "var(--surface-hover)",
      color: "var(--ink)",
    });
  });

  it("折叠态导航/收起按钮为 40px 居中圆形", () => {
    const collapsedMain = 'html:not(.onboarding-window-mode)[data-sidebar="collapsed"]';
    const tab = `${collapsedMain} .sticky-bar .view-tab`;
    const collapse = `${collapsedMain} .sticky-bar .sidebar-collapse-btn`;
    for (const selector of [tab, collapse]) {
      expectDecls(selector, {
        "justify-content": "center",
        gap: "0",
        width: "40px",
        height: "40px",
        margin: "0 auto",
        padding: "0",
        "border-radius": "50%",
        "text-align": "center",
      });
    }
    expectDecls(`${collapsedMain} .sticky-bar-inner`, { padding: "12px 6px" });
    expectDecls(`${collapsedMain} .sticky-bar .view-tab .tab-icon`, { width: "18px", height: "18px" });
    expectDecls(`${collapsedMain} .sticky-bar .sidebar-collapse-btn .icon-svg`, { width: "18px", height: "18px" });
  });

  it("侧栏更新入口保持定位上下文并包含进度/提示点", () => {
    expectDecls(mainSelector(".sidebar-update-rail"), {
      position: "relative",
      display: "inline-flex",
      "align-items": "center",
      "justify-content": "center",
      width: "40px",
      height: "40px",
      margin: "0 auto",
      padding: "0",
      "border-radius": "50%",
    });
    expectDecls("html .sidebar-update-rail-progress", {
      position: "absolute",
      right: "12px",
      bottom: "5px",
      left: "12px",
      height: "2px",
      overflow: "hidden",
      "border-radius": "1px",
      background: "var(--line-soft)",
    });
    expectDecls("html .sidebar-update-dot", {
      position: "absolute",
      top: "8px",
      right: "9px",
      width: "6px",
      height: "6px",
      "border-radius": "50%",
      background: "var(--accent)",
    });
  });

  it("主内容、PDF 覆盖层与 Library 主区域使用侧栏宽度变量", () => {
    expectDecls("html #app > main.page-width", {
      width: "min(1040px, calc(100vw - var(--desktop-sidebar-width) - 64px))",
      "padding-top": "24px",
      "padding-bottom": "56px",
    });
    expect(decl("html #app > main.page-width", "margin")).toContain("var(--desktop-sidebar-width)");
    expectDecls("html #app > .collection-banner.page-width", {
      width: "min(1040px, calc(100vw - var(--desktop-sidebar-width) - 64px))",
    });
    expectDecls("html .pdf-overlay", {
      inset: "var(--desktop-titlebar-height) 0 0 var(--desktop-sidebar-width)",
    });
    expectDecls("html #app > main.page-width:has(#library-view)", {
      width: "calc(100vw - var(--desktop-sidebar-width))",
      margin: "0 0 0 var(--desktop-sidebar-width)",
      "padding-top": "0",
      "padding-bottom": "0",
    });
    expect(specificity("html #app > main.page-width:has(#library-view)").a).toBe(2);
  });

  it("标题栏覆盖规则在层叠中胜过基础 html .desktop-titlebar 边框", () => {
    expectCascadeWinner(
      ["html .desktop-titlebar", mainSelector(".desktop-titlebar")],
      "border-bottom",
      mainSelector(".desktop-titlebar"),
      "1px solid var(--line-soft)",
    );
  });

  it("折叠态导航/收起图标选中与悬停只高亮图标，不显示圆形背景", () => {
    const collapsedMain = 'html:not(.onboarding-window-mode)[data-sidebar="collapsed"]';
    for (const selector of [
      `${collapsedMain} .sticky-bar .view-tab`,
      `${collapsedMain} .sticky-bar .sidebar-collapse-btn`,
      `${collapsedMain} .sidebar-update-rail`,
    ]) {
      expectDecls(selector, { background: "transparent" });
    }
    for (const selector of [
      `${collapsedMain} .sticky-bar .view-tab:hover`,
      `${collapsedMain} .sticky-bar .view-tab.is-active`,
      `${collapsedMain} .sticky-bar .view-tab.is-active:hover`,
      `${collapsedMain} .sticky-bar .sidebar-collapse-btn:hover`,
      `${collapsedMain} .sticky-bar .sidebar-collapse-btn:focus-visible`,
      `${collapsedMain} .sidebar-update-rail:hover`,
      `${collapsedMain} .sidebar-update-rail:focus-visible`,
    ]) {
      expectDecls(selector, { background: "transparent", color: "var(--ink)" });
    }
    expectDecls(`${collapsedMain} .sticky-bar .view-tab .tab-icon`, { color: "var(--muted)" });
    expectDecls(`${collapsedMain} .sticky-bar .view-tab:hover .tab-icon`, { color: "var(--ink)" });
    expectDecls(`${collapsedMain} .sticky-bar .view-tab.is-active .tab-icon`, { color: "var(--ink)" });
  });
});
