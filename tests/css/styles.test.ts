import { readFileSync, readdirSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import postcss, { type AtRule, type Declaration, type Rule } from "postcss";
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { createServer, type ViteDevServer } from "vite";

const rootDir = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const stylesDir = join(rootDir, "src/styles");
const stylesEntry = join(rootDir, "src/styles.css");

/** 按 styles.css 的 @import 顺序收集样式文件，保证级联顺序与运行时一致 */
function styleFilesInOrder(): string[] {
  const seen = new Set<string>();
  const files: string[] = [];
  const visit = (file: string) => {
    if (seen.has(file)) return;
    seen.add(file);
    const root = postcss.parse(readFileSync(file, "utf8"), { from: file });
    root.walkAtRules("import", (rule: AtRule) => {
      const match = rule.params.match(/["']([^"']+)["']/);
      if (!match) return;
      const target = match[1].startsWith(".") ? resolve(dirname(file), match[1]) : match[1];
      visit(target);
    });
    files.push(file);
  };
  visit(stylesEntry);
  return files;
}

const styleFiles = styleFilesInOrder();
const sourceFiles = [
  ...readdirSync(join(rootDir, "src/components"), { recursive: true })
    .map((name) => join(rootDir, "src/components", String(name)))
    .filter((file) => /\.(vue|ts)$/.test(file)),
  ...readdirSync(join(rootDir, "src/pages"))
    .map((name) => join(rootDir, "src/pages", name))
    .filter((file) => /\.(vue|ts)$/.test(file)),
  ...readdirSync(join(rootDir, "src/domain"))
    .map((name) => join(rootDir, "src/domain", name))
    .filter((file) => /\.ts$/.test(file)),
  join(rootDir, "src/App.vue"),
];

function parseCss(file: string) {
  return postcss.parse(readFileSync(file, "utf8"), { from: file });
}

type StyleRule = { file: string; selector: string; declarations: Map<string, string> };

function collectRules(): StyleRule[] {
  const rules: StyleRule[] = [];
  for (const file of styleFiles) {
    parseCss(file).walkRules((rule: Rule) => {
      const declarations = new Map<string, string>();
      rule.walkDecls((decl: Declaration) => {
        declarations.set(decl.prop, decl.value);
      });
      for (const selector of rule.selectors) {
        rules.push({ file, selector: selector.replace(/\s+/g, " ").trim(), declarations });
      }
    });
  }
  return rules;
}

const rules = collectRules();

function declaration(selector: string, prop: string): string | undefined {
  const normalized = selector.replace(/\s+/g, " ").trim();
  let value: string | undefined;
  for (const rule of rules) {
    if (rule.selector === normalized && rule.declarations.has(prop)) {
      value = rule.declarations.get(prop);
    }
  }
  return value;
}

describe("CSS 样式回归约束", () => {
  it("所有样式文件都可以被 PostCSS 解析", () => {
    for (const file of styleFiles) {
      expect(() => parseCss(file)).not.toThrow();
    }
  });

  it("所有 var(--*) 引用都有定义（允许 JS 注入的字体与进度变量）", () => {
    const defined = new Set<string>();
    const used = new Set<string>();
    for (const file of styleFiles) {
      parseCss(file).walkDecls((decl: Declaration) => {
        if (decl.prop.startsWith("--")) defined.add(decl.prop);
        for (const match of decl.value.matchAll(/var\((--[\w-]+)/g)) used.add(match[1]);
      });
    }
    for (const file of sourceFiles) {
      const text = readFileSync(file, "utf8");
      for (const match of text.matchAll(/var\((--[\w-]+)/g)) used.add(match[1]);
    }
    const jsInjected = new Set([
      "--app-font-family",
      "--app-font-size",
      "--agent-context-percent",
    ]);
    const undefinedVars = [...used].filter((name) => !defined.has(name) && !jsInjected.has(name));
    expect(undefinedVars).toEqual([]);
  });

  it("折叠侧栏恢复 52px 宽度变量并保留更新胶囊定位上下文", () => {
    expect(declaration('html[data-sidebar="collapsed"]', "--desktop-sidebar-width")).toBe("52px");
    expect(declaration("html:not(.onboarding-window-mode) .sidebar-update-rail", "position")).toBe("relative");
  });

  it("引导窗口覆盖主窗口 body 尺寸与顶栏 padding", () => {
    const onboardingWindow = rules.filter((rule) =>
      ["html.onboarding-window-mode", "html.onboarding-window-mode body", "html.onboarding-window-mode #app"]
        .includes(rule.selector),
    );
    expect(new Set(onboardingWindow.map((rule) => rule.selector))).toEqual(new Set([
      "html.onboarding-window-mode",
      "html.onboarding-window-mode body",
      "html.onboarding-window-mode #app",
    ]));
    for (const selector of ["html.onboarding-window-mode body", "html.onboarding-window-mode #app"]) {
      expect(declaration(selector, "width")).toBe("100%");
      expect(declaration(selector, "height")).toBe("100%");
      expect(declaration(selector, "min-width")).toBe("0");
      expect(declaration(selector, "padding-top")).toBe("0");
      expect(declaration(selector, "overflow")).toBe("hidden");
    }
  });

  it("引导页期刊选择、占位与表单布局依赖的基础规则存在", () => {
    expect(declaration(".entry-placeholder", "color")).toBe("var(--faint)");
    expect(declaration(".collector-journal-item", "display")).toBe("flex");
    expect(declaration(".collector-journal-item span", "overflow-wrap")).toBe("anywhere");
    expect(declaration(".collector-journal-list", "display")).toBe("grid");
    expect(declaration("html:not(.onboarding-window-mode) .pref-input", "width")).toBe("100%");
    expect(declaration("html:not(.onboarding-window-mode) .pref-textarea", "width")).toBe("100%");
    expect(declaration("html:not(.onboarding-window-mode) .pref-field", "display")).toBe("block");
  });

  it("交互失败/危险状态样式没有被误删", () => {
    expect(declaration("html:not(.onboarding-window-mode) .pref-line.pref-error", "color")).toBe("var(--red)");
    expect(declaration("html:not(.onboarding-window-mode) #clear-ratings.is-armed", "color")).toBe("var(--red)");
    expect(declaration("html:not(.onboarding-window-mode) .archive-actions .archive-delete.is-armed", "color")).toBe("var(--red)");
    expect(declaration("html:not(.onboarding-window-mode) .archive-actions .archive-delete:hover", "color")).toBe("var(--red)");
    expect(declaration("html:not(.onboarding-window-mode) .pdf-overlay .pdf-overlay-hint.is-error", "color")).toBe("var(--pdf-danger)");
    expect(declaration("html:not(.onboarding-window-mode) .pdf-overlay .pdf-note-delete", "color")).toBe("var(--pdf-danger)");
  });

  it("Library 详情操作按钮、附件删除与分页标签样式存在", () => {
    expect(declaration("html:not(.onboarding-window-mode) .library-details .library-details-add-pdf", "color")).toBe("var(--blue)");
    expect(declaration("html:not(.onboarding-window-mode) .library-details .library-details-close", "width")).toBe("28px");
    expect(declaration("html:not(.onboarding-window-mode) .library-details .library-details-expand-btn", "width")).toBe("24px");
    expect(declaration("html:not(.onboarding-window-mode) .library-attachment-item .library-attachment-delete", "width")).toBe("26px");
    expect(declaration(".pagination-size", "color")).toBe("var(--muted)");
  });

  it("arXiv 分区提示、计数与禁用项样式存在", () => {
    expect(declaration(".collector-category-hint", "color")).toBe("var(--muted)");
    expect(declaration(".collector-category-hint.is-error", "color")).toBe("var(--red)");
    expect(declaration(".collector-category-count", "margin-left")).toBe("auto");
    expect(declaration(".collector-journal-item.is-disabled", "cursor")).toBe("not-allowed");
    expect(declaration(".collector-journal-item.is-disabled", "opacity")).toBe("0.48");
  });

  it("全局滚动条使用统一窄宽、半透明圆角样式", () => {
    expect(declaration(":root", "--scrollbar-size")).toBe("8px");
    expect(declaration(":root", "--scrollbar-thumb")).toBe("rgba(31, 28, 24, 0.24)");
    expect(declaration(":root[data-theme=\"dark\"]", "--scrollbar-thumb")).toBe("rgba(255, 255, 255, 0.22)");
    expect(declaration("*", "scrollbar-width")).toBe("thin");
    expect(declaration("*", "scrollbar-color")).toBe("var(--scrollbar-thumb) var(--scrollbar-track)");
    expect(declaration("*::-webkit-scrollbar", "width")).toBe("var(--scrollbar-size)");
    expect(declaration("*::-webkit-scrollbar-thumb", "border-radius")).toBe("999px");
    expect(declaration("*::-webkit-scrollbar-thumb", "background")).toBe("var(--scrollbar-thumb)");
  });
});

describe("Vite CSS 管线", () => {
  let server: ViteDevServer;

  beforeAll(async () => {
    server = await createServer({
      root: rootDir,
      configFile: join(rootDir, "vitest.config.ts"),
      server: { middlewareMode: true },
      optimizeDeps: { noDiscovery: true },
      appType: "custom",
    });
  });

  afterAll(async () => {
    await server.close();
  });

  it("通过 Vite 转换入口样式并产出全部 @import 内容", async () => {
    const result = await server.transformRequest("/src/styles.css");
    expect(result).not.toBeNull();
    expect(result?.code).toContain("desktop-sidebar-width");
    expect(result?.code).toContain("onboarding-window-mode");
  });

  it("通过 Vite 转换后仍按 styles.css 顺序保留各分片的关键规则", async () => {
    const result = await server.transformRequest("/src/styles.css");
    const css = result?.code ?? "";
    const orderedTokens = [
      "--bg: #f5f2eb;",
      "padding: 18px 0 42px;",
      ".entry-tag-btn > span {",
      ".rate-flower-btn {",
      ".toast.is-visible {",
      ".sticky-bar-inner {",
      ".archive-item:first-child {",
      ".pdf-zoom-dock {",
      ".onboarding-page {",
      ".schedule-times {",
      "--cr-body: var(--body);",
      ".insight-points {",
      ".pagination-info {",
      "calc(100dvh - var(--desktop-titlebar-height, 40px))",
      ".app-select {",
    ];
    const positions = orderedTokens.map((token) => css.indexOf(token));
    for (let i = 0; i < positions.length; i++) {
      expect(positions[i], `缺少分片标记 ${orderedTokens[i]}`).toBeGreaterThanOrEqual(0);
      if (i > 0) expect(positions[i], `${orderedTokens[i]} 应出现在 ${orderedTokens[i - 1]} 之后`)
        .toBeGreaterThan(positions[i - 1]!);
    }
    expect(css).toContain(".pagination-bar.library-pagination");
    expect(css).toContain(".empty-state.library-empty");
    expect(css).toContain("html:not(.onboarding-window-mode) .archive-item:first-child");
  });
});
