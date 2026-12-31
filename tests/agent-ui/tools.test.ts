import { describe, expect, it } from "vitest";
import {
  AGENT_TOOL_DESCRIPTOR_LIST,
  AGENT_TOOL_DESCRIPTORS,
  getAgentToolDescriptor,
  summarizeAgentToolCall,
} from "@dailypaper/agent-ui-tools";

describe("agent-ui-tools descriptors", () => {
  it("registers the full default tool set with unique keys and categories", () => {
    expect(AGENT_TOOL_DESCRIPTOR_LIST.map((descriptor) => descriptor.name)).toEqual([
      "read_page",
      "search_paper",
      "analyze_paper_attachments",
      "search",
      "Read",
      "read_paper_sections",
      "get_figure",
      "locate_region",
      "get_references",
      "lookup_reference",
      "highlight_passage",
      "list_annotations",
      "update_annotation",
      "delete_annotation",
      "focus_pdf",
      "open_cited_paper",
      "request_snapshot",
      "list_paper_conversations",
      "read_paper_conversation",
    ]);
    expect(Object.keys(AGENT_TOOL_DESCRIPTORS)).toHaveLength(19);
    const labelKeys = AGENT_TOOL_DESCRIPTOR_LIST.map((descriptor) => descriptor.labelKey);
    const descriptionKeys = AGENT_TOOL_DESCRIPTOR_LIST.map((descriptor) => descriptor.descriptionKey);
    expect(new Set(labelKeys).size).toBe(19);
    expect(new Set(descriptionKeys).size).toBe(19);

    const categories = Object.fromEntries(
      AGENT_TOOL_DESCRIPTOR_LIST.map((descriptor) => [descriptor.name, descriptor.category]),
    );
    expect(categories).toEqual({
      read_page: "read",
      search_paper: "search",
      analyze_paper_attachments: "read",
      search: "search",
      Read: "read",
      read_paper_sections: "read",
      get_figure: "vision",
      locate_region: "read",
      get_references: "citation",
      lookup_reference: "citation",
      highlight_passage: "annotate",
      list_annotations: "annotate",
      update_annotation: "annotate",
      delete_annotation: "annotate",
      focus_pdf: "navigation",
      open_cited_paper: "citation",
      request_snapshot: "vision",
      list_paper_conversations: "conversation",
      read_paper_conversation: "conversation",
    });
    for (const descriptor of AGENT_TOOL_DESCRIPTOR_LIST) {
      expect(descriptor.icon).toBeTruthy();
      expect(descriptor.labelKey).toMatch(/^agentUi\.tools\./);
      expect(descriptor.descriptionKey).toMatch(/^agentUi\.tools\./);
      expect(descriptor.requiresApproval).toBe(false);
    }
  });

  it("looks up descriptors by name and returns undefined for unknown tools", () => {
    expect(getAgentToolDescriptor("read_page")).toBe(AGENT_TOOL_DESCRIPTORS.read_page);
    expect(getAgentToolDescriptor("missing_tool")).toBeUndefined();
  });
});

describe("agent-ui-tools summaries", () => {
  it("summarizes read and search calls", () => {
    expect(summarizeAgentToolCall("read_page", { pageIndex: 2 }, { elements: [1, 2, 3, 4] }))
      .toBe("Page 3 → 4 elements");
    expect(summarizeAgentToolCall("read_page", { pageNumber: 5 })).toBe("Page 5");
    expect(summarizeAgentToolCall("search_paper", { query: "transformer attention" }, { matches: [1, 2, 3] }))
      .toBe("“transformer attention” → 3 matches");
    expect(summarizeAgentToolCall("analyze_paper_attachments", {}, {
      mode: "list",
      attachments: [{}, {}],
    })).toBe("2 attachments");
    expect(summarizeAgentToolCall("analyze_paper_attachments", {
      query: "appendix result",
    }, {
      mode: "search",
      matches: [{}, {}],
    })).toBe("“appendix result” → 2 matches");
    expect(summarizeAgentToolCall("analyze_paper_attachments", {
      attachmentId: "att-2",
      pageNumber: 2,
    }, {
      mode: "read",
      pageNumber: 2,
    })).toBe("attachment att-2 · Page 2 → Page 2");
    expect(summarizeAgentToolCall("analyze_paper_attachments", {
      attachmentId: "att-1",
      query: "supplement",
    }, {
      mode: "search",
      matches: [{}, {}, {}],
      truncated: true,
    })).toBe("attachment att-1 · “supplement” → 3 matches · truncated");
    expect(summarizeAgentToolCall("search", {
      query: "CRISPR delivery",
      source: "pubmed",
    }, { mode: "query", results: [{}, {}] }))
      .toBe("“CRISPR delivery” · pubmed → 2 results");
    expect(summarizeAgentToolCall("search", {
      url: "https://www.nature.com/search?q=CRISPR&order=relevance",
    }, { mode: "url", lineCount: 42, characterCount: 1234 }))
      .toBe("https://www.nature.com/search?q=CRISPR&order=relevance → 42 lines · 1234 chars");
    expect(summarizeAgentToolCall("Read", {
      fileId: "abc123",
      startLine: 5,
      maxLines: 20,
    }, {
      returnedLineCount: 20,
      contentCharacterCount: 16000,
      truncated: true,
    })).toBe("file abc123 · L5 · 20 lines max → 20 lines · 16000 chars · truncated");
    expect(summarizeAgentToolCall("read_paper_sections", {}, {
      mode: "list",
      sections: [{}, {}, {}],
    })).toBe("3 sections");
    expect(summarizeAgentToolCall("read_paper_sections", {
      sectionId: "introduction",
    }, {
      mode: "read",
      sections: [{}, {}],
      returnedCharacterCount: 1234,
      truncated: true,
    })).toBe("introduction → 2 sections · 1234 chars · truncated");
    expect(summarizeAgentToolCall("read_paper_sections", {
      sections: ["Introduction", "Methods"],
      startOffset: 500,
    })).toBe("Introduction +1 · from 500");
  });

  it("summarizes vision and region calls", () => {
    expect(summarizeAgentToolCall("get_figure", { pageIndex: 1, imageId: "fig-2" }))
      .toBe("Page 2");
    expect(summarizeAgentToolCall("get_figure", { pageIndex: 1, figureNumber: "2" }))
      .toBe("Page 2 · Figure 2");
    expect(summarizeAgentToolCall("get_figure", { pageIndex: 1, figureLabel: "Figure 3A" }))
      .toBe("Page 2 · Figure 3A");
    expect(summarizeAgentToolCall("get_figure", { pageIndex: 1 }, { caption: "Architecture overview" }))
      .toBe("Page 2 → “Architecture overview”");
    expect(summarizeAgentToolCall("locate_region", {
      pageIndex: 0,
      quote: "Key result",
    }, { elements: 2 })).toBe("Page 1 · “Key result” → 2 elements");
    expect(summarizeAgentToolCall("locate_region", {
      pageIndex: 0,
      figureNumber: 2,
    })).toBe("Page 1 · Figure 2");
    expect(summarizeAgentToolCall("request_snapshot", {
      pageIndex: 5,
      quote: "Region quote",
    }, { artifactId: "art-9" })).toBe("Page 6 · “Region quote” → artifact art-9");
  });

  it("summarizes citation, annotation and navigation calls", () => {
    expect(summarizeAgentToolCall("get_references", { limit: 5 }, { references: [{}, {}] }))
      .toBe("limit 5 → 2 references");
    expect(summarizeAgentToolCall("lookup_reference", { doi: "10.1000/xyz" }, { title: "A Paper", year: 2024 }))
      .toBe("doi:10.1000/xyz → “A Paper” · 2024");
    expect(summarizeAgentToolCall("lookup_reference", { referenceIndex: 2 })).toBe("Ref 3");
    expect(summarizeAgentToolCall("highlight_passage", {
      pageIndex: 3,
      quote: "Key finding",
    }, { annotationId: "ann-1", status: "pending" }))
      .toBe("Page 4 · “Key finding” → pending · ann-1");
    expect(summarizeAgentToolCall("list_annotations", {
      pageIndex: 2,
      limit: 10,
    }, { annotations: [{}, {}], total: 2 }))
      .toBe("Page 3 · limit 10 → 2 annotations");
    expect(summarizeAgentToolCall("update_annotation", {
      annotationId: "ann-1",
      color: "blue",
      note: "Updated note",
    }, { status: "updated", annotationId: "ann-1" }))
      .toBe("ann-1 · blue · note → updated · ann-1");
    expect(summarizeAgentToolCall("delete_annotation", {
      annotationId: "ann-2",
    }, { status: "deleted", annotationId: "ann-2" }))
      .toBe("ann-2 → deleted · ann-2");
    expect(summarizeAgentToolCall("focus_pdf", {
      pageIndex: 2,
      zoom: 1.25,
      quote: "Key claim",
    }, { pageIndex: 2 })).toBe("Page 3 · 125% · “Key claim” → Page 3");
    expect(summarizeAgentToolCall("focus_pdf", {
      pageIndex: 2,
      figureNumber: "2",
    }, { pageIndex: 2 })).toBe("Page 3 · Figure 2 → Page 3");
    expect(summarizeAgentToolCall("open_cited_paper", { doi: "10.1/a", title: "Cited Method" }, {
      title: "Cited Method",
      status: "opened",
    })).toBe("doi:10.1/a → Cited Method");
    expect(summarizeAgentToolCall("list_paper_conversations", { limit: 5 }, {
      conversations: [{}, {}],
    })).toBe("limit 5 → 2 conversations");
    expect(summarizeAgentToolCall("read_paper_conversation", {
      conversationId: "conv-earlier",
    }, { messages: [{}, {}], truncated: false })).toBe("conversation conv-earlier → 2 messages");
    expect(summarizeAgentToolCall("read_paper_conversation", {
      conversationId: "conv-earlier",
    }, { messages: [{}], truncated: true })).toBe("conversation conv-earlier → 1 messages · truncated");
  });

  it("falls back safely for unknown descriptors and opaque values", () => {
    expect(summarizeAgentToolCall("unknown_tool", { a: 1 }, ["x"]))
      .toBe('{"a":1} → 1 items');
    expect(summarizeAgentToolCall("unknown_tool", undefined)).toBe("unknown_tool");
    expect(summarizeAgentToolCall("search_paper", "plain query")).toBe("plain query");
  });
});
