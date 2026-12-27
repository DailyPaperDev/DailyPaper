import { describe, expect, it } from "vitest";
import {
  IncrementalAgentMarkdownParser,
  parseAgentMarkdown,
  parseAgentMarkdownInline,
  type IncrementalAgentMarkdownBlocks,
} from "@dailypaper/agent-ui-vue";

function blocksOf(result: IncrementalAgentMarkdownBlocks) {
  return [...result.frozen, ...result.tail].map((entry) => entry.block);
}

function keysOf(result: IncrementalAgentMarkdownBlocks): number[] {
  return [...result.frozen, ...result.tail].map((entry) => entry.key);
}

describe("agent markdown parser", () => {
  it("parses headings, paragraphs, blockquotes, nested lists, tables and rules", () => {
    const blocks = parseAgentMarkdown([
      "# Heading",
      "",
      "Text with **bold**, *italic*, `code`, ~~gone~~ and [p. 3].",
      "",
      "> Quoted result [p. 3–4].",
      "",
      "- parent",
      "  1. child",
      "",
      "| Name | Score |",
      "| :--- | ---: |",
      "| Alpha | 7 |",
      "",
      "---",
    ].join("\n"));

    expect(blocks.map((block) => block.type)).toEqual([
      "heading",
      "paragraph",
      "blockquote",
      "list",
      "table",
      "hr",
    ]);
    expect(blocks[0]).toMatchObject({
      type: "heading",
      level: 1,
      children: [{ type: "text", text: "Heading" }],
    });
    const inlineTypes = blocks[1].type === "paragraph"
      ? blocks[1].children.map((node) => node.type)
      : [];
    expect(inlineTypes).toEqual(expect.arrayContaining(["strong", "em", "code", "del", "citation"]));

    const quote = blocks[2];
    expect(quote.type).toBe("blockquote");
    if (quote.type === "blockquote") {
      expect(quote.blocks[0]).toMatchObject({ type: "paragraph" });
      const citation = quote.blocks[0].type === "paragraph"
        ? quote.blocks[0].children.find((node) => node.type === "citation")
        : undefined;
      expect(citation).toMatchObject({
        type: "citation",
        page: 3,
        pageEnd: 4,
      });
    }

    const list = blocks[3];
    expect(list.type).toBe("list");
    if (list.type === "list") {
      expect(list.ordered).toBe(false);
      expect(list.items[0]?.map((block) => block.type)).toEqual(["paragraph", "list"]);
      const nested = list.items[0]?.[1];
      expect(nested).toMatchObject({ type: "list", ordered: true, start: 1 });
    }

    const table = blocks[4];
    expect(table).toMatchObject({
      type: "table",
      align: ["left", "right"],
    });
    if (table.type === "table") {
      expect(table.header).toHaveLength(2);
      expect(table.rows).toHaveLength(1);
      expect(table.rows[0]?.[0]?.[0]).toEqual({ type: "text", text: "Alpha" });
    }
  });

  it("keeps code literal and only accepts safe HTTP(S) links", () => {
    const blocks = parseAgentMarkdown([
      "Inline `[p. 9]` and <https://example.com/paper> and [bad](javascript:alert(1)).",
      "",
      "```json",
      "{\"citation\": \"[p. 1]\", \"html\": \"<script>alert(1)</script>\"}",
      "```",
    ].join("\n"));

    expect(blocks).toHaveLength(2);
    const paragraph = blocks[0];
    expect(paragraph.type).toBe("paragraph");
    if (paragraph.type === "paragraph") {
      expect(paragraph.children.find((node) => node.type === "code")).toEqual({ type: "code", text: "[p. 9]" });
      expect(paragraph.children.filter((node) => node.type === "citation")).toHaveLength(0);
      expect(paragraph.children.filter((node) => node.type === "link")).toEqual([
        {
          type: "link",
          href: "https://example.com/paper",
          children: [{ type: "text", text: "https://example.com/paper" }],
        },
      ]);
    }

    const code = blocks[1];
    expect(code).toEqual({
      type: "code",
      language: "json",
      code: "{\"citation\": \"[p. 1]\", \"html\": \"<script>alert(1)</script>\"}",
    });
  });

  it("supports partial streaming input and range citations", () => {
    const inline = parseAgentMarkdownInline("See [pp. 3-5] and [p. 8]");
    expect(inline.filter((node) => node.type === "citation")).toEqual([
      { type: "citation", page: 3, pageEnd: 5, label: "[pp. 3-5]" },
      { type: "citation", page: 8, label: "[p. 8]" },
    ]);

    expect(parseAgentMarkdown("```ts\nconst answer = 42;")).toEqual([
      { type: "code", language: "ts", code: "const answer = 42;" },
    ]);
  });

  it("parses passage and figure citations with optional page numbers", () => {
    const inline = parseAgentMarkdownInline([
      'See [p. 3: "Exact quote"]',
      "[fig. 2]",
      "[fig. 2, p. 5]",
      "[p. 5, fig. 2]",
      '[第 3 页：“引用原文”]',
    ].join(" and "));
    expect(inline.filter((node) => node.type === "citation")).toEqual([
      {
        type: "citation",
        kind: "passage",
        page: 3,
        quote: "Exact quote",
        label: "[p. 3]",
      },
      { type: "citation", kind: "figure", figure: "2", label: "[fig. 2]" },
      { type: "citation", kind: "figure", page: 5, figure: "2", label: "[fig. 2, p. 5]" },
      { type: "citation", kind: "figure", page: 5, figure: "2", label: "[p. 5, fig. 2]" },
      {
        type: "citation",
        kind: "passage",
        page: 3,
        quote: "引用原文",
        label: "[第 3 页]",
      },
    ]);
  });
});

describe("incremental agent markdown parser", () => {
  it("freezes completed blocks and keeps their keys stable as the tail advances", () => {
    const parser = new IncrementalAgentMarkdownParser();
    const initialSource = "Para one.\n\nPara two.\n\nPara three.\n\nPara four.";
    const initial = parser.update(initialSource);
    expect(initial.frozen).toHaveLength(2);
    expect(initial.tail).toHaveLength(2);
    expect(blocksOf(initial)).toEqual(parseAgentMarkdown(initialSource));

    const nextSource = `${initialSource}\n\nPara five.`;
    const next = parser.update(nextSource);
    expect(next.generation).toBe(initial.generation);
    expect(next.frozen.map((entry) => entry.key)).toEqual([
      ...initial.frozen.map((entry) => entry.key),
      initial.tail[0]?.key,
    ]);
    expect(next.tail).toHaveLength(2);
    expect(blocksOf(next)).toEqual(parseAgentMarkdown(nextSource));
    expect(new Set(keysOf(next)).size).toBe(keysOf(next).length);
  });

  it("reuses the cached result for identical source and resets on non-append input", () => {
    const parser = new IncrementalAgentMarkdownParser();
    const source = "One.\n\nTwo.\n\nThree.\n\nFour.";
    const first = parser.update(source);
    expect(parser.update(source)).toBe(first);
    expect(first.frozen.length).toBeGreaterThan(0);

    const rewritten = "One.\n\nChanged.";
    const next = parser.update(rewritten);
    expect(next.generation).toBe(first.generation + 1);
    expect(next.frozen).toEqual([]);
    expect(blocksOf(next)).toEqual(parseAgentMarkdown(rewritten));
  });

  it("keeps frozen block snapshots immutable while reusing the frozen array", () => {
    const parser = new IncrementalAgentMarkdownParser();
    const source = "One.\n\nTwo.\n\nThree.\n\nFour.";
    const first = parser.update(source);
    const frozenReference = first.frozen;
    const frozenSnapshot = [...first.frozen];

    const appended = parser.update(`${source} more`);
    expect(appended.frozen).toBe(frozenReference);
    expect(first.frozen).toEqual(frozenSnapshot);

    const advanced = parser.update(`${source} more\n\nFive.`);
    expect(advanced.frozen).not.toBe(frozenReference);
    expect(first.frozen).toBe(frozenReference);
    expect(first.frozen).toEqual(frozenSnapshot);
    expect(advanced.frozen.slice(0, frozenSnapshot.length)).toEqual(frozenSnapshot);

    const settled = parser.update(`${source} more\n\nFive. tail`);
    expect(settled.frozen).toBe(advanced.frozen);
  });

  it("streams an unclosed code fence incrementally and settles after the closing fence", () => {
    const parser = new IncrementalAgentMarkdownParser();
    const chunks = [
      "Intro.\n\n```ts\n",
      "const answer = 42;\n",
      "const next = answer + 1;",
      "\nconsole.log(next);\n",
      "```\n\nAfter the fence.",
    ];
    let source = "";
    for (const chunk of chunks) {
      source += chunk;
      const result = parser.update(source);
      expect(blocksOf(result)).toEqual(parseAgentMarkdown(source));
    }
    const settled = parser.update(source);
    expect(settled.frozen).toHaveLength(1);
    expect(settled.tail).toHaveLength(2);
    expect(settled.tail[1]?.block).toEqual({
      type: "paragraph",
      children: [{ type: "text", text: "After the fence." }],
    });
  });

  it("handles large append-only streams with at most two unstable tail blocks", () => {
    const parser = new IncrementalAgentMarkdownParser();
    let source = "";
    for (let index = 0; index < 60; index += 1) {
      source += `Paragraph ${index} with **bold** and \`code\`.\n\n`;
      const result = parser.update(source);
      expect(result.tail.length).toBeLessThanOrEqual(2);
      expect(result.frozen.length + result.tail.length).toBe(index + 1);
      expect(blocksOf(result)).toEqual(parseAgentMarkdown(source));
    }
    const last = parser.update(source);
    expect(last.frozen).toHaveLength(58);
    expect(new Set(keysOf(last)).size).toBe(60);
  });

  it("normalizes CRLF and tabs while comparing append-only updates", () => {
    const parser = new IncrementalAgentMarkdownParser();
    const firstSource = "Title\r\n\r\n\tindented paragraph";
    const first = parser.update(firstSource);
    expect(blocksOf(first)).toEqual(parseAgentMarkdown(firstSource));

    const nextSource = `${firstSource}\r\n\r\n\`\`\`svg\r\n<svg viewBox=\"0 0 1 1\"></svg>`;
    const next = parser.update(nextSource);
    expect(blocksOf(next)).toEqual(parseAgentMarkdown(nextSource));
    expect(next.frozen).toHaveLength(1);
  });

  it("tracks the currently open fenced code block until its closing fence arrives", () => {
    const parser = new IncrementalAgentMarkdownParser();
    const opening = parser.update("Intro.\n\n```svg");
    expect(opening.openFenceKey).not.toBeNull();
    expect(opening.tail.at(-1)?.key).toBe(opening.openFenceKey);

    const partial = parser.update("Intro.\n\n```svg\n<svg viewBox=\"0 0 1 1\">");
    expect(partial.openFenceKey).toBe(partial.tail.at(-1)?.key);

    const closed = parser.update("Intro.\n\n```svg\n<svg viewBox=\"0 0 1 1\">\n</svg>\n```");
    expect(closed.openFenceKey).toBeNull();
    expect(closed.frozen.length + closed.tail.length).toBe(2);
  });
});
