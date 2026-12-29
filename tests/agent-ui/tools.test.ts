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
      "get_figure",
      "locate_region",
      "get_references",
      "lookup_reference",
      "highlight_passage",
      "focus_pdf",
      "open_cited_paper",
      "request_snapshot",
      "list_paper_conversations",
      "read_paper_conversation",
    ]);
    expect(Object.keys(AGENT_TOOL_DESCRIPTORS)).toHaveLength(12);
    const labelKeys = AGENT_TOOL_DESCRIPTOR_LIST.map((descriptor) => descriptor.labelKey);
    const descriptionKeys = AGENT_TOOL_DESCRIPTOR_LIST.map((descriptor) => descriptor.descriptionKey);
    expect(new Set(labelKeys).size).toBe(12);
    expect(new Set(descriptionKeys).size).toBe(12);

    const categories = Object.fromEntries(
      AGENT_TOOL_DESCRIPTOR_LIST.map((descriptor) => [descriptor.name, descriptor.category]),
    );
    expect(categories).toEqual({
      read_page: "read",
      search_paper: "search",
      get_figure: "vision",
      locate_region: "read",
      get_references: "citation",
      lookup_reference: "citation",
      highlight_passage: "annotate",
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
