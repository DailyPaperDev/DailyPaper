import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import postcss, { type AtRule, type Rule } from "postcss";
import { expect } from "vitest";

export const rootDir = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
export const stylesEntry = resolve(rootDir, "src/styles.css");

/** 与 src/styles.css 的 @import 顺序一致的样式文件列表（含入口本身，放在最后） */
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
      const target = match[1]!.startsWith(".") ? resolve(dirname(file), match[1]!) : match[1]!;
      visit(target);
    });
    files.push(file);
  };
  visit(stylesEntry);
  return files;
}

export const styleFiles = styleFilesInOrder();

export interface CssRule {
  file: string;
  selector: string;
  declarations: Map<string, string>;
  /** 全局源码顺序（按 styles.css 导入顺序与文件内顺序递增） */
  order: number;
  /** 仅记录 @media 查询条件，顶层规则为 null */
  media: string | null;
}

function normalizeSelector(selector: string): string {
  return selector.replace(/\s+/g, " ").trim();
}

function mediaPath(rule: Rule): string | null {
  const parts: string[] = [];
  let parent = rule.parent;
  while (parent && parent.type !== "root") {
    if (parent.type === "atrule" && parent.name === "media") {
      parts.unshift(parent.params.replace(/\s+/g, " ").trim());
    }
    parent = parent.parent;
  }
  return parts.length ? parts.join(" and ") : null;
}

function isInsideKeyframes(rule: Rule): boolean {
  let parent = rule.parent;
  while (parent && parent.type !== "root") {
    if (parent.type === "atrule" && parent.name.endsWith("keyframes")) return true;
    parent = parent.parent;
  }
  return false;
}

function collectRules(): CssRule[] {
  const rules: CssRule[] = [];
  let order = 0;
  for (const file of styleFiles) {
    const root = postcss.parse(readFileSync(file, "utf8"), { from: file });
    root.walkRules((rule) => {
      if (isInsideKeyframes(rule)) return;
      const declarations = new Map<string, string>();
      rule.walkDecls((decl) => {
        const value = decl.value.replace(/\s+/g, " ").trim();
        declarations.set(decl.prop, decl.important ? `${value} !important` : value);
      });
      const media = mediaPath(rule);
      for (const selector of rule.selectors) {
        rules.push({
          file,
          selector: normalizeSelector(selector),
          declarations,
          order: order++,
          media,
        });
      }
    });
  }
  return rules;
}

export const allRules = collectRules();

export interface Specificity {
  a: number;
  b: number;
  c: number;
}

const LEGACY_PSEUDO_ELEMENTS = new Set(["before", "after", "first-line", "first-letter"]);

function compareSpecificity(x: Specificity, y: Specificity): number {
  if (x.a !== y.a) return x.a - y.a;
  if (x.b !== y.b) return x.b - y.b;
  return x.c - y.c;
}

function splitSelectorList(input: string): string[] {
  const parts: string[] = [];
  let start = 0;
  let parenDepth = 0;
  let bracketDepth = 0;
  let quote: string | null = null;
  for (let i = 0; i < input.length; i++) {
    const ch = input[i]!;
    if (quote) {
      if (ch === "\\") {
        i++;
      } else if (ch === quote) {
        quote = null;
      }
      continue;
    }
    if (ch === '"' || ch === "'") {
      quote = ch;
      continue;
    }
    if (ch === "\\") {
      i++;
      continue;
    }
    if (ch === "(") parenDepth++;
    else if (ch === ")") parenDepth = Math.max(0, parenDepth - 1);
    else if (ch === "[") bracketDepth++;
    else if (ch === "]") bracketDepth = Math.max(0, bracketDepth - 1);
    else if (ch === "," && parenDepth === 0 && bracketDepth === 0) {
      parts.push(input.slice(start, i));
      start = i + 1;
    }
  }
  parts.push(input.slice(start));
  return parts.map((part) => part.trim()).filter(Boolean);
}

function complexSpecificity(selector: string): Specificity {
  const spec: Specificity = { a: 0, b: 0, c: 0 };
  let i = 0;
  const n = selector.length;

  const readIdent = (): string => {
    const start = i;
    while (i < n) {
      const ch = selector[i]!;
      if (ch === "\\") {
        i += 2;
        continue;
      }
      if (/[A-Za-z0-9_-]/.test(ch) || ch.charCodeAt(0) >= 0x80) {
        i++;
        continue;
      }
      break;
    }
    return selector.slice(start, i);
  };

  const consumeBalanced = (open: "(" | "[", close: ")" | "]"): string => {
    // selector[i] === open
    i++;
    const start = i;
    let depth = 1;
    let quote: string | null = null;
    while (i < n && depth > 0) {
      const ch = selector[i]!;
      if (quote) {
        if (ch === "\\") {
          i += 2;
          continue;
        }
        if (ch === quote) quote = null;
        i++;
        continue;
      }
      if (ch === '"' || ch === "'") {
        quote = ch;
        i++;
        continue;
      }
      if (ch === "\\") {
        i += 2;
        continue;
      }
      if (ch === open) depth++;
      else if (ch === close) depth--;
      i++;
    }
    return selector.slice(start, depth === 0 ? i - 1 : i);
  };

  while (i < n) {
    const ch = selector[i]!;
    if (/[\s>+~|,]/.test(ch)) {
      i++;
      continue;
    }
    if (ch === "*") {
      i++;
      continue;
    }
    if (ch === "#") {
      i++;
      readIdent();
      spec.a++;
      continue;
    }
    if (ch === ".") {
      i++;
      readIdent();
      spec.b++;
      continue;
    }
    if (ch === "[") {
      consumeBalanced("[", "]");
      spec.b++;
      continue;
    }
    if (ch === ":") {
      const isDouble = selector[i + 1] === ":";
      i += isDouble ? 2 : 1;
      const name = readIdent().toLowerCase();
      if (selector[i] === "(") {
        const inner = consumeBalanced("(", ")");
        if (isDouble) {
          spec.c++;
        } else if (name === "where") {
          // :where() 不贡献 specificity
        } else if (name === "is" || name === "not" || name === "has") {
          const innerSpec = specificity(inner);
          spec.a += innerSpec.a;
          spec.b += innerSpec.b;
          spec.c += innerSpec.c;
        } else {
          // :nth-child()/:lang() 等函数伪类按普通伪类计
          spec.b++;
        }
      } else if (isDouble || LEGACY_PSEUDO_ELEMENTS.has(name)) {
        spec.c++;
      } else {
        spec.b++;
      }
      continue;
    }
    if (/[A-Za-z_-]/.test(ch) || ch.charCodeAt(0) >= 0x80 || ch === "\\") {
      readIdent();
      spec.c++;
      continue;
    }
    i++;
  }
  return spec;
}

/** 计算选择器列表的 specificity（(ID, class/attr/pseudo-class, element/pseudo-element)） */
export function specificity(selector: string): Specificity {
  let best: Specificity = { a: 0, b: 0, c: 0 };
  for (const item of splitSelectorList(selector)) {
    const spec = complexSpecificity(item);
    if (compareSpecificity(spec, best) > 0) best = spec;
  }
  return best;
}

function mediaMatches(rule: CssRule, options: { media?: string | null; includeMedia?: boolean }): boolean {
  if (options.media !== undefined) {
    return options.media === null
      ? rule.media === null
      : Boolean(rule.media?.includes(options.media));
  }
  return options.includeMedia === true || rule.media === null;
}

/** 精确查询声明值；默认只匹配 @media 之外的顶层规则，避免媒体查询值覆盖基础契约 */
export function decl(
  selector: string,
  prop: string,
  options: { media?: string | null; includeMedia?: boolean } = {},
): string | undefined {
  const normalized = normalizeSelector(selector);
  let value: string | undefined;
  for (const rule of allRules) {
    if (rule.selector !== normalized) continue;
    if (!mediaMatches(rule, options)) continue;
    if (rule.declarations.has(prop)) value = rule.declarations.get(prop);
  }
  return value;
}

export function declInMedia(mediaQuery: string, selector: string, prop: string): string | undefined {
  return decl(selector, prop, { media: mediaQuery });
}

export function expectDecls(selector: string, expected: Record<string, string>): void {
  const normalized = normalizeSelector(selector);
  for (const [prop, value] of Object.entries(expected)) {
    const actual = decl(normalized, prop);
    expect(actual, `${normalized} { ${prop} }`).toBe(value);
  }
}

export function expectDeclsInMedia(
  mediaQuery: string,
  selector: string,
  expected: Record<string, string>,
): void {
  const normalized = normalizeSelector(selector);
  for (const [prop, value] of Object.entries(expected)) {
    const actual = declInMedia(mediaQuery, normalized, prop);
    expect(actual, `@media ${mediaQuery} ${normalized} { ${prop} }`).toBe(value);
  }
}

export interface CascadeHit {
  selector: string;
  value: string;
  specificity: Specificity;
  order: number;
  file: string;
}

/** 在同一元素同时匹配多个候选选择器时，按 specificity + 源码顺序选出胜出的声明 */
export function cascadeWinner(
  selectors: string[],
  prop: string,
  options: { media?: string | null; includeMedia?: boolean } = {},
): CascadeHit | undefined {
  const wanted = new Set(selectors.map(normalizeSelector));
  let best: CascadeHit | undefined;
  for (const rule of allRules) {
    if (!wanted.has(rule.selector)) continue;
    if (!mediaMatches(rule, options)) continue;
    if (!rule.declarations.has(prop)) continue;
    const hit: CascadeHit = {
      selector: rule.selector,
      value: rule.declarations.get(prop)!,
      specificity: specificity(rule.selector),
      order: rule.order,
      file: rule.file,
    };
    if (!best) {
      best = hit;
      continue;
    }
    const cmp = compareSpecificity(hit.specificity, best.specificity);
    if (cmp > 0 || (cmp === 0 && hit.order >= best.order)) best = hit;
  }
  return best;
}

/** 断言覆盖规则在层叠中胜出，并且（可选）校验最终值 */
export function expectCascadeWinner(
  selectors: string[],
  prop: string,
  expectedSelector: string,
  expectedValue?: string,
): CascadeHit {
  const winner = cascadeWinner(selectors, prop);
  expect(winner, `no declaration for ${prop} among ${selectors.join(" | ")}`).toBeDefined();
  expect(winner!.selector).toBe(normalizeSelector(expectedSelector));
  if (expectedValue !== undefined) expect(winner!.value).toBe(expectedValue);
  return winner!;
}

export interface KeyframeBlock {
  selector: string;
  declarations: Record<string, string>;
}

/** 读取 @keyframes 定义（含 from/to 或百分比关键帧） */
export function keyframes(name: string): KeyframeBlock[] {
  const blocks: KeyframeBlock[] = [];
  for (const file of styleFiles) {
    const root = postcss.parse(readFileSync(file, "utf8"), { from: file });
    root.walkAtRules("keyframes", (at) => {
      if (at.params.trim() !== name) return;
      at.walkRules((rule) => {
        const declarations: Record<string, string> = {};
        rule.walkDecls((d) => {
          declarations[d.prop] = d.value.replace(/\s+/g, " ").trim();
        });
        blocks.push({ selector: rule.selector.trim(), declarations });
      });
    });
  }
  return blocks;
}

export { compareSpecificity, normalizeSelector };

/** 主窗口（非引导窗口）作用域前缀，与 ui-kit/library/pdf 中的覆盖选择器一致 */
export const MAIN_SELECTOR_PREFIX = "html:not(.onboarding-window-mode)";

export function mainSelector(selector: string): string {
  return `${MAIN_SELECTOR_PREFIX} ${selector}`;
}
