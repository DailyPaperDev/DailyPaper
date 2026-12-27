import { safeSvgImageSrc } from "./svg";

export type MarkdownAlign = "left" | "center" | "right" | null;

export type MarkdownCitationKind = "page" | "passage" | "figure";

export interface MarkdownCitationTarget {
  kind?: MarkdownCitationKind;
  page?: number;
  pageEnd?: number;
  figure?: string;
  quote?: string;
  label: string;
}

export interface MarkdownCitationNode extends MarkdownCitationTarget {
  type: "citation";
  children?: MarkdownInlineNode[];
  targets?: MarkdownCitationTarget[];
}

export type MarkdownInlineNode =
  | { type: "text"; text: string }
  | { type: "strong"; children: MarkdownInlineNode[] }
  | { type: "em"; children: MarkdownInlineNode[] }
  | { type: "del"; children: MarkdownInlineNode[] }
  | { type: "code"; text: string }
  | { type: "link"; href: string; children: MarkdownInlineNode[] }
  | { type: "image"; src: string; alt: string }
  | MarkdownCitationNode
  | { type: "break" };

export type MarkdownBlock =
  | { type: "paragraph"; children: MarkdownInlineNode[] }
  | { type: "heading"; level: 1 | 2 | 3 | 4 | 5 | 6; children: MarkdownInlineNode[] }
  | { type: "code"; language?: string; code: string }
  | { type: "blockquote"; blocks: MarkdownBlock[] }
  | { type: "list"; ordered: boolean; start: number; items: MarkdownBlock[][] }
  | { type: "table"; align: MarkdownAlign[]; header: MarkdownInlineNode[][]; rows: MarkdownInlineNode[][][] }
  | { type: "hr" };

interface ListMarker {
  indent: string;
  ordered: boolean;
  start: number;
  content: string;
  contentIndent: number;
}

interface FenceMarker {
  indent: string;
  marker: string;
  language?: string;
}

const FENCE_OPEN_RE = /^( {0,3})(`{3,}|~{3,})[ \t]*([^`\s]*)[ \t]*$/;
const HEADING_RE = /^ {0,3}(#{1,6})(?:[ \t]+(.*))?[ \t]*$/;
const BLOCKQUOTE_RE = /^ {0,3}>[ \t]?(.*)$/;
const UNORDERED_LIST_RE = /^( *)([-+*])( +)(.*)$/;
const ORDERED_LIST_RE = /^( *)(\d{1,9})([.)])( +)(.*)$/;
const PAGE_CITATION_RE = /^\[(pp?)\.\s*(\d+)(?:\s*[-–—]\s*(\d+))?(?:\s*[,;:]\s*(?:(?:quote|quoted|q|引文|引用)\s*[:：]?\s*)?(?:"([^"]+)"|'([^']+)'|“([^”]+)”|「([^」]+)」))?\]/i;
const FIGURE_FIRST_CITATION_RE = /^\[(?:(?:fig(?:ure)?\.?)|图)\s*#?([A-Za-z]?\d+(?:\.\d+)?[A-Za-z]?)(?:\s*[,，;]?\s*(?:(?:pp?|pages?)\.?|第)\s*(\d+)\s*页?)?\]/i;
const FIGURE_AFTER_PAGE_CITATION_RE = /^\[(?:(?:pp?|pages?)\.?|第)\s*(\d+)\s*页?\s*[,，;]\s*(?:(?:fig(?:ure)?\.?)|图)\s*#?([A-Za-z]?\d+(?:\.\d+)?[A-Za-z]?)\]/i;
const ZH_PAGE_CITATION_RE = /^\[第\s*(\d+)\s*(?:[-–—至到]\s*(\d+)\s*)?页(?:\s*[,，:：]\s*(?:(?:引文|引用|q|quote)\s*[:：]?\s*)?(?:"([^"]+)"|'([^']+)'|“([^”]+)”|「([^」]+)」))?\]/i;
const CITATION_LINK_PREFIX = "dailypaper-cite:";
const ESCAPABLE = new Set([..."\\`*_{}[]()#+-.!~>|"]);
const TABLE_DELIMITER_CELL_RE = /^:?-{3,}:?$/;

function leadingSpaces(line: string): number {
  let count = 0;
  while (line[count] === " ") count += 1;
  return count;
}

function dedent(line: string, count: number): string {
  let removed = 0;
  while (removed < count && line[removed] === " ") removed += 1;
  return line.slice(removed);
}

function trimBlankLines(lines: readonly string[]): string[] {
  let start = 0;
  let end = lines.length;
  while (start < end && !lines[start].trim()) start += 1;
  while (end > start && !lines[end - 1].trim()) end -= 1;
  return lines.slice(start, end);
}

function matchFence(line: string): FenceMarker | null {
  const match = FENCE_OPEN_RE.exec(line);
  if (!match) return null;
  const marker: FenceMarker = { indent: match[1], marker: match[2] };
  if (match[3]) marker.language = match[3];
  return marker;
}

function isClosingFence(line: string, fence: FenceMarker): boolean {
  const trimmed = line.trim();
  if (trimmed.length < fence.marker.length) return false;
  if (leadingSpaces(line) > 3) return false;
  const character = fence.marker[0];
  return trimmed.split("").every((item) => item === character);
}

function matchHeading(line: string): { level: 1 | 2 | 3 | 4 | 5 | 6; text: string } | null {
  const match = HEADING_RE.exec(line);
  if (!match) return null;
  const text = (match[2] ?? "").replace(/[ \t]+#+[ \t]*$/, "").trim();
  return { level: match[1].length as 1 | 2 | 3 | 4 | 5 | 6, text };
}

function isHorizontalRule(line: string): boolean {
  return /^ {0,3}((\*[ \t]*){3,}|(-[ \t]*){3,}|(_[ \t]*){3,})$/.test(line);
}

function matchBlockquote(line: string): string | null {
  const match = BLOCKQUOTE_RE.exec(line);
  return match ? match[1] : null;
}

function matchListMarker(line: string): ListMarker | null {
  const unordered = UNORDERED_LIST_RE.exec(line);
  if (unordered) {
    return {
      indent: unordered[1],
      ordered: false,
      start: 1,
      content: unordered[4],
      contentIndent: unordered[1].length + 1 + unordered[3].length,
    };
  }
  const ordered = ORDERED_LIST_RE.exec(line);
  if (!ordered) return null;
  return {
    indent: ordered[1],
    ordered: true,
    start: Number(ordered[2]),
    content: ordered[5],
    contentIndent: ordered[1].length + ordered[2].length + 1 + ordered[4].length,
  };
}

function splitTableRow(line: string): string[] {
  let trimmed = line.trim();
  if (trimmed.startsWith("|")) trimmed = trimmed.slice(1);
  if (trimmed.endsWith("|")) {
    let backslashes = 0;
    for (let index = trimmed.length - 2; index >= 0 && trimmed[index] === "\\"; index -= 1) {
      backslashes += 1;
    }
    if (backslashes % 2 === 0) trimmed = trimmed.slice(0, -1);
  }
  const cells: string[] = [];
  let current = "";
  for (let index = 0; index < trimmed.length; index += 1) {
    const character = trimmed[index];
    if (character === "\\" && index + 1 < trimmed.length) {
      current += character + trimmed[index + 1];
      index += 1;
      continue;
    }
    if (character === "|") {
      cells.push(current.trim());
      current = "";
      continue;
    }
    current += character;
  }
  cells.push(current.trim());
  return cells;
}

function tableAlignment(cell: string): MarkdownAlign {
  if (cell.startsWith(":") && cell.endsWith(":")) return "center";
  if (cell.startsWith(":")) return "left";
  if (cell.endsWith(":")) return "right";
  return null;
}

function matchTableStart(
  lines: readonly string[],
  index: number,
): { header: string[]; delimiter: string[] } | null {
  if (index + 1 >= lines.length || !lines[index].includes("|")) return null;
  if (!lines[index + 1].includes("|") && !lines[index + 1].trim().startsWith(":")) return null;
  const header = splitTableRow(lines[index]);
  const delimiter = splitTableRow(lines[index + 1]);
  if (!header.length || header.length !== delimiter.length) return null;
  if (!delimiter.every((cell) => TABLE_DELIMITER_CELL_RE.test(cell))) return null;
  return { header, delimiter };
}

function parseTableAt(
  lines: readonly string[],
  index: number,
): { block: Extract<MarkdownBlock, { type: "table" }>; nextIndex: number } | null {
  const start = matchTableStart(lines, index);
  if (!start) return null;
  const { header, delimiter } = start;

  const align = delimiter.map(tableAlignment);
  const rows: MarkdownInlineNode[][][] = [];
  let nextIndex = index + 2;
  while (nextIndex < lines.length) {
    const line = lines[nextIndex];
    if (!line.trim() || !line.includes("|")) break;
    const cells = splitTableRow(line);
    rows.push(header.map((_, cellIndex) => parseInlineInternal(cells[cellIndex] ?? "", true)));
    nextIndex += 1;
  }
  return {
    block: {
      type: "table",
      align,
      header: header.map((cell) => parseInlineInternal(cell, true)),
      rows,
    },
    nextIndex,
  };
}

function isBlockBoundary(lines: readonly string[], index: number): boolean {
  const line = lines[index];
  if (!line.trim()) return true;
  return Boolean(
    matchFence(line)
    || matchHeading(line)
    || isHorizontalRule(line)
    || matchBlockquote(line) !== null
    || matchListMarker(line)
    || matchTableStart(lines, index),
  );
}

function parseListAt(
  lines: readonly string[],
  startIndex: number,
): { block: Extract<MarkdownBlock, { type: "list" }>; nextIndex: number } | null {
  const first = matchListMarker(lines[startIndex]);
  if (!first) return null;
  const baseIndent = first.indent.length;
  const ordered = first.ordered;
  const start = first.ordered ? first.start : 1;
  const items: MarkdownBlock[][] = [];
  let currentLines: string[] = [first.content];
  let itemIndent = first.contentIndent;
  let hasCurrentItem = true;
  let index = startIndex + 1;

  const flushItem = (): void => {
    if (!hasCurrentItem) return;
    const trimmed = trimBlankLines(currentLines);
    items.push(trimmed.length ? parseBlocks(trimmed) : []);
    currentLines = [];
    hasCurrentItem = false;
  };

  while (index < lines.length) {
    const line = lines[index];
    if (!line.trim()) {
      let lookahead = index + 1;
      while (lookahead < lines.length && !lines[lookahead].trim()) lookahead += 1;
      if (lookahead >= lines.length) {
        index = lookahead;
        break;
      }
      const nextLine = lines[lookahead];
      const nextMarker = matchListMarker(nextLine);
      const nextIsSibling = nextMarker
        && nextMarker.ordered === ordered
        && nextMarker.indent.length <= baseIndent + 1;
      if (nextIsSibling) {
        flushItem();
        index = lookahead;
        continue;
      }
      if (leadingSpaces(nextLine) > baseIndent) {
        currentLines.push("");
        index = lookahead;
        continue;
      }
      index = lookahead;
      break;
    }

    const marker = matchListMarker(line);
    if (marker && marker.indent.length <= baseIndent + 1) {
      if (marker.ordered !== ordered) break;
      flushItem();
      hasCurrentItem = true;
      currentLines = [marker.content];
      itemIndent = marker.contentIndent;
      index += 1;
      continue;
    }

    const indent = leadingSpaces(line);
    if (marker || indent > baseIndent) {
      const strip = marker ? baseIndent + 2 : Math.min(indent, itemIndent);
      currentLines.push(dedent(line, strip));
      index += 1;
      continue;
    }

    if (isBlockBoundary(lines, index)) break;
    currentLines.push(line);
    index += 1;
  }

  flushItem();
  return {
    block: { type: "list", ordered, start, items },
    nextIndex: index,
  };
}

interface BlockLineRange {
  start: number;
  end: number;
}

function parseBlocks(
  lines: readonly string[],
  ranges?: BlockLineRange[],
): MarkdownBlock[] {
  const blocks: MarkdownBlock[] = [];
  let index = 0;
  while (index < lines.length) {
    const line = lines[index];
    if (!line.trim()) {
      index += 1;
      continue;
    }
    const blockStart = index;
    const pushBlock = (block: MarkdownBlock, end: number): void => {
      blocks.push(block);
      ranges?.push({ start: blockStart, end });
    };

    const fence = matchFence(line);
    if (fence) {
      const codeLines: string[] = [];
      index += 1;
      while (index < lines.length) {
        if (isClosingFence(lines[index], fence)) {
          index += 1;
          break;
        }
        codeLines.push(dedent(lines[index], fence.indent.length));
        index += 1;
      }
      pushBlock({
        type: "code",
        ...(fence.language ? { language: fence.language } : {}),
        code: codeLines.join("\n"),
      }, index);
      continue;
    }

    const heading = matchHeading(line);
    if (heading) {
      index += 1;
      pushBlock({
        type: "heading",
        level: heading.level,
        children: parseInlineInternal(heading.text, true),
      }, index);
      continue;
    }

    if (isHorizontalRule(line)) {
      index += 1;
      pushBlock({ type: "hr" }, index);
      continue;
    }

    if (matchBlockquote(line) !== null) {
      const quoteLines: string[] = [];
      while (index < lines.length) {
        const quoted = matchBlockquote(lines[index]);
        if (quoted === null) break;
        quoteLines.push(quoted);
        index += 1;
      }
      pushBlock({ type: "blockquote", blocks: parseBlocks(quoteLines) }, index);
      continue;
    }

    const table = parseTableAt(lines, index);
    if (table) {
      index = table.nextIndex;
      pushBlock(table.block, index);
      continue;
    }

    const list = parseListAt(lines, index);
    if (list) {
      index = list.nextIndex;
      pushBlock(list.block, index);
      continue;
    }

    const paragraphLines: string[] = [];
    while (index < lines.length) {
      const current = lines[index];
      if (!current.trim()) break;
      if (paragraphLines.length > 0 && isBlockBoundary(lines, index)) break;
      paragraphLines.push(current.replace(/^ {0,3}/, ""));
      index += 1;
    }
    const text = paragraphLines.join("\n").trim();
    if (text) pushBlock({ type: "paragraph", children: parseInlineInternal(text, true) }, index);
  }
  return blocks;
}

function normalizeMarkdownSource(source: string): string {
  return source.replace(/\r\n?/g, "\n").replace(/\t/g, "    ");
}

export function parseAgentMarkdown(source: string): MarkdownBlock[] {
  if (!source || !source.trim()) return [];
  const normalized = normalizeMarkdownSource(source);
  return parseBlocks(normalized.split("\n"));
}

export interface PositionedAgentMarkdownBlock {
  block: MarkdownBlock;
  key: number;
}

export interface IncrementalAgentMarkdownBlocks {
  frozen: readonly PositionedAgentMarkdownBlock[];
  tail: readonly PositionedAgentMarkdownBlock[];
  generation: number;
  openFenceKey: number | null;
}

interface PositionedBlockInternal extends PositionedAgentMarkdownBlock {
  startOffset: number;
  endOffset: number;
}

interface OpenFenceState {
  marker: string;
  indent: string;
  language?: string;
  tail: PositionedBlockInternal[];
  pendingStart: number;
  valuePrefix: string;
}

const UNSTABLE_TAIL_BLOCKS = 2;

function lineStartOffsets(lines: readonly string[]): number[] {
  const starts = new Array<number>(lines.length);
  let offset = 0;
  for (let index = 0; index < lines.length; index += 1) {
    starts[index] = offset;
    offset += lines[index].length + 1;
  }
  return starts;
}

function lineBoundaryOffset(starts: readonly number[], length: number, lineIndex: number): number {
  return lineIndex < starts.length ? starts[lineIndex] : length;
}

function parsePositionedBlocks(
  normalizedSource: string,
  baseOffset: number,
): PositionedBlockInternal[] {
  if (!normalizedSource || !normalizedSource.trim()) return [];
  const lines = normalizedSource.split("\n");
  const starts = lineStartOffsets(lines);
  const ranges: BlockLineRange[] = [];
  const blocks = parseBlocks(lines, ranges);
  return blocks.map((block, index) => {
    const range = ranges[index] ?? { start: 0, end: lines.length };
    const startOffset = lineBoundaryOffset(starts, normalizedSource.length, range.start);
    const endOffset = lineBoundaryOffset(starts, normalizedSource.length, range.end);
    return {
      block,
      key: baseOffset + startOffset,
      startOffset: baseOffset + startOffset,
      endOffset: baseOffset + endOffset,
    };
  });
}

function publicBlock(entry: PositionedBlockInternal): PositionedAgentMarkdownBlock {
  return { block: entry.block, key: entry.key };
}

function containsClosingFence(text: string, marker: string): boolean {
  const fence: FenceMarker = { indent: "", marker };
  for (const line of text.split("\n")) {
    if (isClosingFence(line, fence)) return true;
  }
  return false;
}

function unclosedFenceKey(
  fullText: string,
  tail: PositionedBlockInternal[],
): number | null {
  const entry = tail[tail.length - 1];
  if (!entry || entry.block.type !== "code" || entry.endOffset !== fullText.length) return null;
  const openingLineEnd = fullText.indexOf("\n", entry.startOffset);
  const openingLine = openingLineEnd < 0
    ? fullText.slice(entry.startOffset)
    : fullText.slice(entry.startOffset, openingLineEnd);
  if (!matchFence(openingLine)) return null;
  if (openingLineEnd < 0) return entry.key;
  const fence = matchFence(openingLine) as FenceMarker;
  return containsClosingFence(fullText.slice(openingLineEnd + 1), fence.marker)
    ? null
    : entry.key;
}

function parseFenceFragment(
  fence: Pick<OpenFenceState, "indent" | "marker" | "language">,
  fragment: string,
): string | undefined {
  const source = `${fence.indent}${fence.marker}\n${fragment}`;
  const blocks = parseBlocks(source.split("\n"));
  if (blocks.length !== 1) return undefined;
  const block = blocks[0];
  if (block.type !== "code" || block.language !== fence.language) return undefined;
  return block.code;
}

function detectOpenFence(
  fullText: string,
  tail: PositionedBlockInternal[],
): OpenFenceState | null {
  const entry = tail[tail.length - 1];
  if (!entry || entry.block.type !== "code") return null;
  if (entry.endOffset !== fullText.length) return null;
  const openingLineEnd = fullText.indexOf("\n", entry.startOffset);
  if (openingLineEnd < 0) return null;
  const openingLine = fullText.slice(entry.startOffset, openingLineEnd);
  const fence = matchFence(openingLine);
  if (!fence) return null;
  const contentStart = openingLineEnd + 1;
  const content = fullText.slice(contentStart);
  if (containsClosingFence(content, fence.marker)) return null;

  let pendingStart = fullText.length;
  let valuePrefix = entry.block.code;
  if (!content.endsWith("\n")) {
    const lastNewline = content.lastIndexOf("\n");
    pendingStart = lastNewline < 0 ? contentStart : contentStart + lastNewline + 1;
    const pendingText = fullText.slice(pendingStart);
    const pendingValue = parseFenceFragment(fence, pendingText);
    if (pendingValue === undefined || !valuePrefix.endsWith(pendingValue)) return null;
    valuePrefix = valuePrefix.slice(0, valuePrefix.length - pendingValue.length);
  }
  return {
    marker: fence.marker,
    indent: fence.indent,
    ...(fence.language ? { language: fence.language } : {}),
    tail,
    pendingStart,
    valuePrefix,
  };
}

function updateOpenFence(
  state: OpenFenceState,
  text: string,
): { tail: PositionedBlockInternal[]; state: OpenFenceState } | undefined {
  const pending = text.slice(state.pendingStart);
  if (containsClosingFence(pending, state.marker)) return undefined;
  const lastNewline = pending.lastIndexOf("\n");
  const stableLength = lastNewline + 1;
  const stableText = stableLength > 0 ? pending.slice(0, stableLength) : "";
  const pendingText = pending.slice(stableLength);
  let valuePrefix = state.valuePrefix;
  if (stableText) {
    const stableValue = parseFenceFragment(state, stableText);
    if (stableValue === undefined) return undefined;
    valuePrefix += stableValue;
  }
  const pendingValue = parseFenceFragment(state, pendingText);
  if (pendingValue === undefined) return undefined;
  const code = valuePrefix + pendingValue;
  const lastIndex = state.tail.length - 1;
  const previous = state.tail[lastIndex] as PositionedBlockInternal;
  const updated: PositionedBlockInternal = {
    ...previous,
    block: {
      type: "code",
      ...(state.language ? { language: state.language } : {}),
      code,
    },
    endOffset: text.length,
  };
  const tail = state.tail.map((entry, index) => (index === lastIndex ? updated : entry));
  return {
    tail,
    state: {
      ...state,
      tail,
      pendingStart: state.pendingStart + stableLength,
      valuePrefix,
    },
  };
}

export class IncrementalAgentMarkdownParser {
  private previousRaw = "";
  private previousText = "";
  private tailStartOffset = 0;
  private frozenBlocks: PositionedBlockInternal[] = [];
  private frozenPublic: PositionedAgentMarkdownBlock[] = [];
  private hasContent = false;
  private openFence: OpenFenceState | null = null;
  private generation = 0;
  private cached: IncrementalAgentMarkdownBlocks | null = null;

  update(source: string): IncrementalAgentMarkdownBlocks {
    const raw = source ?? "";
    if (raw === this.previousRaw && this.cached) return this.cached;
    const appendOnly = this.previousRaw !== "" && raw.startsWith(this.previousRaw);
    let normalized: string;
    if (appendOnly) {
      let appended = raw.slice(this.previousRaw.length);
      if (this.previousRaw.endsWith("\r") && appended.startsWith("\n")) {
        appended = appended.slice(1);
      }
      normalized = this.previousText + normalizeMarkdownSource(appended);
    } else {
      normalized = normalizeMarkdownSource(raw);
    }
    if (!appendOnly && !normalized.startsWith(this.previousText)) {
      this.tailStartOffset = 0;
      this.frozenBlocks = [];
      this.frozenPublic = [];
      this.openFence = null;
      this.generation += 1;
    }
    this.previousRaw = raw;
    const previousText = this.previousText;
    this.previousText = normalized;
    if (previousText !== "" && this.openFence) {
      const incremental = updateOpenFence(this.openFence, normalized);
      if (incremental) {
        this.openFence = incremental.state;
        this.cached = {
          frozen: this.frozenPublic,
          tail: incremental.tail.map(publicBlock),
          generation: this.generation,
          openFenceKey: unclosedFenceKey(normalized, incremental.tail),
        };
        return this.cached;
      }
      this.openFence = null;
    }
    this.hasContent = appendOnly && this.hasContent ? true : /\S/.test(normalized);
    if (!this.hasContent) {
      this.tailStartOffset = 0;
      this.frozenBlocks = [];
      this.frozenPublic = [];
      this.cached = { frozen: [], tail: [], generation: this.generation, openFenceKey: null };
      return this.cached;
    }

    const tailSource = normalized.slice(this.tailStartOffset);
    let tail = parsePositionedBlocks(tailSource, this.tailStartOffset);
    if (tail.length > UNSTABLE_TAIL_BLOCKS) {
      const freezeCount = tail.length - UNSTABLE_TAIL_BLOCKS;
      const toFreeze = tail.slice(0, freezeCount);
      this.frozenBlocks.push(...toFreeze);
      this.frozenPublic = this.frozenPublic.concat(toFreeze.map(publicBlock));
      const lastEnd = toFreeze[toFreeze.length - 1]?.endOffset ?? this.tailStartOffset;
      if (lastEnd > this.tailStartOffset) this.tailStartOffset = lastEnd;
      tail = tail.slice(freezeCount);
    }
    this.cached = {
      frozen: this.frozenPublic,
      tail: tail.map(publicBlock),
      generation: this.generation,
      openFenceKey: unclosedFenceKey(normalized, tail),
    };
    this.openFence = detectOpenFence(normalized, tail);
    return this.cached;
  }
}

function pushText(nodes: MarkdownInlineNode[], text: string): void {
  if (!text) return;
  const last = nodes[nodes.length - 1];
  if (last && last.type === "text") {
    last.text += text;
    return;
  }
  nodes.push({ type: "text", text });
}

function isAsciiAlphanumeric(value: string | undefined): boolean {
  return Boolean(value && /[A-Za-z0-9]/.test(value));
}

function isWhitespace(value: string | undefined): boolean {
  return value === undefined || /\s/.test(value);
}

function isSafeHttpUrl(value: string): boolean {
  if (!/^https?:\/\/\S+$/i.test(value)) return false;
  return !/[\u0000-\u001f\u007f]/.test(value);
}

function countRun(text: string, start: number, character: string): number {
  let length = 0;
  while (text[start + length] === character) length += 1;
  return length;
}

function findBacktickClose(text: string, from: number, runLength: number): number {
  let index = from;
  while (index < text.length) {
    if (text[index] === "`") {
      const run = countRun(text, index, "`");
      if (run === runLength) return index;
      index += run;
      continue;
    }
    index += 1;
  }
  return -1;
}

function findClosingBracket(text: string, start: number): number {
  let depth = 1;
  for (let index = start; index < text.length; index += 1) {
    const character = text[index];
    if (character === "\\") {
      index += 1;
      continue;
    }
    if (character === "[") {
      depth += 1;
      continue;
    }
    if (character === "]") {
      depth -= 1;
      if (depth === 0) return index;
      continue;
    }
    if (character === "\n") return -1;
  }
  return -1;
}

function findClosingParen(text: string, start: number): number {
  let depth = 1;
  for (let index = start; index < text.length; index += 1) {
    const character = text[index];
    if (character === "\\") {
      index += 1;
      continue;
    }
    if (character === "(") {
      depth += 1;
      continue;
    }
    if (character === ")") {
      depth -= 1;
      if (depth === 0) return index;
      continue;
    }
    if (character === "\n") return -1;
  }
  return -1;
}

function matchCitation(text: string, index: number): { node: MarkdownCitationNode; next: number } | null {
  const source = text.slice(index);
  const validPage = (value: string | undefined): number | undefined => {
    if (!value) return undefined;
    const page = Number(value);
    return Number.isSafeInteger(page) && page >= 1 ? page : undefined;
  };
  const validFigure = (value: string | undefined): string | undefined => {
    const figure = value?.trim();
    return figure && /\d/.test(figure) ? figure : undefined;
  };
  const quoted = (...groups: Array<string | undefined>): string | undefined => {
    const value = groups.find((group) => group !== undefined)?.trim();
    return value || undefined;
  };
  const finish = (
    match: RegExpExecArray,
    node: Omit<MarkdownCitationNode, "type" | "label">,
    baseLabel?: string,
  ): { node: MarkdownCitationNode; next: number } | null => {
    const next = index + match[0].length;
    if (text[next] === "(") return null;
    const label = baseLabel ?? match[0];
    return {
      node: { type: "citation", ...node, label },
      next,
    };
  };
  const baseCitationLabel = (match: RegExpExecArray): string => {
    if (!/[，,;:：]/.test(match[0])) return match[0];
    const separator = match[0].search(/[，,;:：]/);
    return `${match[0].slice(0, separator).trim()}]`;
  };

  const figureFirst = FIGURE_FIRST_CITATION_RE.exec(source);
  if (figureFirst) {
    const figure = validFigure(figureFirst[1]);
    const page = validPage(figureFirst[2]);
    if (!figure) return null;
    return finish(figureFirst, {
      kind: "figure",
      figure,
      ...(page !== undefined ? { page } : {}),
    });
  }

  const figureAfterPage = FIGURE_AFTER_PAGE_CITATION_RE.exec(source);
  if (figureAfterPage) {
    const page = validPage(figureAfterPage[1]);
    const figure = validFigure(figureAfterPage[2]);
    if (page === undefined || !figure) return null;
    return finish(figureAfterPage, {
      kind: "figure",
      page,
      figure,
    });
  }

  const chinesePage = ZH_PAGE_CITATION_RE.exec(source);
  if (chinesePage) {
    const page = validPage(chinesePage[1]);
    if (page === undefined) return null;
    let pageEnd = validPage(chinesePage[2]);
    if (pageEnd !== undefined && pageEnd < page) pageEnd = undefined;
    const quote = quoted(chinesePage[3], chinesePage[4], chinesePage[5], chinesePage[6]);
    return finish(chinesePage, {
      ...(quote !== undefined ? { kind: "passage" as const, quote } : {}),
      page,
      ...(pageEnd !== undefined ? { pageEnd } : {}),
    }, quote !== undefined ? baseCitationLabel(chinesePage) : undefined);
  }

  const pageCitation = PAGE_CITATION_RE.exec(source);
  if (!pageCitation) return null;
  const page = validPage(pageCitation[2]);
  if (page === undefined) return null;
  let pageEnd = validPage(pageCitation[3]);
  if (pageEnd !== undefined && pageEnd < page) pageEnd = undefined;
  const quote = quoted(pageCitation[4], pageCitation[5], pageCitation[6], pageCitation[7]);
  return finish(pageCitation, {
    ...(quote !== undefined ? { kind: "passage" as const, quote } : {}),
    page,
    ...(pageEnd !== undefined ? { pageEnd } : {}),
  }, quote !== undefined ? baseCitationLabel(pageCitation) : undefined);
}

function citationQuoteClose(character: string): string | null {
  switch (character) {
    case '"':
      return '"';
    case "'":
      return "'";
    case "“":
      return "”";
    case "「":
      return "」";
    default:
      return null;
  }
}

function findClosingCitationParen(text: string, start: number): number {
  let depth = 1;
  let quoteClose: string | null = null;
  let escaped = false;
  for (let index = start; index < text.length; index += 1) {
    const character = text[index];
    if (escaped) {
      escaped = false;
      continue;
    }
    if (character === "\\") {
      escaped = true;
      continue;
    }
    if (quoteClose) {
      if (character === quoteClose) quoteClose = null;
      continue;
    }
    const openedQuote = citationQuoteClose(character);
    if (openedQuote) {
      quoteClose = openedQuote;
      continue;
    }
    if (character === "(") {
      depth += 1;
      continue;
    }
    if (character === ")") {
      depth -= 1;
      if (depth === 0) return index;
      continue;
    }
    if (character === "\n") return -1;
  }
  return -1;
}

function splitCitationTargetSpecs(source: string): string[] {
  const specs: string[] = [];
  let buffer = "";
  let quoteClose: string | null = null;
  let escaped = false;
  const flush = (): void => {
    const value = buffer.trim();
    if (value) specs.push(value);
    buffer = "";
  };
  for (const character of source) {
    if (escaped) {
      buffer += character;
      escaped = false;
      continue;
    }
    if (character === "\\") {
      buffer += character;
      escaped = true;
      continue;
    }
    if (quoteClose) {
      buffer += character;
      if (character === quoteClose) quoteClose = null;
      continue;
    }
    const openedQuote = citationQuoteClose(character);
    if (openedQuote) {
      quoteClose = openedQuote;
      buffer += character;
      continue;
    }
    if (character === ";" || character === "|") {
      flush();
      continue;
    }
    buffer += character;
  }
  flush();
  return specs;
}

function normalizeCitationTargetSpec(spec: string): string {
  let value = spec.trim();
  if (!value) return "";
  if (value.startsWith("[") && value.endsWith("]")) value = value.slice(1, -1).trim();
  if (/^pages\b/i.test(value)) value = value.replace(/^pages\b\.?\s*/i, "pp. ");
  else if (/^page\b/i.test(value)) value = value.replace(/^page\b\.?\s*/i, "p. ");
  else if (/^pp\.?\s*/i.test(value)) value = value.replace(/^pp\.?\s*/i, "pp. ");
  else if (/^p\.?\s*/i.test(value)) value = value.replace(/^p\.?\s*/i, "p. ");
  else if (/^(?:fig(?:ure)?\.?)\s*/i.test(value)) value = value.replace(/^(?:fig(?:ure)?\.?)\s*/i, "fig. ");
  else if (/^图\s*#?/.test(value)) value = value.replace(/^图\s*#?/, "图 ");
  else if (/^第\s*/.test(value)) value = value.replace(/^第\s*/, "第 ");
  else if (/^\d+$/.test(value)) value = `p. ${value}`;
  return value;
}

function parseCitationTargetSpec(spec: string): MarkdownCitationTarget | null {
  const normalized = normalizeCitationTargetSpec(spec);
  if (!normalized) return null;
  const wrapped = `[${normalized}]`;
  const parsed = matchCitation(wrapped, 0);
  if (!parsed || parsed.next !== wrapped.length) return null;
  const node = parsed.node;
  const target: MarkdownCitationTarget = { label: spec.trim() };
  if (node.kind !== undefined) target.kind = node.kind;
  if (node.page !== undefined) target.page = node.page;
  if (node.pageEnd !== undefined) target.pageEnd = node.pageEnd;
  if (node.figure !== undefined) target.figure = node.figure;
  if (node.quote !== undefined) target.quote = node.quote;
  return target;
}

function parseCitationLinkTargets(destination: string): MarkdownCitationTarget[] | null {
  if (!destination.trimStart().toLowerCase().startsWith(CITATION_LINK_PREFIX)) return null;
  const body = destination.trimStart().slice(CITATION_LINK_PREFIX.length).trim();
  if (!body) return null;
  const parse = (value: string): MarkdownCitationTarget[] => {
    const targets: MarkdownCitationTarget[] = [];
    for (const spec of splitCitationTargetSpecs(value)) {
      const target = parseCitationTargetSpec(spec);
      if (target) targets.push(target);
    }
    return targets;
  };
  const candidates = [body];
  if (/%[0-9a-f]{2}/i.test(body)) {
    try {
      const decoded = decodeURIComponent(body);
      if (decoded !== body) candidates.unshift(decoded);
    } catch {}
  }
  for (const candidate of candidates) {
    const targets = parse(candidate);
    if (targets.length) return targets;
  }
  return null;
}

function parseLinkAt(
  text: string,
  index: number,
  image = false,
): { node: MarkdownInlineNode; next: number } | null {
  const labelStart = image ? index + 2 : index + 1;
  const labelEnd = findClosingBracket(text, labelStart);
  if (labelEnd < 0 || text[labelEnd + 1] !== "(") return null;
  const destinationStart = labelEnd + 2;
  const citationLink = !image
    && text.slice(destinationStart).trimStart().toLowerCase().startsWith(CITATION_LINK_PREFIX);
  const close = citationLink
    ? findClosingCitationParen(text, destinationStart)
    : findClosingParen(text, destinationStart);
  if (close < 0) return null;
  let destination = text.slice(destinationStart, close).trim();
  const label = text.slice(labelStart, labelEnd);
  if (citationLink) {
    const targets = parseCitationLinkTargets(destination);
    if (!targets?.length) return null;
    const primary = targets[0];
    if (!primary) return null;
    const node: MarkdownCitationNode = {
      type: "citation",
      label: label.trim() || targets.map((target) => target.label).join("; "),
      children: parseInlineInternal(label, false),
      targets,
    };
    if (primary.kind !== undefined) node.kind = primary.kind;
    if (primary.page !== undefined) node.page = primary.page;
    if (primary.pageEnd !== undefined) node.pageEnd = primary.pageEnd;
    if (primary.figure !== undefined) node.figure = primary.figure;
    if (primary.quote !== undefined) node.quote = primary.quote;
    return { node, next: close + 1 };
  }
  if (destination.startsWith("<")) {
    const end = destination.indexOf(">");
    if (end < 0) return null;
    destination = destination.slice(1, end).trim();
  } else {
    const match = /^(\S+)(?:\s+["'(].*)?$/.exec(destination);
    if (!match) return null;
    destination = match[1];
  }
  if (image) {
    const svgSrc = safeSvgImageSrc(destination);
    if (svgSrc) {
      return {
        node: { type: "image", src: svgSrc, alt: label.trim() || "SVG" },
        next: close + 1,
      };
    }
    if (!isSafeHttpUrl(destination)) return null;
    return {
      node: {
        type: "link",
        href: destination,
        children: [{ type: "text", text: label.trim() || destination }],
      },
      next: close + 1,
    };
  }
  if (!isSafeHttpUrl(destination)) return null;
  return {
    node: { type: "link", href: destination, children: parseInlineInternal(label, false) },
    next: close + 1,
  };
}

function parseAutolinkAt(
  text: string,
  index: number,
): { node: Extract<MarkdownInlineNode, { type: "link" }>; next: number } | null {
  const close = text.indexOf(">", index + 1);
  if (close < 0) return null;
  const inner = text.slice(index + 1, close);
  if (!isSafeHttpUrl(inner)) return null;
  return {
    node: { type: "link", href: inner, children: [{ type: "text", text: inner }] },
    next: close + 1,
  };
}

function findClosingMarker(text: string, from: number, marker: string): number {
  let index = from;
  while (index <= text.length - marker.length) {
    if (text[index] === "\\") {
      index += 2;
      continue;
    }
    if (text.startsWith(marker, index)) return index;
    index += 1;
  }
  return -1;
}

function findClosingSingleMarker(text: string, from: number, marker: string, underscore: boolean): number {
  let index = from;
  while (index < text.length) {
    if (text[index] === "\\") {
      index += 2;
      continue;
    }
    if (text[index] === marker) {
      if (text[index + 1] === marker) {
        index += 2;
        continue;
      }
      if (underscore && isAsciiAlphanumeric(text[index + 1])) {
        index += 1;
        continue;
      }
      return index;
    }
    index += 1;
  }
  return -1;
}

function parseInlineInternal(text: string, allowCitations: boolean): MarkdownInlineNode[] {
  const nodes: MarkdownInlineNode[] = [];
  let buffer = "";
  let index = 0;

  const flush = (): void => {
    if (!buffer) return;
    pushText(nodes, buffer);
    buffer = "";
  };

  while (index < text.length) {
    const character = text[index];

    if (character === "\n") {
      flush();
      nodes.push({ type: "break" });
      index += 1;
      continue;
    }

    if (character === "\\" && index + 1 < text.length && ESCAPABLE.has(text[index + 1])) {
      buffer += text[index + 1];
      index += 2;
      continue;
    }

    if (character === "`") {
      const run = countRun(text, index, "`");
      const close = findBacktickClose(text, index + run, run);
      if (close >= 0) {
        flush();
        let code = text.slice(index + run, close).replace(/\n/g, " ");
        if (code.length >= 2 && code.startsWith(" ") && code.endsWith(" ") && code.trim().length > 0) {
          code = code.slice(1, -1);
        }
        nodes.push({ type: "code", text: code });
        index = close + run;
        continue;
      }
    }

    if (character === "!" && text[index + 1] === "[") {
      const link = parseLinkAt(text, index, true);
      if (link) {
        flush();
        nodes.push(link.node);
        index = link.next;
        continue;
      }
    }

    if (character === "[") {
      if (allowCitations) {
        const citation = matchCitation(text, index);
        if (citation) {
          flush();
          nodes.push(citation.node);
          index = citation.next;
          continue;
        }
      }
      const link = parseLinkAt(text, index);
      if (link) {
        flush();
        nodes.push(link.node);
        index = link.next;
        continue;
      }
    }

    if (character === "<") {
      const autolink = parseAutolinkAt(text, index);
      if (autolink) {
        flush();
        nodes.push(autolink.node);
        index = autolink.next;
        continue;
      }
    }

    if (character === "~" && text[index + 1] === "~") {
      const close = findClosingMarker(text, index + 2, "~~");
      if (close > index + 2) {
        flush();
        nodes.push({ type: "del", children: parseInlineInternal(text.slice(index + 2, close), allowCitations) });
        index = close + 2;
        continue;
      }
    }

    if ((character === "*" || character === "_") && text[index + 1] === character && text[index + 2] === character) {
      const marker = character.repeat(3);
      const close = findClosingMarker(text, index + 3, marker);
      if (close > index + 3) {
        flush();
        nodes.push({
          type: "strong",
          children: [{ type: "em", children: parseInlineInternal(text.slice(index + 3, close), allowCitations) }],
        });
        index = close + 3;
        continue;
      }
    }

    if ((character === "*" || character === "_") && text[index + 1] === character) {
      const canOpen = character !== "_" || !isAsciiAlphanumeric(text[index - 1]);
      const close = canOpen ? findClosingMarker(text, index + 2, character + character) : -1;
      if (close > index + 2 && !isWhitespace(text[index + 2]) && !isWhitespace(text[close - 1])) {
        flush();
        nodes.push({ type: "strong", children: parseInlineInternal(text.slice(index + 2, close), allowCitations) });
        index = close + 2;
        continue;
      }
    }

    if (character === "*" || character === "_") {
      const canOpen = !isWhitespace(text[index + 1])
        && (character !== "_" || !isAsciiAlphanumeric(text[index - 1]))
        && text[index + 1] !== character;
      const close = canOpen
        ? findClosingSingleMarker(text, index + 1, character, character === "_")
        : -1;
      if (close > index + 1 && !isWhitespace(text[close - 1])) {
        flush();
        nodes.push({ type: "em", children: parseInlineInternal(text.slice(index + 1, close), allowCitations) });
        index = close + 1;
        continue;
      }
    }

    buffer += character;
    index += 1;
  }

  flush();
  return nodes;
}

export function parseAgentMarkdownInline(source: string): MarkdownInlineNode[] {
  return parseInlineInternal(source, true);
}
