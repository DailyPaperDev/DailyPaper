export type AgentToolCategory =
  | "read"
  | "search"
  | "vision"
  | "citation"
  | "annotate"
  | "navigation"
  | "conversation";

export interface AgentToolDescriptor {
  name: string;
  labelKey: string;
  descriptionKey: string;
  icon: string;
  category: AgentToolCategory;
  requiresApproval?: boolean;
  summarizeInput?: (input: unknown) => string | undefined;
  summarizeOutput?: (output: unknown) => string | undefined;
}

type UnknownRecord = Record<string, unknown>;

function isRecord(value: unknown): value is UnknownRecord {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function asString(value: unknown): string | undefined {
  return typeof value === "string" && value.trim() ? value.trim() : undefined;
}

function asScalarString(value: unknown): string | undefined {
  return typeof value === "number" && Number.isFinite(value)
    ? String(value)
    : asString(value);
}

function asFiniteNumber(value: unknown): number | undefined {
  return typeof value === "number" && Number.isFinite(value) ? value : undefined;
}

function truncate(text: string, maxLength = 64): string {
  const compact = text.replace(/\s+/g, " ").trim();
  if (compact.length <= maxLength) return compact;
  return `${compact.slice(0, Math.max(0, maxLength - 1)).trimEnd()}…`;
}

function quoted(text: string, maxLength = 48): string {
  return `“${truncate(text, maxLength)}”`;
}

function pageNumberFromRecord(record: UnknownRecord): number | undefined {
  const pageNumber = asFiniteNumber(record.pageNumber);
  if (pageNumber !== undefined) return Math.max(1, Math.floor(pageNumber));
  const page = asFiniteNumber(record.page);
  if (page !== undefined) return Math.max(1, Math.floor(page));
  const pageIndex = asFiniteNumber(record.pageIndex);
  if (pageIndex !== undefined) return Math.max(1, Math.floor(pageIndex) + 1);
  return undefined;
}

function pageFromInput(input: unknown): string | undefined {
  if (typeof input === "number" && Number.isFinite(input)) return `Page ${Math.max(1, Math.floor(input))}`;
  if (!isRecord(input)) return undefined;
  const page = pageNumberFromRecord(input);
  return page === undefined ? undefined : `Page ${page}`;
}

function countOf(value: unknown, keys: readonly string[]): number | undefined {
  if (Array.isArray(value)) return value.length;
  if (!isRecord(value)) return undefined;
  for (const key of keys) {
    const candidate = value[key];
    if (Array.isArray(candidate)) return candidate.length;
    const number = asFiniteNumber(candidate);
    if (number !== undefined) return Math.max(0, Math.round(number));
  }
  return undefined;
}

function outputText(value: unknown): string | undefined {
  if (typeof value === "string") return value;
  if (!isRecord(value)) return undefined;
  return asString(value.text) ?? asString(value.markdown) ?? asString(value.summary) ?? asString(value.caption);
}

function searchInputSummary(input: unknown): string | undefined {
  if (!isRecord(input)) return genericSummary(input);
  const url = asString(input.url);
  if (url) return truncate(url, 64);
  const query = asString(input.query) ?? asString(input.text);
  if (!query) return undefined;
  const source = asString(input.source);
  return [quoted(query, 44), source && source !== "auto" ? source : undefined]
    .filter(Boolean)
    .join(" · ");
}

function searchOutputSummary(output: unknown): string | undefined {
  if (!isRecord(output)) return genericSummary(output);
  const mode = asString(output.mode);
  if (mode === "url") {
    const lineCount = asFiniteNumber(output.lineCount);
    const characterCount = asFiniteNumber(output.characterCount);
    const parts: string[] = [];
    if (lineCount !== undefined) parts.push(`${Math.max(0, Math.round(lineCount))} lines`);
    if (characterCount !== undefined) parts.push(`${Math.max(0, Math.round(characterCount))} chars`);
    if (parts.length > 0) return parts.join(" · ");
  }
  const count = countOf(output, ["results", "items", "hits"]);
  return count === undefined ? genericSummary(output) : `${count} results`;
}

function readTextInputSummary(input: unknown): string | undefined {
  if (!isRecord(input)) return genericSummary(input);
  const fileId = asString(input.fileId);
  if (!fileId) return undefined;
  const parts = [`file ${truncate(fileId, 32)}`];
  const startLine = asFiniteNumber(input.startLine);
  const startColumn = asFiniteNumber(input.startColumn);
  if (startLine !== undefined) {
    const line = `L${Math.max(1, Math.floor(startLine))}`;
    parts.push(startColumn !== undefined && startColumn > 1
      ? `${line}:${Math.floor(startColumn)}`
      : line);
  }
  const maxLines = asFiniteNumber(input.maxLines);
  if (maxLines !== undefined) parts.push(`${Math.max(1, Math.floor(maxLines))} lines max`);
  return parts.join(" · ");
}

function readTextOutputSummary(output: unknown): string | undefined {
  if (!isRecord(output)) return genericSummary(output);
  const lineCount = asFiniteNumber(output.returnedLineCount);
  const characterCount = asFiniteNumber(output.contentCharacterCount);
  const parts: string[] = [];
  if (lineCount !== undefined) parts.push(`${Math.max(0, Math.round(lineCount))} lines`);
  if (characterCount !== undefined) parts.push(`${Math.max(0, Math.round(characterCount))} chars`);
  if (output.truncated === true) parts.push("truncated");
  return parts.length > 0 ? parts.join(" · ") : genericSummary(output);
}

function stringArray(value: unknown): string[] {
  if (!Array.isArray(value)) return [];
  return value
    .map((item) => asString(item))
    .filter((item): item is string => Boolean(item));
}

function readPaperSectionsInputSummary(input: unknown): string | undefined {
  if (!isRecord(input)) return genericSummary(input);
  const single = asString(input.section)
    ?? asString(input.sectionId)
    ?? asString(input.section_id);
  const sections = [
    ...(single ? [single] : []),
    ...stringArray(input.sections),
  ];
  if (sections.length === 0) return undefined;
  const label = sections.length === 1
    ? truncate(sections[0]!, 40)
    : `${truncate(sections[0]!, 32)} +${sections.length - 1}`;
  const startOffset = asFiniteNumber(input.startOffset);
  return startOffset !== undefined && startOffset > 0
    ? `${label} · from ${Math.floor(startOffset)}`
    : label;
}

function readPaperSectionsOutputSummary(output: unknown): string | undefined {
  if (!isRecord(output)) return genericSummary(output);
  if (asString(output.mode) === "list") {
    const count = countOf(output, ["sections", "items"]);
    return count === undefined ? genericSummary(output) : `${count} sections`;
  }
  const parts: string[] = [];
  const count = countOf(output, ["sections"]);
  if (count !== undefined) parts.push(`${count} sections`);
  const characterCount = asFiniteNumber(output.returnedCharacterCount);
  if (characterCount !== undefined) {
    parts.push(`${Math.max(0, Math.round(characterCount))} chars`);
  }
  if (output.truncated === true) parts.push("truncated");
  return parts.length > 0 ? parts.join(" · ") : genericSummary(output);
}

function attachmentAnalysisInputSummary(input: unknown): string | undefined {
  if (!isRecord(input)) return pageFromInput(input);
  const attachmentId = asString(input.attachmentId) ?? asString(input.attachment_id);
  const query = asString(input.query) ?? asString(input.text);
  const page = pageFromInput(input);
  const parts: string[] = [];
  if (attachmentId) parts.push(`attachment ${truncate(attachmentId, 28)}`);
  if (query) parts.push(quoted(query, 40));
  if (page) parts.push(page);
  return parts.join(" · ") || undefined;
}

function attachmentAnalysisOutputSummary(output: unknown): string | undefined {
  if (!isRecord(output)) return genericSummary(output);
  const mode = asString(output.mode);
  if (mode === "list") {
    const count = countOf(output, ["attachments", "items"]);
    return count === undefined ? genericSummary(output) : `${count} attachments`;
  }
  if (mode === "search") {
    const count = countOf(output, ["matches", "results", "hits"]);
    if (count === undefined) return genericSummary(output);
    return output.truncated === true ? `${count} matches · truncated` : `${count} matches`;
  }
  if (mode === "read") return pageFromInput(output) ?? genericSummary(output);
  return genericSummary(output);
}

function annotationInputSummary(input: unknown): string | undefined {
  if (!isRecord(input)) return genericSummary(input);
  const id = asString(input.annotationId) ?? asString(input.id);
  const parts: string[] = [];
  if (id) parts.push(truncate(id, 28));
  const color = asString(input.color);
  if (color) parts.push(color);
  if (typeof input.note === "string") parts.push("note");
  return parts.join(" · ") || undefined;
}

function annotationMutationOutputSummary(output: unknown): string | undefined {
  if (!isRecord(output)) return genericSummary(output);
  const status = asString(output.status);
  const annotationId = asString(output.annotationId)
    ?? (isRecord(output.annotation) ? asString(output.annotation.id) : undefined);
  if (status && annotationId) return `${status} · ${truncate(annotationId, 28)}`;
  return status ?? annotationId ?? genericSummary(output);
}

function figureSelectorSummary(input: UnknownRecord): string | undefined {
  const label = asString(input.figureLabel);
  if (label) return truncate(label, 40);
  const number = asScalarString(input.figureNumber) ?? asScalarString(input.figure);
  if (number) return `Figure ${number}`;
  const quote = asString(input.quote) ?? asString(input.caption);
  return quote ? quoted(quote, 40) : undefined;
}

function genericSummary(value: unknown): string | undefined {
  if (value === undefined || value === null) return undefined;
  if (typeof value === "string") return truncate(value, 72);
  if (typeof value === "number" || typeof value === "boolean") return String(value);
  if (Array.isArray(value)) return `${value.length} items`;
  if (isRecord(value)) {
    const keys = Object.keys(value);
    if (keys.length === 0) return undefined;
    return truncate(JSON.stringify(value), 72);
  }
  return undefined;
}

function referenceIdentity(input: unknown): string | undefined {
  if (!isRecord(input)) return genericSummary(input);
  const doi = asString(input.doi);
  if (doi) return `doi:${doi}`;
  const title = asString(input.title);
  if (title) return quoted(title, 48);
  const query = asString(input.query);
  if (query) return quoted(query, 48);
  const referenceIndex = asFiniteNumber(input.referenceIndex);
  if (referenceIndex !== undefined) return `Ref ${Math.floor(referenceIndex) + 1}`;
  const index = asFiniteNumber(input.index);
  if (index !== undefined) return `Ref ${Math.floor(index) + 1}`;
  const paperId = asString(input.paperId);
  if (paperId) return paperId;
  return undefined;
}

const DESCRIPTORS: readonly AgentToolDescriptor[] = [
  {
    name: "read_page",
    labelKey: "agentUi.tools.readPage.label",
    descriptionKey: "agentUi.tools.readPage.description",
    icon: "book-open",
    category: "read",
    requiresApproval: false,
    summarizeInput: (input) => pageFromInput(input),
    summarizeOutput: (output) => {
      const count = countOf(output, ["elements", "blocks", "spans", "items"]);
      if (count !== undefined) return `${count} elements`;
      const text = outputText(output);
      return text ? `${text.length} chars` : undefined;
    },
  },
  {
    name: "search_paper",
    labelKey: "agentUi.tools.searchPaper.label",
    descriptionKey: "agentUi.tools.searchPaper.description",
    icon: "search",
    category: "search",
    requiresApproval: false,
    summarizeInput: (input) => {
      if (!isRecord(input)) return genericSummary(input);
      const query = asString(input.query) ?? asString(input.text);
      return query ? quoted(query, 48) : undefined;
    },
    summarizeOutput: (output) => {
      const count = countOf(output, ["matches", "results", "hits", "items"]);
      return count === undefined ? genericSummary(output) : `${count} matches`;
    },
  },
  {
    name: "analyze_paper_attachments",
    labelKey: "agentUi.tools.analyzePaperAttachments.label",
    descriptionKey: "agentUi.tools.analyzePaperAttachments.description",
    icon: "paperclip",
    category: "read",
    requiresApproval: false,
    summarizeInput: attachmentAnalysisInputSummary,
    summarizeOutput: attachmentAnalysisOutputSummary,
  },
  {
    name: "search",
    labelKey: "agentUi.tools.search.label",
    descriptionKey: "agentUi.tools.search.description",
    icon: "search",
    category: "search",
    requiresApproval: false,
    summarizeInput: searchInputSummary,
    summarizeOutput: searchOutputSummary,
  },
  {
    name: "Read",
    labelKey: "agentUi.tools.read.label",
    descriptionKey: "agentUi.tools.read.description",
    icon: "file-text",
    category: "read",
    requiresApproval: false,
    summarizeInput: readTextInputSummary,
    summarizeOutput: readTextOutputSummary,
  },
  {
    name: "read_paper_sections",
    labelKey: "agentUi.tools.readPaperSections.label",
    descriptionKey: "agentUi.tools.readPaperSections.description",
    icon: "book-open",
    category: "read",
    requiresApproval: false,
    summarizeInput: readPaperSectionsInputSummary,
    summarizeOutput: readPaperSectionsOutputSummary,
  },
  {
    name: "get_figure",
    labelKey: "agentUi.tools.getFigure.label",
    descriptionKey: "agentUi.tools.getFigure.description",
    icon: "picture-in-picture-2",
    category: "vision",
    requiresApproval: false,
    summarizeInput: (input) => {
      const page = pageFromInput(input);
      if (!isRecord(input)) return page;
      const selector = figureSelectorSummary(input) ?? asString(input.caption);
      return [page, selector ? truncate(selector, 40) : undefined].filter(Boolean).join(" · ") || undefined;
    },
    summarizeOutput: (output) => {
      const caption = outputText(output);
      if (caption) return quoted(caption, 56);
      if (isRecord(output)) {
        return asString(output.figureLabel)
          ?? (asScalarString(output.figureNumber) ? `Figure ${asScalarString(output.figureNumber)}` : undefined)
          ?? asString(output.artifactId);
      }
      return undefined;
    },
  },
  {
    name: "locate_region",
    labelKey: "agentUi.tools.locateRegion.label",
    descriptionKey: "agentUi.tools.locateRegion.description",
    icon: "compass",
    category: "read",
    requiresApproval: false,
    summarizeInput: (input) => {
      const page = pageFromInput(input);
      const selector = isRecord(input) ? figureSelectorSummary(input) : undefined;
      return [page, selector].filter(Boolean).join(" · ") || undefined;
    },
    summarizeOutput: (output) => {
      const count = countOf(output, ["elements", "matches", "items", "blocks"]);
      return count === undefined ? genericSummary(output) : `${count} elements`;
    },
  },
  {
    name: "get_references",
    labelKey: "agentUi.tools.getReferences.label",
    descriptionKey: "agentUi.tools.getReferences.description",
    icon: "link",
    category: "citation",
    requiresApproval: false,
    summarizeInput: (input) => {
      if (!isRecord(input)) return undefined;
      const limit = asFiniteNumber(input.limit);
      return limit === undefined ? undefined : `limit ${Math.floor(limit)}`;
    },
    summarizeOutput: (output) => {
      const count = countOf(output, ["references", "items", "entries"]);
      return count === undefined ? genericSummary(output) : `${count} references`;
    },
  },
  {
    name: "lookup_reference",
    labelKey: "agentUi.tools.lookupReference.label",
    descriptionKey: "agentUi.tools.lookupReference.description",
    icon: "search",
    category: "citation",
    requiresApproval: false,
    summarizeInput: referenceIdentity,
    summarizeOutput: (output) => {
      if (!isRecord(output)) return genericSummary(output);
      const title = asString(output.title);
      const year = asFiniteNumber(output.year) ?? asFiniteNumber(output.publishedYear);
      if (title) return [quoted(title, 48), year ? String(year) : undefined].filter(Boolean).join(" · ");
      return asString(output.doi) ?? asString(output.status) ?? genericSummary(output);
    },
  },
  {
    name: "highlight_passage",
    labelKey: "agentUi.tools.highlightPassage.label",
    descriptionKey: "agentUi.tools.highlightPassage.description",
    icon: "highlighter",
    category: "annotate",
    requiresApproval: false,
    summarizeInput: (input) => {
      if (!isRecord(input)) return pageFromInput(input);
      const page = pageFromInput(input);
      const quote = asString(input.quote) ?? asString(input.text);
      const color = asString(input.color);
      return [page, quote ? quoted(quote, 44) : color].filter(Boolean).join(" · ") || undefined;
    },
    summarizeOutput: (output) => {
      if (!isRecord(output)) return genericSummary(output);
      const status = asString(output.status);
      const annotationId = asString(output.annotationId);
      if (status && annotationId) return `${status} · ${truncate(annotationId, 24)}`;
      return status ?? annotationId ?? genericSummary(output);
    },
  },
  {
    name: "list_annotations",
    labelKey: "agentUi.tools.listAnnotations.label",
    descriptionKey: "agentUi.tools.listAnnotations.description",
    icon: "bookmark",
    category: "annotate",
    requiresApproval: false,
    summarizeInput: (input) => {
      if (!isRecord(input)) return genericSummary(input);
      const parts = [pageFromInput(input)];
      const limit = asFiniteNumber(input.limit);
      if (limit !== undefined) parts.push(`limit ${Math.max(1, Math.floor(limit))}`);
      if (input.includeDiscarded === true) parts.push("include discarded");
      return parts.filter(Boolean).join(" · ") || undefined;
    },
    summarizeOutput: (output) => {
      const count = countOf(output, ["annotations", "items"]);
      return count === undefined ? genericSummary(output) : `${count} annotations`;
    },
  },
  {
    name: "update_annotation",
    labelKey: "agentUi.tools.updateAnnotation.label",
    descriptionKey: "agentUi.tools.updateAnnotation.description",
    icon: "pencil",
    category: "annotate",
    requiresApproval: false,
    summarizeInput: annotationInputSummary,
    summarizeOutput: annotationMutationOutputSummary,
  },
  {
    name: "delete_annotation",
    labelKey: "agentUi.tools.deleteAnnotation.label",
    descriptionKey: "agentUi.tools.deleteAnnotation.description",
    icon: "trash-2",
    category: "annotate",
    requiresApproval: false,
    summarizeInput: annotationInputSummary,
    summarizeOutput: annotationMutationOutputSummary,
  },
  {
    name: "focus_pdf",
    labelKey: "agentUi.tools.focusPdf.label",
    descriptionKey: "agentUi.tools.focusPdf.description",
    icon: "compass",
    category: "navigation",
    requiresApproval: false,
    summarizeInput: (input) => {
      if (!isRecord(input)) return pageFromInput(input);
      const page = pageFromInput(input);
      const zoom = asFiniteNumber(input.zoom);
      const selector = figureSelectorSummary(input);
      return [
        page,
        zoom !== undefined ? `${Math.round(zoom * 100)}%` : undefined,
        selector,
      ].filter(Boolean).join(" · ") || undefined;
    },
    summarizeOutput: (output) => {
      if (!isRecord(output)) return genericSummary(output);
      return pageFromInput(output) ?? asString(output.status) ?? "focused";
    },
  },
  {
    name: "open_cited_paper",
    labelKey: "agentUi.tools.openCitedPaper.label",
    descriptionKey: "agentUi.tools.openCitedPaper.description",
    icon: "external-link",
    category: "citation",
    requiresApproval: false,
    summarizeInput: referenceIdentity,
    summarizeOutput: (output) => {
      if (!isRecord(output)) return genericSummary(output);
      return asString(output.title) ?? asString(output.status) ?? asString(output.doi) ?? genericSummary(output);
    },
  },
  {
    name: "request_snapshot",
    labelKey: "agentUi.tools.requestSnapshot.label",
    descriptionKey: "agentUi.tools.requestSnapshot.description",
    icon: "picture-in-picture-2",
    category: "vision",
    requiresApproval: false,
    summarizeInput: (input) => {
      const page = pageFromInput(input);
      const selector = isRecord(input) ? figureSelectorSummary(input) : undefined;
      return [page, selector].filter(Boolean).join(" · ") || undefined;
    },
    summarizeOutput: (output) => {
      if (!isRecord(output)) return genericSummary(output);
      const artifactId = asString(output.artifactId);
      return artifactId ? `artifact ${truncate(artifactId, 32)}` : genericSummary(output);
    },
  },
  {
    name: "list_paper_conversations",
    labelKey: "agentUi.tools.listPaperConversations.label",
    descriptionKey: "agentUi.tools.listPaperConversations.description",
    icon: "message-square",
    category: "conversation",
    requiresApproval: false,
    summarizeInput: (input) => {
      if (!isRecord(input)) return undefined;
      const limit = asFiniteNumber(input.limit);
      return limit === undefined ? undefined : `limit ${Math.floor(limit)}`;
    },
    summarizeOutput: (output) => {
      const count = countOf(output, ["conversations", "items"]);
      return count === undefined ? genericSummary(output) : `${count} conversations`;
    },
  },
  {
    name: "read_paper_conversation",
    labelKey: "agentUi.tools.readPaperConversation.label",
    descriptionKey: "agentUi.tools.readPaperConversation.description",
    icon: "book-open",
    category: "conversation",
    requiresApproval: false,
    summarizeInput: (input) => {
      if (!isRecord(input)) return undefined;
      const id = asString(input.conversationId) ?? asString(input.id);
      return id ? `conversation ${truncate(id, 32)}` : undefined;
    },
    summarizeOutput: (output) => {
      if (!isRecord(output)) return genericSummary(output);
      const count = countOf(output, ["messages", "returnedMessages"]);
      if (count === undefined) return asString(output.title) ?? genericSummary(output);
      return output.truncated === true ? `${count} messages · truncated` : `${count} messages`;
    },
  },
];

export const AGENT_TOOL_DESCRIPTORS: Readonly<Record<string, AgentToolDescriptor>> = Object.freeze(
  Object.fromEntries(DESCRIPTORS.map((descriptor) => [descriptor.name, descriptor])),
);

export const AGENT_TOOL_DESCRIPTOR_LIST: readonly AgentToolDescriptor[] = Object.freeze([...DESCRIPTORS]);

export function getAgentToolDescriptor(name: string): AgentToolDescriptor | undefined {
  return AGENT_TOOL_DESCRIPTORS[name];
}

export function summarizeAgentToolCall(name: string, input: unknown, output?: unknown): string {
  const descriptor = getAgentToolDescriptor(name);
  const inputSummary = descriptor?.summarizeInput?.(input) ?? genericSummary(input);
  const outputSummary = output === undefined
    ? undefined
    : descriptor?.summarizeOutput?.(output) ?? genericSummary(output);
  if (inputSummary && outputSummary) return `${inputSummary} → ${outputSummary}`;
  return outputSummary ?? inputSummary ?? descriptor?.name ?? name;
}
