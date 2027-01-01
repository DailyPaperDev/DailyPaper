import { afterEach, describe, expect, it, vi } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { defineComponent, h, nextTick } from "vue";
import { mount, type VueWrapper } from "@vue/test-utils";
import {
  AgentComposer,
  AgentConversation,
  AgentHistoryPanel,
  AgentMessage,
  AgentSidebar,
  AgentToolPart,
  agentUsageTotal,
  defaultAgentUiLabels,
  firstReasoningLine,
  formatAgentCacheHitRate,
  formatAgentDuration,
  formatAgentElapsedDuration,
  formatAgentExactTokenCount,
  formatAgentMessageClock,
  formatAgentTokenCount,
  formatAgentUiLabel,
  formatAgentUsageSummary,
  formatAgentUsageTitle,
  latestCompletedReasoningParagraphFirstLine,
  reasoningEffortLabelKey,
  reasoningPreview,
  reasoningText,
  resolveAgentUiLabels,
} from "@dailypaper/agent-ui-vue";
import type { AgentConversationSummary } from "@dailypaper/agent-ui-vue";
import type {
  AgentDynamicToolPart,
  AgentUIMessage,
} from "@dailypaper/agent-ui-core";

const wrappers: VueWrapper[] = [];

function mountTracked(component: Parameters<typeof mount>[0], options: Parameters<typeof mount>[1] = {}): VueWrapper {
  const wrapper = mount(component as never, options as never) as VueWrapper;
  wrappers.push(wrapper);
  return wrapper;
}

afterEach(() => {
  while (wrappers.length) {
    const wrapper = wrappers.pop();
    try {
      wrapper?.unmount();
    } catch {
      void 0;
    }
  }
});

function toolPart(overrides: Partial<AgentDynamicToolPart> = {}): AgentDynamicToolPart {
  return {
    type: "dynamic-tool",
    toolName: "read_page",
    toolCallId: "tc-1",
    state: "output-available",
    input: { pageIndex: 2 },
    output: { text: "page text", elements: [1, 2] },
    ...overrides,
  };
}

function assistantWith(
  parts: AgentUIMessage["parts"],
  metadata?: Record<string, unknown>,
): AgentUIMessage {
  return {
    id: "assistant-1",
    role: "assistant",
    parts,
    ...(metadata ? { metadata } : {}),
  };
}

describe("agent-ui-vue labels", () => {
  it("resolves partial label overrides and preserves defaults", () => {
    const resolved = resolveAgentUiLabels({ emptyTitle: "开始对话", composerSend: "发送" });
    expect(resolved.emptyTitle).toBe("开始对话");
    expect(resolved.composerSend).toBe("发送");
    expect(resolved.emptyDescription).toBe(defaultAgentUiLabels.emptyDescription);
    expect(defaultAgentUiLabels.emptyTitle).toBe("Start a conversation");
  });

  it("formats label templates and maps reasoning effort keys", () => {
    expect(formatAgentUiLabel("Page {page} of {total}", { page: 2, total: 9 })).toBe("Page 2 of 9");
    expect(formatAgentUiLabel("Hello {missing}", {})).toBe("Hello {missing}");
    expect(reasoningEffortLabelKey("off")).toBe("reasoningOff");
    expect(reasoningEffortLabelKey("high")).toBe("reasoningHigh");
  });

  it("formats message clocks, durations and token usage", () => {
    const labels = defaultAgentUiLabels;
    expect(formatAgentTokenCount(999)).toBe("999");
    expect(formatAgentTokenCount(1500)).toBe("1.5K");
    expect(formatAgentTokenCount(1250000)).toBe("1.3M");
    expect(formatAgentExactTokenCount(1234567)).toBe("1,234,567");
    expect(agentUsageTotal({ inputTokens: 100, outputTokens: 25 })).toBe(125);
    expect(formatAgentDuration(12_300, labels)).toBe("Duration 12s");
    expect(formatAgentElapsedDuration(65_000, labels)).toBe("1m 5s");
    expect(formatAgentDuration(65_000, labels)).toBe("Duration 1m 5s");
    expect(formatAgentDuration(3_665_000, labels)).toBe("Duration 1h 1m 5s");
    expect(formatAgentMessageClock(
      new Date(2026, 2, 4, 5, 6),
      labels,
      new Date(2026, 2, 4, 12, 0),
    )).toBe("05:06");
    expect(formatAgentMessageClock(
      new Date(2026, 2, 3, 5, 6),
      labels,
      new Date(2026, 2, 4, 12, 0),
    )).toBe("3/3 05:06");
    expect(formatAgentMessageClock(
      new Date(2025, 2, 3, 5, 6),
      labels,
      new Date(2026, 2, 4, 12, 0),
    )).toBe("2025-3-3 05:06");
    expect(formatAgentUsageSummary({ totalTokens: 1500 }, labels)).toBe("Usage 1.5K tok");
    expect(formatAgentUsageTitle({
      inputTokens: 1200,
      outputTokens: 300,
      reasoningTokens: 80,
      cachedInputTokens: 400,
      cacheCreationInputTokens: 50,
    }, labels, "gpt-4o")).toBe([
      "Usage 1,500 tok",
      "Input 1,200 tok",
      "Output 300 tok",
      "Reasoning 80 tok",
      "Cached input 400 tok",
      "Cache write 50 tok",
      "Model gpt-4o",
    ].join("\n"));
    expect(formatAgentCacheHitRate({ inputTokens: 2000, cachedInputTokens: 1500 }, labels))
      .toBe("Cache hit 75%");
    expect(formatAgentCacheHitRate({ inputTokens: 1000, cachedInputTokens: 333 }, labels))
      .toBe("Cache hit 33%");
    expect(formatAgentCacheHitRate({ inputTokens: 0, cachedInputTokens: 0 }, labels)).toBeUndefined();
    expect(formatAgentCacheHitRate({ inputTokens: 100 }, labels)).toBeUndefined();
    expect(formatAgentCacheHitRate({ inputTokens: 100, cachedInputTokens: 200 }, labels))
      .toBe("Cache hit 100%");
  });
});

describe("reasoning helpers", () => {
  it("filters signature tags and derives collapsed previews", () => {
    expect(reasoningText("plain reasoning")).toBe("plain reasoning");
    expect(reasoningText("<signature>abc</signature>\nVisible")).toBe("Visible");
    expect(reasoningText("<signature>abc</signature>\r\nVisible")).toBe("Visible");
    expect(reasoningText("<signature>abc</signature>")).toBe("");
    expect(reasoningText("<signature>abc")).toBe("");
    expect(reasoningText("<signat")).toBe("");
    expect(reasoningText("<other>keep")).toBe("<other>keep");
    expect(firstReasoningLine("First line\nSecond")).toBe("First line");
    expect(latestCompletedReasoningParagraphFirstLine("First line\n\nSecond")).toBe("First line");
    expect(reasoningPreview("First **line**\nSecond", false)).toBe("First line");
    expect(reasoningPreview("First line\n\nStill typing", true)).toBe("First line");
  });
});

describe("AgentMessage", () => {
  it("renders message time, duration and token usage metadata in one footer", async () => {
    const createdAt = new Date().toISOString();
    const message: AgentUIMessage = {
      id: "assistant-meta",
      role: "assistant",
      parts: [{ type: "text", text: "Answer" }],
      createdAt,
      metadata: {
        durationMs: 4200,
        model: "gpt-4o",
        usage: { input_tokens: 1200, output_tokens: 300 },
      },
    };
    const wrapper = mountTracked(AgentMessage, { props: { message } });
    const footer = wrapper.find(".agent-message__footer");
    expect(footer.exists()).toBe(true);
    expect(wrapper.find(".agent-message__summary").exists()).toBe(false);
    const time = footer.find(".agent-message__time");
    expect(time.attributes("datetime")).toBe(createdAt);
    expect(time.text()).toMatch(/^\d{2}:\d{2}$/);
    expect(footer.find(".agent-message__duration").text()).toBe("Duration 4s");
    const usage = footer.find(".agent-message__usage-trigger");
    expect(usage.text()).toBe("Usage 1.5K tok");

    await usage.trigger("click");
    await nextTick();
    const panel = document.body.querySelector<HTMLElement>(".agent-message__usage-panel");
    expect(panel).not.toBeNull();
    expect(panel?.getAttribute("role")).toBe("dialog");
    expect(panel?.querySelector(".agent-message__usage-panel-title")?.textContent?.trim())
      .toBe("Turn usage");
    expect(panel?.querySelector(".agent-message__usage-panel-total")?.textContent?.trim())
      .toBe("1,500 tok");
    expect(panel?.querySelector("dd")?.textContent?.trim()).toBe("gpt-4o");

    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    await nextTick();
    expect(document.body.querySelector(".agent-message__usage-panel")).toBeNull();

    const plain = mountTracked(AgentMessage, {
      props: { message: assistantWith([{ type: "text", text: "No metadata" }]) },
    });
    expect(plain.find(".agent-message__usage").exists()).toBe(false);
    expect(plain.find(".agent-message__time").exists()).toBe(false);
    expect(plain.find(".agent-message__duration").exists()).toBe(false);
  });

  it("moves completed run telemetry into the footer and usage dialog", async () => {
    const message: AgentUIMessage = {
      id: "assistant-summary",
      role: "assistant",
      parts: [{ type: "text", text: "Answer", state: "done" }],
      createdAt: new Date().toISOString(),
      metadata: {
        finishReason: "stop",
        durationMs: 12_300,
        model: "gpt-4o",
        stepCount: 5,
        toolCallCount: 3,
        usage: {
          inputTokens: 2000,
          outputTokens: 400,
          reasoningTokens: 120,
          cachedInputTokens: 1500,
          cacheCreationInputTokens: 100,
        },
      },
    };
    const wrapper = mountTracked(AgentMessage, { props: { message } });
    expect(wrapper.find(".agent-message__summary").exists()).toBe(false);
    const footer = wrapper.find(".agent-message__footer");
    expect(footer.element.firstElementChild?.classList.contains("agent-message__time")).toBe(true);
    expect(footer.element.lastElementChild?.classList.contains("agent-message__actions")).toBe(true);
    expect(footer.find(".agent-message__duration").text()).toBe("Duration 12s");
    const usage = footer.find(".agent-message__usage-trigger");
    expect(usage.text()).toBe("Usage 2.4K tok");

    await usage.trigger("click");
    await nextTick();
    const panel = document.body.querySelector<HTMLElement>(".agent-message__usage-panel");
    expect(panel).not.toBeNull();
    expect(panel?.querySelector(".agent-message__usage-panel-total")?.textContent?.trim())
      .toBe("2,400 tok");
    const details = Array.from(panel?.querySelectorAll("dt") ?? []).map((term) => {
      const description = term.nextElementSibling;
      return [
        term.textContent?.trim() ?? "",
        description?.textContent?.replace(/\s+/g, " ").trim() ?? "",
      ];
    });
    expect(details).toEqual([
      ["Model", "gpt-4o"],
      ["Cache hit", "75%"],
      ["Uncached input", "500 tok"],
      ["Cached input", "1,500 tok"],
      ["Cache write", "100 tok"],
      ["Output", "400 tok(120 tok reasoning)"],
    ]);
  });

  it("hides completed telemetry while streaming and tolerates legacy metadata", async () => {
    const streaming = mountTracked(AgentMessage, {
      props: {
        message: {
          id: "assistant-streaming",
          role: "assistant",
          parts: [{ type: "text", text: "Partial", state: "streaming" }],
          metadata: { durationMs: 4200, usage: { totalTokens: 10 } },
        },
      },
    });
    expect(streaming.find(".agent-message__summary").exists()).toBe(false);
    expect(streaming.find(".agent-message__duration").exists()).toBe(false);
    expect(streaming.find(".agent-message__usage").exists()).toBe(false);

    const cancelled = mountTracked(AgentMessage, {
      props: {
        message: {
          id: "assistant-cancelled",
          role: "assistant",
          parts: [{ type: "text", text: "Stopped", state: "done" }],
          metadata: { finishReason: "cancelled", durationMs: 1500 },
        },
      },
    });
    expect(cancelled.find(".agent-message__summary").exists()).toBe(false);
    expect(cancelled.find(".agent-message__duration").text()).toBe("Duration 1s");

    const failed = mountTracked(AgentMessage, {
      props: {
        message: {
          id: "assistant-failed",
          role: "assistant",
          parts: [],
          metadata: { errorText: "Provider unavailable", durationMs: 900 },
        },
      },
    });
    expect(failed.find(".agent-message__summary").exists()).toBe(false);
    expect(failed.find(".agent-message__error").text()).toBe("Provider unavailable");
    expect(failed.find(".agent-message__duration").text()).toBe("Duration 1s");

    const legacy = mountTracked(AgentMessage, {
      props: {
        message: {
          id: "assistant-legacy",
          role: "assistant",
          parts: [{ type: "text", text: "Old answer", state: "done" }],
          metadata: { durationMs: 2000, usage: { totalTokens: 30 } },
        },
      },
    });
    expect(legacy.find(".agent-message__summary").exists()).toBe(false);
    expect(legacy.find(".agent-message__duration").text()).toBe("Duration 2s");
    const legacyUsage = legacy.find(".agent-message__usage-trigger");
    expect(legacyUsage.text()).toBe("Usage 30 tok");
    await legacyUsage.trigger("click");
    await nextTick();
    expect(document.body.querySelector(".agent-message__usage-panel-total")?.textContent?.trim())
      .toBe("30 tok");

    const userMessage = mountTracked(AgentMessage, {
      props: {
        message: {
          id: "user-summary",
          role: "user",
          parts: [{ type: "text", text: "Question", state: "done" }],
          metadata: { durationMs: 1200, usage: { totalTokens: 10 } },
        },
      },
    });
    expect(userMessage.find(".agent-message__summary").exists()).toBe(false);
    expect(userMessage.find(".agent-message__usage").exists()).toBe(false);
  });

  it("renders text, collapsed reasoning, file previews, sources and tool parts in order", async () => {
    const message = assistantWith([
      { type: "reasoning", text: "Inspect the figure first", state: "done" },
      { type: "text", text: "The figure shows a pipeline." },
      {
        type: "file",
        mediaType: "image/png",
        filename: "figure.png",
        artifactId: "art-1",
        previewUrl: "data:image/png;base64,AAA",
      },
      {
        type: "source-document",
        sourceId: "src-1",
        title: "Source paper",
        mediaType: "application/pdf",
        pageIndex: 1,
        url: "https://example.com/paper.pdf",
      },
      toolPart(),
    ]);

    const wrapper = mountTracked(AgentMessage, {
      props: {
        message,
        labels: { reasoningTitle: "推理过程", sourcePage: "第 {page} 页" },
        toolTitles: { read_page: "读取页面" },
      },
    });

    expect(wrapper.find(".agent-message__role").text()).toBe("Agent");
    expect(wrapper.find(".agent-message__text").text()).toBe("The figure shows a pipeline.");
    const reasoning = wrapper.find("details.agent-reasoning");
    expect(reasoning.exists()).toBe(true);
    expect(reasoning.attributes("open")).toBeUndefined();
    expect(reasoning.find(".agent-reasoning__title").text()).toBe("推理过程");
    expect(reasoning.find(".agent-reasoning__preview").text()).toBe("Inspect the figure first");
    expect(reasoning.find(".agent-reasoning__body").text()).toBe("Inspect the figure first");
    expect(wrapper.find(".agent-message__preview").attributes("src")).toBe("data:image/png;base64,AAA");
    expect(wrapper.find(".agent-message__file").text()).toContain("figure.png");
    expect(wrapper.find(".agent-message__file").text()).toContain("art-1");
    expect(wrapper.find(".agent-message__source a").attributes("href")).toBe("https://example.com/paper.pdf");
    expect(wrapper.find(".agent-message__source").text()).toContain("第 2 页");
    expect(wrapper.find(".agent-tool__title").text()).toBe("读取页面");
    expect(wrapper.find(".agent-tool__status").text()).toBe("Completed");
    expect(wrapper.find(".agent-tool__body").exists()).toBe(false);
  });

  it("folds completed process parts before the final answer while keeping pending highlights visible", async () => {
    const pendingHighlight = toolPart({
      toolName: "highlight_passage",
      toolCallId: "tc-highlight",
      output: {
        annotationId: "ann-1",
        status: "pending",
        pageIndex: 1,
        annotation: { id: "ann-1", status: "pending", quote: "Key result" },
      },
    });
    const message = assistantWith([
      { type: "reasoning", text: "Inspect the page first", state: "done" },
      toolPart(),
      pendingHighlight,
      { type: "text", text: "Final answer", state: "done" },
    ]);
    const wrapper = mountTracked(AgentMessage, { props: { message } });
    const toggle = wrapper.find(".agent-message__process-toggle");

    expect(toggle.exists()).toBe(true);
    expect(toggle.attributes("aria-expanded")).toBe("false");
    expect(toggle.attributes("aria-label")).toBe("Show thinking and tools");
    expect(toggle.find(".agent-message__process-toggle-label").text()).toBe("Completed · 2 steps");
    expect(wrapper.find(".agent-message__text").text()).toBe("Final answer");
    expect((wrapper.find("details.agent-reasoning").element as HTMLElement).style.display).toBe("none");

    const toolWrappers = wrapper.findAll(".agent-message__tool-part");
    expect(toolWrappers).toHaveLength(2);
    expect((toolWrappers[0]!.element as HTMLElement).style.display).toBe("none");
    expect((toolWrappers[1]!.element as HTMLElement).style.display).toBe("");

    await toggle.trigger("click");
    expect(toggle.attributes("aria-expanded")).toBe("true");
    expect(toggle.attributes("aria-label")).toBe("Hide thinking and tools");
    expect((wrapper.find("details.agent-reasoning").element as HTMLElement).style.display).toBe("");
    expect((toolWrappers[0]!.element as HTMLElement).style.display).toBe("");
  });

  it("groups consecutive paper section reads and expands them on demand", async () => {
    const introductionOutput = {
      mode: "read",
      sections: [{
        id: "introduction",
        name: "Introduction",
        startPage: 2,
        endPage: 3,
        pageCount: 2,
        characterCount: 1200,
        returnedCharacterCount: 800,
        truncated: false,
        content: "Intro text",
      }],
      returnedCharacterCount: 800,
      truncated: false,
    };
    const message = assistantWith([
      toolPart({
        toolName: "read_paper_sections",
        toolCallId: "tc-intro-1",
        input: { sectionId: "introduction" },
        output: introductionOutput,
      }),
      toolPart({
        toolName: "read_paper_sections",
        toolCallId: "tc-intro-2",
        input: { sectionId: "introduction", startOffset: 800 },
        output: { ...introductionOutput, returnedCharacterCount: 400 },
      }),
      toolPart({
        toolName: "read_paper_sections",
        toolCallId: "tc-methods",
        state: "input-available",
        input: { section: "Methods" },
        output: undefined,
      }),
    ]);
    const wrapper = mountTracked(AgentMessage, { props: { message } });
    const toggles = wrapper.findAll(".agent-message__section-toggle");
    expect(toggles).toHaveLength(2);
    expect(wrapper.findAll(".agent-message__section-group")).toHaveLength(2);
    expect(toggles[0]!.text()).toContain("Read Introduction");
    expect(toggles[0]!.text()).toContain("2 pages · 2 reads");
    expect(toggles[0]!.attributes("aria-expanded")).toBe("false");
    expect(toggles[1]!.text()).toContain("Reading Methods");
    expect(toggles[1]!.classes()).toContain("is-reading");
    expect(wrapper.findAll(".agent-message__section-parts .agent-tool")).toHaveLength(0);

    await toggles[0]!.trigger("click");
    expect(toggles[0]!.attributes("aria-expanded")).toBe("true");
    expect(wrapper.findAll(".agent-message__section-parts .agent-tool")).toHaveLength(2);
    expect(wrapper.find(".agent-message__section-parts").text()).toContain("Read paper sections");
  });

  it("waits until the final answer and active tools settle before folding", async () => {
    const streaming = assistantWith([
      { type: "reasoning", text: "Thinking", state: "done" },
      toolPart(),
      { type: "text", text: "Partial answer", state: "streaming" },
    ]);
    const wrapper = mountTracked(AgentMessage, { props: { message: streaming } });
    expect(wrapper.find(".agent-message__process-toggle").exists()).toBe(false);

    await wrapper.setProps({
      message: assistantWith([
        { type: "reasoning", text: "Thinking", state: "done" },
        toolPart(),
        { type: "text", text: "Finished answer", state: "done" },
      ]),
    });
    expect(wrapper.find(".agent-message__process-toggle").attributes("aria-expanded")).toBe("false");

    const activeTool = assistantWith([
      toolPart({ state: "input-available" }),
      { type: "text", text: "Answer", state: "done" },
    ]);
    await wrapper.setProps({ message: activeTool });
    expect(wrapper.find(".agent-message__process-toggle").exists()).toBe(false);

    await wrapper.setProps({
      message: assistantWith([
        toolPart({ state: "output-available" }),
        { type: "text", text: "Answer", state: "done" },
      ]),
    });
    expect(wrapper.find(".agent-message__process-toggle").exists()).toBe(true);
  });

  it("does not fold messages without a final answer", () => {
    const wrapper = mountTracked(AgentMessage, {
      props: {
        message: assistantWith([
          { type: "reasoning", text: "Thinking", state: "done" },
          toolPart(),
        ]),
      },
    });
    expect(wrapper.find(".agent-message__process-toggle").exists()).toBe(false);
    expect((wrapper.find("details.agent-reasoning").element as HTMLElement).style.display).toBe("");
  });

  it("renders user messages, streaming reasoning labels and metadata errors", () => {
    const wrapper = mountTracked(AgentMessage, {
      props: {
        message: {
          id: "u1",
          role: "user",
          parts: [{ type: "reasoning", text: "Thinking…", state: "streaming" }],
          metadata: { errorText: "Request failed" },
        },
      },
    });
    expect(wrapper.find(".agent-message").classes()).toContain("is-user");
    expect(wrapper.find(".agent-message__role").text()).toBe("You");
    expect(wrapper.find(".agent-reasoning__title").text()).toBe("Reasoning…");
    expect(wrapper.find(".agent-message__error").text()).toBe("Request failed");
    expect(wrapper.find(".agent-message__error").attributes("role")).toBe("alert");
  });

  it("hides signature-only reasoning and strips signatures from display", () => {
    const hidden = mountTracked(AgentMessage, {
      props: {
        message: assistantWith([{
          type: "reasoning",
          text: "<signature>opaque</signature>",
          state: "done",
        }]),
      },
    });
    expect(hidden.find(".agent-reasoning").exists()).toBe(false);

    const visible = mountTracked(AgentMessage, {
      props: {
        message: assistantWith([{
          type: "reasoning",
          text: "<signature>opaque</signature>\nActual thought",
          state: "done",
        }]),
      },
    });
    expect(visible.find(".agent-reasoning__preview").text()).toBe("Actual thought");
    expect(visible.find(".agent-reasoning__body").text()).toBe("Actual thought");
  });

  it("renders assistant markdown safely and resolves citation clicks to source geometry", async () => {
    const message = assistantWith([
      {
        type: "text",
        state: "streaming",
        text: [
          "# Result",
          "",
          "The **pipeline** uses `PDF` parsing [p. 3].",
          "",
          "> Exact quote [pp. 3–4].",
          "",
          "- first",
          "  - nested",
          "",
          "```json",
          "{\"page\": 3}",
          "```",
          "",
          "[Paper](https://example.com/paper) <script>alert(1)</script>",
        ].join("\n"),
      },
      {
        type: "source-document",
        sourceId: "paper-1#p2",
        title: "Figure 1",
        pageIndex: 2,
        mediaType: "application/pdf",
        rect: { x: 10, y: 20, width: 120, height: 80 },
        quote: "Exact quote from page three",
        kind: "figure",
      },
    ]);
    const wrapper = mountTracked(AgentMessage, { props: { message } });

    expect(wrapper.find(".agent-markdown h1").text()).toBe("Result");
    expect(wrapper.find(".agent-markdown strong").text()).toBe("pipeline");
    expect(wrapper.find(".agent-markdown code").text()).toBe("PDF");
    expect(wrapper.find(".agent-markdown blockquote").text()).toContain("Exact quote");
    expect(wrapper.findAll(".agent-markdown__list-item")).toHaveLength(2);
    expect(wrapper.find(".agent-markdown__code-block").text()).toContain("{\"page\": 3}");
    expect(wrapper.find(".agent-markdown__link").attributes("href")).toBe("https://example.com/paper");
    expect(wrapper.find(".agent-markdown__link").attributes("rel")).toBe("noopener noreferrer");
    expect(wrapper.find("script").exists()).toBe(false);
    expect(wrapper.find(".agent-markdown__caret").exists()).toBe(true);

    const citation = wrapper.find(".agent-markdown__citation");
    expect(citation.text()).toBe("[p. 3]");
    expect(citation.find(".agent-markdown__citation-glyph").exists()).toBe(false);
    expect(citation.attributes("aria-label")).toBe("Jump to page 3 in PDF");
    expect(citation.attributes("data-tooltip")).toBe(
      "“Exact quote from page three”\nJump to page 3 in PDF",
    );
    expect(citation.attributes("title")).toBeUndefined();
    await citation.trigger("click");
    expect(wrapper.emitted("focus-source")?.[0]?.[0]).toEqual({
      sourceId: "paper-1#p2",
      pageIndex: 2,
      rect: { x: 10, y: 20, width: 120, height: 80 },
      quote: "Exact quote from page three",
      kind: "figure",
    });

    expect(wrapper.find(".agent-message__source-main").element.tagName).toBe("BUTTON");
    await wrapper.find(".agent-message__source-main").trigger("click");
    expect(wrapper.emitted("focus-source")?.[1]?.[0]).toMatchObject({
      sourceId: "paper-1#p2",
      pageIndex: 2,
    });
  });

  it("resolves passage and figure citations to matching sources with precise hover text", async () => {
    const message = assistantWith([
      {
        type: "text",
        state: "done",
        text: [
          'Method [p. 3: "We train the model with contrastive loss."], see [fig. 2]',
          'and [fig. 2, p. 3], or [p. 3: "not in sources"].',
        ].join(" "),
      },
      {
        type: "source-document",
        sourceId: "paper-1#p2#passage-method",
        title: "Method passage",
        pageIndex: 2,
        mediaType: "application/pdf",
        rect: { x: 30, y: 40, width: 200, height: 18 },
        quote: "We train the model with contrastive loss.",
        kind: "passage",
      },
      {
        type: "source-document",
        sourceId: "paper-1#p2#fig-2",
        title: "Figure 2",
        pageIndex: 2,
        mediaType: "image/png",
        rect: { x: 100, y: 300, width: 300, height: 180 },
        quote: "Figure 2: Pipeline overview",
        kind: "figure",
      },
    ]);
    const wrapper = mountTracked(AgentMessage, { props: { message } });
    const citations = wrapper.findAll(".agent-markdown__citation");
    expect(citations).toHaveLength(4);
    expect(citations.map((item) => item.text())).toEqual([
      "[p. 3]",
      "[fig. 2]",
      "[fig. 2, p. 3]",
      "[p. 3]",
    ]);
    expect(citations[0].attributes("data-tooltip")).toBe(
      "“We train the model with contrastive loss.”\nJump to quoted passage on page 3 in PDF",
    );
    expect(citations[1].attributes("aria-label")).toBe("Jump to figure 2 on page 3 in PDF");
    expect(citations[1].attributes("data-tooltip")).toBe(
      "“Figure 2: Pipeline overview”\nJump to figure 2 on page 3 in PDF",
    );
    expect(citations[2].attributes("aria-label")).toBe("Jump to figure 2 on page 3 in PDF");
    expect(citations[3].attributes("data-tooltip")).toBe(
      "“not in sources”\nJump to quoted passage on page 3 in PDF",
    );

    await citations[0].trigger("click");
    expect(wrapper.emitted("focus-source")?.[0]?.[0]).toEqual({
      sourceId: "paper-1#p2#passage-method",
      pageIndex: 2,
      rect: { x: 30, y: 40, width: 200, height: 18 },
      quote: "We train the model with contrastive loss.",
      kind: "passage",
    });

    await citations[1].trigger("click");
    expect(wrapper.emitted("focus-source")?.[1]?.[0]).toEqual({
      sourceId: "paper-1#p2#fig-2",
      pageIndex: 2,
      rect: { x: 100, y: 300, width: 300, height: 180 },
      quote: "Figure 2: Pipeline overview",
      kind: "figure",
      figure: "2",
    });

    await citations[3].trigger("click");
    expect(wrapper.emitted("focus-source")?.at(-1)?.[0]).toEqual({
      pageIndex: 2,
      quote: "not in sources",
      kind: "passage",
    });

    expect(wrapper.find(".agent-message__source.is-kind-passage .agent-message__source-badge").text()).toBe("Quote");
    expect(wrapper.find(".agent-message__source.is-kind-figure .agent-message__source-badge").text()).toBe("Figure");
  });

  it("uses the resolved figure source page instead of a split continuation caption page", async () => {
    const message = assistantWith([
      {
        type: "text",
        state: "done",
        text: "The benchmark result is summarized in [fig. 1, p. 8](dailypaper-cite:fig.1,p.8).",
      },
      {
        type: "source-document",
        sourceId: "paper-1#p6#fig-1",
        title: "Figure 1",
        pageIndex: 6,
        mediaType: "image/png",
        rect: { x: 20, y: 30, width: 300, height: 180 },
        quote: "Fig. 1 | Architecture and evaluation of S2F-Agent",
        kind: "figure",
      },
    ]);
    const wrapper = mountTracked(AgentMessage, { props: { message } });
    const citation = wrapper.find(".agent-markdown__citation");

    expect(citation.attributes("aria-label")).toBe("Jump to figure 1 on page 7 in PDF");
    await citation.trigger("click");
    expect(wrapper.emitted("focus-source")?.[0]?.[0]).toMatchObject({
      pageIndex: 6,
      kind: "figure",
      figure: "1",
    });
  });

  it("renders multi-target citation links as underlined claims and emits all resolved locations", async () => {
    const message = assistantWith([
      {
        type: "text",
        state: "done",
        text: 'The [key claim](dailypaper-cite:p.3:"We train the model with contrastive loss."|fig.2,p.4) combines evidence.',
      },
      {
        type: "source-document",
        sourceId: "paper-1#p2#passage-method",
        title: "Method passage",
        pageIndex: 2,
        mediaType: "application/pdf",
        rect: { x: 30, y: 40, width: 200, height: 18 },
        quote: "We train the model with contrastive loss.",
        kind: "passage",
      },
      {
        type: "source-document",
        sourceId: "paper-1#p3#fig-2",
        title: "Figure 2",
        pageIndex: 3,
        mediaType: "image/png",
        rect: { x: 100, y: 300, width: 300, height: 180 },
        quote: "Figure 2: Pipeline overview",
        kind: "figure",
      },
    ]);
    const wrapper = mountTracked(AgentMessage, { props: { message } });
    const citation = wrapper.find(".agent-markdown__citation");

    expect(citation.text()).toBe("key claim");
    expect(citation.find(".agent-markdown__citation-glyph").exists()).toBe(false);
    expect(citation.attributes("aria-label")).toBe("Jump to 2 locations in PDF");
    expect(citation.attributes("data-tooltip")).toBe(
      "Jump to quoted passage on page 3 in PDF\nJump to figure 2 on page 4 in PDF",
    );

    await citation.trigger("click");
    expect(wrapper.emitted("focus-source")?.[0]?.[0]).toEqual({
      sourceId: "paper-1#p2#passage-method",
      pageIndex: 2,
      rect: { x: 30, y: 40, width: 200, height: 18 },
      quote: "We train the model with contrastive loss.",
      kind: "passage",
      targets: [
        {
          pageIndex: 2,
          rect: { x: 30, y: 40, width: 200, height: 18 },
          quote: "We train the model with contrastive loss.",
          kind: "passage",
        },
        {
          pageIndex: 3,
          rect: { x: 100, y: 300, width: 300, height: 180 },
          quote: "Figure 2: Pipeline overview",
          kind: "figure",
          figure: "2",
        },
      ],
    });
  });

  it("keeps rich citation labels non-interactive inside the citation button", () => {
    const message = assistantWith([{
      type: "text",
      state: "done",
      text: "See [**bold** and [nested](https://example.com)](dailypaper-cite:p.3).",
    }]);
    const wrapper = mountTracked(AgentMessage, { props: { message } });
    const citation = wrapper.find(".agent-markdown__citation");

    expect(citation.find("strong").text()).toBe("bold");
    expect(citation.find("a").exists()).toBe(false);
    expect(citation.text()).toBe("bold and nested");
  });

  it("keeps cited-paper sources as external cards instead of local PDF jumps", () => {
    const wrapper = mountTracked(AgentMessage, {
      props: {
        message: assistantWith([{
          type: "source-document",
          sourceId: "citation:abc123#p0",
          title: "Cited method",
          pageIndex: 0,
          url: "https://example.com/cited.pdf",
          kind: "citation",
        }]),
      },
    });

    expect(wrapper.find(".agent-message__source.is-citation").exists()).toBe(true);
    expect(wrapper.find("button.agent-message__source-main").exists()).toBe(false);
    expect(wrapper.find(".agent-message__source a").attributes("href")).toBe("https://example.com/cited.pdf");
  });

  it("reuses sealed code line groups while a large code block streams", async () => {
    const lines = Array.from({ length: 70 }, (_, index) => `line ${index}`);
    const initial = assistantWith([{
      type: "text",
      state: "streaming",
      text: `\`\`\`ts\n${lines.join("\n")}`,
    }]);
    const wrapper = mountTracked(AgentMessage, { props: { message: initial } });
    expect(wrapper.findAll(".agent-code-block__group")).toHaveLength(3);
    expect(wrapper.find(".agent-code-block__code").text()).toBe(lines.join("\n"));
    const firstGroup = wrapper.find(".agent-code-block__group").element;

    lines.push("line 70");
    await wrapper.setProps({
      message: assistantWith([{
        type: "text",
        state: "streaming",
        text: `\`\`\`ts\n${lines.join("\n")}`,
      }]),
    });
    expect(wrapper.find(".agent-code-block__group").element).toBe(firstGroup);
    expect(wrapper.find(".agent-code-block__code").text()).toBe(lines.join("\n"));
    expect(wrapper.findAll(".agent-code-block__group")).toHaveLength(3);
  });

  it("renders safe SVG file previews and falls back for unsafe SVG sources", () => {
    const safeSource = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10"/></svg>';
    const safe = mountTracked(AgentMessage, {
      props: {
        message: assistantWith([{
          type: "file",
          mediaType: "image/svg+xml",
          filename: "chart.svg",
          previewUrl: `data:image/svg+xml;charset=utf-8,${encodeURIComponent(safeSource)}`,
        }]),
      },
    });
    const preview = safe.find(".agent-message__preview.is-svg");
    expect(preview.exists()).toBe(true);
    expect(preview.attributes("src")).toContain("data:image/svg+xml");
    expect(preview.attributes("loading")).toBeUndefined();

    const unsafeSource = '<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>';
    const unsafe = mountTracked(AgentMessage, {
      props: {
        message: assistantWith([{
          type: "file",
          mediaType: "image/svg+xml",
          filename: "unsafe.svg",
          url: `data:image/svg+xml;charset=utf-8,${encodeURIComponent(unsafeSource)}`,
        }]),
      },
    });
    expect(unsafe.find(".agent-message__preview").exists()).toBe(false);
    expect(unsafe.find(".agent-message__file").text()).toContain("unsafe.svg");
  });

  it("zooms message images in a lightbox and closes with button and Escape", async () => {
    const wrapper = mountTracked(AgentMessage, {
      props: {
        message: assistantWith([{
          type: "file",
          mediaType: "image/png",
          filename: "figure.png",
          artifactId: "art-1",
          previewUrl: "data:image/png;base64,AAA",
        }]),
      },
    });

    await wrapper.find(".agent-message__preview-button").trigger("click");
    await nextTick();
    const lightbox = document.body.querySelector<HTMLElement>(".agent-image-lightbox");
    expect(lightbox).not.toBeNull();
    expect(lightbox?.querySelector(".agent-image-lightbox__image")?.getAttribute("src"))
      .toBe("data:image/png;base64,AAA");
    expect(lightbox?.querySelector(".agent-image-lightbox__caption")?.textContent).toBe("figure.png");
    expect(document.body.querySelector(".agent-image-lightbox__close")).toBe(document.activeElement);

    document.body.querySelector<HTMLButtonElement>(".agent-image-lightbox__close")!.click();
    await nextTick();
    await nextTick();
    expect(document.body.querySelector(".agent-image-lightbox")).toBeNull();

    await wrapper.find(".agent-message__preview-button").trigger("click");
    await nextTick();
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    await nextTick();
    await nextTick();
    expect(document.body.querySelector(".agent-image-lightbox")).toBeNull();
  });

  it("toggles SVG image/source rendering and zooms markdown and SVG images", async () => {
    const svgSource = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10"/></svg>';
    const wrapper = mountTracked(AgentMessage, {
      props: {
        message: assistantWith([{
          type: "text",
          text: [
            "![Inline chart](https://example.com/chart.svg)",
            "",
            "```svg",
            svgSource,
            "```",
          ].join("\n"),
        }]),
      },
    });

    const inlineButton = wrapper.find(".agent-markdown__image-button");
    expect(inlineButton.exists()).toBe(true);
    await inlineButton.trigger("click");
    await nextTick();
    expect(document.body.querySelector(".agent-image-lightbox__image")?.getAttribute("src"))
      .toBe("https://example.com/chart.svg");
    document.body.querySelector<HTMLButtonElement>(".agent-image-lightbox__close")!.click();
    await nextTick();
    await nextTick();

    const modeButtons = () => wrapper.findAll(".agent-markdown__svg-mode");
    expect(modeButtons().map((button) => button.text())).toEqual(["Image", "Source"]);
    expect(wrapper.find(".agent-markdown__svg-image").exists()).toBe(true);
    expect(wrapper.find(".agent-markdown__svg-source").exists()).toBe(false);

    await modeButtons()[1].trigger("click");
    expect(wrapper.find(".agent-markdown__svg-source").exists()).toBe(true);
    expect(wrapper.find(".agent-markdown__svg-source").text()).toContain("<svg");
    expect(wrapper.find(".agent-markdown__svg-image").exists()).toBe(false);

    await modeButtons()[0].trigger("click");
    expect(wrapper.find(".agent-markdown__svg-image").exists()).toBe(true);

    await wrapper.find(".agent-markdown__svg-image-button").trigger("click");
    await nextTick();
    expect(document.body.querySelector(".agent-image-lightbox__image")?.getAttribute("src"))
      .toContain("data:image/svg+xml");
    document.body.querySelector<HTMLButtonElement>(".agent-image-lightbox__scrim")!.click();
    await nextTick();
    await nextTick();
    expect(document.body.querySelector(".agent-image-lightbox")).toBeNull();

    await wrapper.find(".agent-markdown__svg-block .agent-markdown__block-fullscreen").trigger("click");
    await nextTick();
    const fullscreenImage = document.body.querySelector(".agent-image-lightbox__image");
    expect(fullscreenImage?.getAttribute("src")).toContain("data:image/svg+xml");
    const zoomButtons = document.body.querySelectorAll<HTMLButtonElement>(".agent-image-lightbox__zoom-button");
    zoomButtons[zoomButtons.length - 1]!.click();
    await nextTick();
    expect(document.body.querySelector(".agent-image-lightbox__zoom-value")?.textContent).toContain("110%");
    document.body.querySelector<HTMLButtonElement>(".agent-image-lightbox__close")!.click();
    await nextTick();
    await nextTick();
    expect(document.body.querySelector(".agent-image-lightbox")).toBeNull();
  });

  it("renders appended streaming markdown blocks without duplicating memoized blocks", async () => {
    const wrapper = mountTracked(AgentMessage, {
      props: {
        message: assistantWith([{
          type: "text",
          state: "streaming",
          text: "First paragraph.\n\nSecond paragraph.",
        }]),
      },
    });
    expect(wrapper.findAll(".agent-markdown__paragraph").map((item) => item.text()))
      .toEqual(["First paragraph.", "Second paragraph."]);

    await wrapper.setProps({
      message: assistantWith([{
        type: "text",
        state: "streaming",
        text: "First paragraph.\n\nSecond paragraph.\n\nThird **bold** paragraph.",
      }]),
    });
    expect(wrapper.findAll(".agent-markdown__paragraph").map((item) => item.text()))
      .toEqual(["First paragraph.", "Second paragraph.", "Third bold paragraph."]);
    expect(wrapper.find(".agent-markdown strong").text()).toBe("bold");
    expect(wrapper.find(".agent-markdown__caret").exists()).toBe(true);

    await wrapper.setProps({
      message: assistantWith([{
        type: "text",
        state: "streaming",
        text: "First paragraph.\n\nSecond paragraph.\n\nThird **bold** paragraph.\n\nFourth paragraph.",
      }]),
    });
    expect(wrapper.findAll(".agent-markdown__paragraph").map((item) => item.text()))
      .toEqual(["First paragraph.", "Second paragraph.", "Third bold paragraph.", "Fourth paragraph."]);
  });

  it("forwards approval events from default tool parts", async () => {
    const part = toolPart({ state: "approval-requested", approval: { id: "approval-1" } });
    const wrapper = mountTracked(AgentMessage, { props: { message: assistantWith([part]) } });

    await wrapper.find(".agent-tool__action").trigger("click");
    const emitted = wrapper.emitted("approve");
    expect(emitted).toHaveLength(1);
    expect(emitted?.[0]?.[0]).toMatchObject({
      part,
      toolCallId: "tc-1",
      approvalId: "approval-1",
    });
  });

  it("forwards pending highlight keep and discard events with annotation ids", async () => {
    const part = toolPart({
      toolName: "highlight_passage",
      output: {
        annotationId: "ann-1",
        status: "pending",
        pageIndex: 2,
        bbox: [10, 20, 110, 50],
        annotation: { id: "ann-1", status: "pending", quote: "Important result" },
      },
    });
    const wrapper = mountTracked(AgentMessage, { props: { message: assistantWith([part]) } });
    await wrapper.find(".agent-tool__action-note").trigger("click");
    expect(wrapper.emitted("focus-source")?.[0]?.[0]).toEqual({
      pageIndex: 2,
      rect: { x: 10, y: 20, width: 100, height: 30 },
      quote: "Important result",
      kind: "passage",
    });

    const buttons = wrapper.findAll(".agent-tool__action");
    expect(buttons.map((button) => button.text())).toEqual(["Keep", "Discard"]);

    await buttons[0].trigger("click");
    await buttons[1].trigger("click");
    expect(wrapper.emitted("keep")?.[0]?.[0]).toMatchObject({
      toolCallId: "tc-1",
      annotationId: "ann-1",
    });
    expect(wrapper.emitted("discard")?.[0]?.[0]).toMatchObject({
      toolCallId: "tc-1",
      annotationId: "ann-1",
    });
  });

  it("uses a custom renderer registry component and forwards its events", async () => {
    const CustomRenderer = defineComponent({
      props: {
        part: { type: Object, required: true },
        toolTitle: { type: String, default: "" },
      },
      emits: ["approve"],
      setup(props, { emit }) {
        return () => h("button", {
          class: "custom-tool",
          type: "button",
          onClick: () => emit("approve"),
        }, props.toolTitle);
      },
    });
    const wrapper = mountTracked(AgentMessage, {
      props: {
        message: assistantWith([toolPart()]),
        toolRenderers: { read_page: CustomRenderer },
        toolTitles: { read_page: "Custom Read" },
      },
    });

    expect(wrapper.find(".agent-tool").exists()).toBe(false);
    const button = wrapper.find("button.custom-tool");
    expect(button.text()).toBe("Custom Read");
    await button.trigger("click");
    expect(wrapper.emitted("approve")?.[0]?.[0]).toMatchObject({
      toolCallId: "tc-1",
      part: expect.objectContaining({ toolName: "read_page" }),
    });
  });

  it("supports a scoped tool slot", () => {
    const wrapper = mountTracked(AgentMessage, {
      props: { message: assistantWith([toolPart()]) },
      slots: {
        tool: (scope: any) => h(
          "button",
          { class: "slotted-tool", type: "button", onClick: () => scope.approve() },
          scope.part.toolName,
        ),
      },
    });
    expect(wrapper.find(".agent-tool").exists()).toBe(false);
    expect(wrapper.find(".slotted-tool").text()).toBe("read_page");
  });
});

describe("AgentToolPart", () => {
  it("collapses and expands arguments, output and error details", async () => {
    const wrapper = mountTracked(AgentToolPart, { props: { part: toolPart() } });
    expect(wrapper.find(".agent-tool__body").exists()).toBe(false);
    expect(wrapper.find(".agent-tool__toggle").attributes("aria-expanded")).toBe("false");
    expect(wrapper.find(".agent-tool__toggle").attributes("title")).toBe("Show details");

    await wrapper.find(".agent-tool__toggle").trigger("click");
    expect(wrapper.find(".agent-tool__toggle").attributes("aria-expanded")).toBe("true");
    expect(wrapper.find(".agent-tool__toggle").attributes("title")).toBe("Hide details");
    const codeBlocks = wrapper.findAll(".agent-tool__code");
    expect(codeBlocks).toHaveLength(2);
    expect(codeBlocks[0].text()).toContain('"pageIndex": 2');
    expect(codeBlocks[1].text()).toContain('"text": "page text"');

    await wrapper.find(".agent-tool__toggle").trigger("click");
    expect(wrapper.find(".agent-tool__body").exists()).toBe(false);
  });

  it("shows error state details and status labels", async () => {
    const wrapper = mountTracked(AgentToolPart, {
      props: {
        part: toolPart({ state: "output-error", output: undefined, errorText: "Provider failed" }),
      },
    });
    expect(wrapper.find(".agent-tool").classes()).toContain("is-output-error");
    expect(wrapper.find(".agent-tool__status").text()).toBe("Failed");
    await wrapper.find(".agent-tool__toggle").trigger("click");
    expect(wrapper.find(".agent-tool__error").text()).toBe("Provider failed");
    expect(wrapper.find(".agent-tool__error").attributes("role")).toBe("alert");
  });

  it("supports defaultOpen, empty details and custom renderer slots", () => {
    const openWrapper = mountTracked(AgentToolPart, {
      props: { part: toolPart({ input: undefined, output: undefined }), defaultOpen: true },
    });
    expect(openWrapper.find(".agent-tool__body").exists()).toBe(true);
    expect(openWrapper.find(".agent-tool__empty").text()).toBe("No details");
    openWrapper.unmount();

    const slotWrapper = mountTracked(AgentToolPart, {
      props: { part: toolPart() },
      slots: { renderer: '<div class="custom-renderer">Custom</div>' },
    });
    expect(slotWrapper.find(".agent-tool__header").exists()).toBe(false);
    expect(slotWrapper.find(".custom-renderer").text()).toBe("Custom");
  });

  it("emits approval actions and respects disabled", async () => {
    const part = toolPart({ state: "approval-requested", approval: { id: "approval-1" } });
    const wrapper = mountTracked(AgentToolPart, { props: { part, disabled: true } });
    const buttons = wrapper.findAll(".agent-tool__action");
    expect(buttons).toHaveLength(2);
    expect(buttons[0].attributes("disabled")).toBeDefined();
    for (const button of buttons) {
      await button.trigger("click");
    }
    expect(wrapper.emitted("approve")).toBeUndefined();
    expect(wrapper.emitted("reject")).toBeUndefined();

    await wrapper.setProps({ disabled: false });
    const enabled = wrapper.findAll(".agent-tool__action");
    await enabled[0].trigger("click");
    await enabled[1].trigger("click");
    expect(wrapper.emitted("approve")?.[0]?.[0]).toEqual({ part, toolCallId: "tc-1", approvalId: "approval-1" });
    expect(wrapper.emitted("reject")?.[0]?.[0]).toEqual({ part, toolCallId: "tc-1", approvalId: "approval-1" });
  });

  it("shows pending highlight confirmation only while status is pending", async () => {
    const part = toolPart({
      toolName: "highlight_passage",
      output: {
        annotationId: "ann-1",
        status: "pending",
        pageIndex: 2,
        bbox: [10, 20, 110, 50],
        annotation: { id: "ann-1", status: "pending", quote: "Important result" },
      },
    });
    const wrapper = mountTracked(AgentToolPart, { props: { part } });
    expect(wrapper.find(".agent-tool").classes()).toContain("is-pending-highlight");
    const note = wrapper.find(".agent-tool__action-note");
    expect(note.text()).toContain("Pending highlight");
    expect(note.find(".agent-tool__action-note-hint").text()).toBe("View in PDF");
    expect(note.attributes("aria-label")).toBe("Jump to quoted passage on page 3 in PDF");
    await note.trigger("click");
    expect(wrapper.emitted("focus-source")?.[0]?.[0]).toEqual({
      pageIndex: 2,
      rect: { x: 10, y: 20, width: 100, height: 30 },
      quote: "Important result",
      kind: "passage",
    });
    await wrapper.findAll(".agent-tool__action")[0].trigger("click");
    expect(wrapper.emitted("keep")?.[0]?.[0]).toMatchObject({ annotationId: "ann-1", toolCallId: "tc-1" });

    await wrapper.setProps({ part: { ...part, output: { annotationId: "ann-1", status: "confirmed" } } });
    expect(wrapper.find(".agent-tool__actions").exists()).toBe(false);
  });

  it("derives pending highlight jump bounds from quads and disables missing locations", async () => {
    const fallback = toolPart({
      toolName: "highlight_passage",
      output: {
        annotationId: "ann-quad",
        status: "pending",
        annotation: {
          id: "ann-quad",
          status: "pending",
          pageNumber: 4,
          quote: "Quad passage",
          quads: [[5, 10, 25, 10, 25, 30, 5, 30]],
        },
      },
    });
    const wrapper = mountTracked(AgentToolPart, { props: { part: fallback } });
    const note = wrapper.find(".agent-tool__action-note");
    expect(note.attributes("disabled")).toBeUndefined();
    await note.trigger("click");
    expect(wrapper.emitted("focus-source")?.[0]?.[0]).toEqual({
      pageIndex: 3,
      rect: { x: 5, y: 10, width: 20, height: 20 },
      quote: "Quad passage",
      kind: "passage",
    });

    const missing = toolPart({
      toolName: "highlight_passage",
      output: { annotationId: "ann-missing", status: "pending" },
    });
    await wrapper.setProps({ part: missing });
    expect(wrapper.find(".agent-tool__action-note").attributes("disabled")).toBeDefined();
    expect(wrapper.emitted("focus-source")).toHaveLength(1);
  });

  it("jumps to a pending highlight using only pageIndex and quote", async () => {
    const part = toolPart({
      toolName: "highlight_passage",
      output: {
        annotationId: "ann-quote-only",
        status: "pending",
        pageIndex: 2,
        annotation: {
          id: "ann-quote-only",
          status: "pending",
          pageIndex: 2,
          quote: "Quote only passage",
        },
      },
    });
    const wrapper = mountTracked(AgentToolPart, { props: { part } });
    const note = wrapper.find(".agent-tool__action-note");
    expect(note.attributes("disabled")).toBeUndefined();
    await note.trigger("click");
    expect(wrapper.emitted("focus-source")?.[0]?.[0]).toEqual({
      pageIndex: 2,
      quote: "Quote only passage",
      kind: "passage",
    });
  });
});

describe("AgentConversation", () => {
  it("renders the load-older control and forwards click events", async () => {
    const wrapper = mountTracked(AgentConversation, {
      props: {
        messages: [{ id: "u1", role: "user", parts: [{ type: "text", text: "Hello" }] }],
        hasMore: true,
      },
    });
    expect(wrapper.findAll(".agent-message")).toHaveLength(1);
    const button = wrapper.find(".agent-conversation__load-older");
    expect(button.exists()).toBe(true);
    expect(button.text()).toBe("Load earlier");
    expect(button.attributes("disabled")).toBeUndefined();
    await button.trigger("click");
    expect(wrapper.emitted("load-older")).toHaveLength(1);

    await wrapper.setProps({ loadingOlder: true });
    expect(wrapper.find(".agent-conversation__load-older").text()).toBe("Loading earlier…");
    expect(wrapper.find(".agent-conversation__load-older").attributes("disabled")).toBeDefined();

    await wrapper.setProps({ hasMore: false, loadingOlder: false });
    expect(wrapper.find(".agent-conversation__load-older").exists()).toBe(false);
  });

  it("auto-loads older messages when the user scrolls near the top", async () => {
    const wrapper = mountTracked(AgentConversation, {
      props: {
        messages: [{ id: "u1", role: "user", parts: [{ type: "text", text: "Hello" }] }],
        hasMore: true,
      },
    });
    const scroller = wrapper.find(".agent-conversation__scroller");
    const element = scroller.element as HTMLElement;
    Object.defineProperty(element, "scrollHeight", { configurable: true, value: 1000 });
    Object.defineProperty(element, "clientHeight", { configurable: true, value: 300 });
    Object.defineProperty(element, "scrollTop", {
      configurable: true,
      writable: true,
      value: 500,
    });

    await scroller.trigger("wheel");
    await scroller.trigger("scroll");
    expect(wrapper.emitted("load-older")).toBeUndefined();

    element.scrollTop = 40;
    await scroller.trigger("scroll");
    expect(wrapper.emitted("load-older")).toHaveLength(1);

    await scroller.trigger("scroll");
    expect(wrapper.emitted("load-older")).toHaveLength(1);
  });

  it("preserves scroll position when older messages are prepended", async () => {
    const recent: AgentUIMessage[] = [
      { id: "u2", role: "user", parts: [{ type: "text", text: "Recent" }] },
    ];
    const wrapper = mountTracked(AgentConversation, { props: { messages: recent } });
    const element = wrapper.find(".agent-conversation__scroller").element as HTMLElement;
    Object.defineProperty(element, "scrollHeight", {
      configurable: true,
      get: () => element.querySelectorAll(".agent-message").length > 1 ? 800 : 500,
    });
    Object.defineProperty(element, "clientHeight", { configurable: true, value: 300 });
    element.scrollTop = 100;

    await wrapper.setProps({
      messages: [
        { id: "u1", role: "user", parts: [{ type: "text", text: "Older" }] },
        ...recent,
      ],
    });
    await nextTick();
    await nextTick();

    expect(element.scrollTop).toBe(400);
  });

  it("renders empty state, header and composer slots", () => {
    const wrapper = mountTracked(AgentConversation, {
      props: { messages: [], labels: { emptyTitle: "问点什么", emptyDescription: "从当前页开始" } },
      slots: {
        header: '<div class="header-slot">Header</div>',
        composer: '<div class="composer-slot">Composer</div>',
      },
    });
    expect(wrapper.find(".header-slot").text()).toBe("Header");
    expect(wrapper.find(".agent-conversation__empty-title").text()).toBe("问点什么");
    expect(wrapper.find(".agent-conversation__empty-description").text()).toBe("从当前页开始");
    expect(wrapper.find(".composer-slot").text()).toBe("Composer");
  });

  it("renders the before-messages slot before the message list", () => {
    const messages: AgentUIMessage[] = [
      { id: "u1", role: "user", parts: [{ type: "text", text: "Question" }] },
      { id: "a1", role: "assistant", parts: [{ type: "text", text: "Answer" }] },
    ];
    const wrapper = mountTracked(AgentConversation, {
      props: { messages },
      slots: {
        "before-messages": '<div class="context-checkpoint">Checkpoint</div>',
        composer: '<div class="composer-slot">Composer</div>',
      },
    });

    const container = wrapper.find(".agent-conversation__before-messages");
    expect(container.exists()).toBe(true);
    expect(container.find(".context-checkpoint").text()).toBe("Checkpoint");
    const column = wrapper.find(".agent-conversation__column").element;
    const checkpoint = container.element;
    const list = wrapper.find(".agent-conversation__messages").element;
    expect(checkpoint.compareDocumentPosition(list) & Node.DOCUMENT_POSITION_FOLLOWING)
      .toBeTruthy();
    expect(column.contains(checkpoint)).toBe(true);
    expect(wrapper.find(".composer-slot").text()).toBe("Composer");
  });

  it("renders messages, busy indicator and forwards tool keep events", async () => {
    const highlightPart = toolPart({
      toolName: "highlight_passage",
      output: { annotationId: "ann-9", status: "pending" },
    });
    const messages: AgentUIMessage[] = [
      { id: "u1", role: "user", parts: [{ type: "text", text: "Highlight it" }] },
      assistantWith([{ type: "text", text: "Sure" }, highlightPart]),
    ];
    const onKeep = vi.fn();
    const wrapper = mountTracked(AgentConversation, {
      props: { messages, busy: true, onKeep },
    });

    expect(wrapper.findAll(".agent-message")).toHaveLength(2);
    expect(wrapper.find(".agent-conversation__messages").attributes("aria-busy")).toBe("true");
    expect(wrapper.find(".agent-conversation__running").exists()).toBe(true);
    expect(wrapper.find(".agent-conversation__running-text-content").text())
      .toBe("Deep diving for 1s ···");
    expect(wrapper.find(".agent-conversation__visually-hidden").text()).toBe("Deep diving");
    await wrapper.find(".agent-tool__action").trigger("click");
    expect(onKeep).toHaveBeenCalledWith(expect.objectContaining({ annotationId: "ann-9" }));
  });

  it("ticks the running clock in whole seconds", async () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-01-01T00:00:00.000Z"));
    try {
      const wrapper = mountTracked(AgentConversation, {
        props: {
          messages: [{ id: "u1", role: "user", parts: [{ type: "text", text: "Think" }] }],
          busy: true,
        },
      });
      await nextTick();
      expect(wrapper.find(".agent-conversation__running-text-content").text())
        .toBe("Deep diving for 1s ···");

      vi.advanceTimersByTime(2_000);
      await nextTick();
      expect(wrapper.find(".agent-conversation__running-text-content").text())
        .toBe("Deep diving for 2s ···");

      await wrapper.setProps({ busy: false });
      expect(wrapper.find(".agent-conversation__running").exists()).toBe(false);
      wrapper.unmount();
    } finally {
      vi.clearAllTimers();
      vi.useRealTimers();
    }
  });

  it("auto-scrolls on mount and when messages are appended", async () => {
    const scrollTo = vi.fn();
    const original = HTMLElement.prototype.scrollTo;
    HTMLElement.prototype.scrollTo = scrollTo as unknown as typeof HTMLElement.prototype.scrollTo;
    try {
      const wrapper = mountTracked(AgentConversation, {
        props: {
          messages: [{ id: "u1", role: "user", parts: [{ type: "text", text: "Hello" }] }],
        },
      });
      await nextTick();
      expect(scrollTo).toHaveBeenCalled();
      scrollTo.mockClear();
      await wrapper.setProps({
        messages: [
          { id: "u1", role: "user", parts: [{ type: "text", text: "Hello" }] },
          { id: "a1", role: "assistant", parts: [{ type: "text", text: "Hi" }] },
        ],
      });
      await nextTick();
      await nextTick();
      expect(scrollTo).toHaveBeenCalled();
    } finally {
      HTMLElement.prototype.scrollTo = original;
    }
  });

  it("coalesces streaming auto-scroll updates into one animation frame", async () => {
    const scrollTo = vi.fn();
    const originalScrollTo = HTMLElement.prototype.scrollTo;
    HTMLElement.prototype.scrollTo = scrollTo as unknown as typeof HTMLElement.prototype.scrollTo;
    const frames: FrameRequestCallback[] = [];
    const rafSpy = vi.spyOn(window, "requestAnimationFrame").mockImplementation((callback) => {
      frames.push(callback);
      return frames.length;
    });
    const cancelRafSpy = vi.spyOn(window, "cancelAnimationFrame").mockImplementation(() => undefined);
    try {
      const baseMessage: AgentUIMessage = {
        id: "a1",
        role: "assistant",
        parts: [{ type: "text", state: "streaming", text: "Hel" }],
      };
      const wrapper = mountTracked(AgentConversation, { props: { messages: [baseMessage] } });
      await nextTick();
      await nextTick();
      scrollTo.mockClear();
      frames.length = 0;

      await wrapper.setProps({
        messages: [{ ...baseMessage, parts: [{ type: "text", state: "streaming", text: "Hello" }] }],
      });
      await nextTick();
      await wrapper.setProps({
        messages: [{ ...baseMessage, parts: [{ type: "text", state: "streaming", text: "Hello world" }] }],
      });
      await nextTick();

      expect(frames).toHaveLength(1);
      expect(scrollTo).not.toHaveBeenCalled();
      frames[0]!(16);
      expect(scrollTo).toHaveBeenCalledTimes(1);
    } finally {
      rafSpy.mockRestore();
      cancelRafSpy.mockRestore();
      HTMLElement.prototype.scrollTo = originalScrollTo;
    }
  });

  it("forwards a custom tool slot when provided", () => {
    const wrapper = mountTracked(AgentConversation, {
      props: { messages: [assistantWith([toolPart()])] },
      slots: {
        tool: (scope: any) => h("div", { class: "conversation-tool-slot" }, scope.part.toolName),
      },
    });
    expect(wrapper.find(".agent-tool").exists()).toBe(false);
    expect(wrapper.find(".conversation-tool-slot").text()).toBe("read_page");
  });

  it("renders at most three follow-up questions inside the assistant message and emits selection", async () => {
    const wrapper = mountTracked(AgentConversation, {
      props: {
        messages: [
          assistantWith([{ type: "text", text: "Answer" }], {
            followUpQuestions: ["First?", "", "first?", "Second?", "Third?", "Fourth?"],
          }),
        ],
      },
    });
    const message = wrapper.find(".agent-message.is-assistant");
    expect(message.find(".agent-message__follow-ups").exists()).toBe(true);
    const questions = message.findAll(".agent-message__follow-up");
    expect(questions).toHaveLength(3);
    expect(questions.map((question) => question.find(".agent-message__follow-up-text").text()))
      .toEqual(["First?", "Second?", "Third?"]);
    await questions[0]!.trigger("click");
    expect(wrapper.emitted("select-follow-up")?.[0]).toEqual(["First?"]);
  });

  it("keeps follow-up questions hidden until ready questions exist", async () => {
    const wrapper = mountTracked(AgentConversation, {
      props: {
        messages: [assistantWith([{ type: "text", text: "Answer" }])],
      },
    });
    expect(wrapper.find(".agent-message__follow-ups").exists()).toBe(false);

    await wrapper.setProps({
      messages: [
        assistantWith([{ type: "text", text: "Answer" }], {
          followUpQuestions: ["Ready question?"],
        }),
      ],
    });
    expect(wrapper.find(".agent-message__follow-ups").exists()).toBe(true);
    expect(wrapper.findAll(".agent-message__follow-up-text").map((item) => item.text()))
      .toEqual(["Ready question?"]);
    expect(wrapper.find(".agent-message__follow-ups-status").exists()).toBe(false);
    expect(wrapper.find(".agent-message__follow-up-skeleton").exists()).toBe(false);
  });

  it("binds follow-up questions to each assistant message independently", () => {
    const wrapper = mountTracked(AgentConversation, {
      props: {
        messages: [
          assistantWith([{ type: "text", text: "First answer" }], {
            followUpQuestions: ["First follow-up?"],
          }),
          assistantWith([{ type: "text", text: "Second answer" }], {
            followUpQuestions: ["Second follow-up?"],
          }),
        ],
      },
    });
    const messages = wrapper.findAll(".agent-message.is-assistant");
    expect(messages).toHaveLength(2);
    expect(messages[0]!.findAll(".agent-message__follow-up-text").map((item) => item.text()))
      .toEqual(["First follow-up?"]);
    expect(messages[1]!.findAll(".agent-message__follow-up-text").map((item) => item.text()))
      .toEqual(["Second follow-up?"]);
    expect(wrapper.find(".agent-conversation__follow-ups").exists()).toBe(false);
  });

  it("hides follow-up questions when the feature is disabled", () => {
    const wrapper = mountTracked(AgentConversation, {
      props: {
        followUpsEnabled: false,
        messages: [
          assistantWith([{ type: "text", text: "Answer" }], {
            followUpQuestions: ["Hidden question?"],
          }),
        ],
      },
    });
    expect(wrapper.find(".agent-message__follow-ups").exists()).toBe(false);
  });

  it("styles follow-up questions with agent theme tokens and reduced-motion fallback", () => {
    const source = readFileSync(
      resolve(process.cwd(), "packages/agent-ui-vue/src/components/AgentMessage.vue"),
      "utf8",
    );
    const start = source.indexOf(".agent-message__follow-up {");
    const cardRule = source.slice(start, source.indexOf("}", start));
    expect(cardRule).toContain("border-radius: var(--agent-radius-sm, 8px);");
    expect(cardRule).toContain("background: transparent;");
    expect(cardRule).toContain("color: var(--agent-text, #1c2430);");
    expect(source).toContain("var(--agent-accent-soft");
    const reducedMotion = source.slice(source.indexOf("@media (prefers-reduced-motion: reduce)"));
    expect(reducedMotion).toContain(".agent-message__follow-ups");
    expect(reducedMotion).toContain(".agent-message__follow-up");
    expect(source).not.toContain("follow-up-skeleton");
    expect(source).not.toContain("follow-up-shimmer");
  });
});

describe("AgentComposer", () => {
  it("renders context chips, model menu trigger and send disabled state", async () => {
    const wrapper = mountTracked(AgentComposer, {
      props: {
        modelValue: "",
        model: "gpt-4o",
        modelOptions: ["gpt-4o"],
        reasoning: "low",
        contexts: [
          { id: "page", label: "Page 2" },
          { id: "sel", label: "Selection", removable: false },
        ],
        maxRows: 4,
      },
    });
    expect(wrapper.find(".agent-composer__model-trigger").exists()).toBe(true);
    expect(wrapper.find(".agent-composer__model-name").text()).toBe("gpt-4o");
    expect(wrapper.find(".agent-composer__model-effort").text()).toBe("Low");
    expect(wrapper.find("input.agent-composer__reasoning-range").exists()).toBe(false);
    expect(wrapper.find("input[type=range]").exists()).toBe(false);
    expect(wrapper.find("textarea").attributes("placeholder")).toBe("Ask about this paper…");
    expect(wrapper.find("textarea").attributes("style")).toContain("max-height: 104px");
    expect(wrapper.findAll(".agent-composer__chip-label").map((chip) => chip.text())).toEqual(["Page 2", "Selection"]);
    expect(wrapper.find(".agent-composer__contexts-label").exists()).toBe(false);
    expect(wrapper.find(".agent-composer__contexts").attributes("aria-label")).toBe("Context");
    expect(wrapper.findAll(".agent-composer__chip-remove")).toHaveLength(1);
    expect(wrapper.find(".agent-composer__chip-remove").attributes("aria-label")).toBe("Remove context: Page 2");
    expect(wrapper.find(".agent-composer__action").attributes("disabled")).toBeDefined();

    await wrapper.find(".agent-composer__model-trigger").trigger("click");
    expect(wrapper.find('[data-model-root-pane="model"]').exists()).toBe(true);
    expect(wrapper.find('[data-model-root-pane="effort"]').exists()).toBe(true);
    expect(wrapper.find('[data-model-root-pane="model"] .agent-composer__model-nav-label').text()).toBe("Model");
    expect(wrapper.find('[data-model-root-pane="model"] .agent-composer__model-nav-value').text()).toBe("gpt-4o");
    expect(wrapper.find('[data-model-root-pane="effort"] .agent-composer__model-nav-value').text()).toBe("Low");
    expect(wrapper.find(".agent-composer__model-option").exists()).toBe(false);
  });

  it("emits input, send, reasoning and context removal events", async () => {
    const wrapper = mountTracked(AgentComposer, {
      props: {
        modelValue: "Hello",
        model: "gpt-4o",
        modelOptions: ["gpt-4o"],
        reasoning: "medium",
        contexts: [{ id: "page", label: "Page 3" }],
      },
    });
    const textarea = wrapper.find("textarea");
    await textarea.setValue("Updated");
    expect(wrapper.emitted("update:modelValue")?.[0]).toEqual(["Updated"]);

    await textarea.trigger("keydown", { key: "Enter" });
    expect(wrapper.emitted("send")?.[0]?.[0]).toEqual({
      text: "Hello",
      reasoning: "medium",
      model: "gpt-4o",
      contexts: [{ id: "page", label: "Page 3" }],
    });

    await wrapper.find(".agent-composer__model-trigger").trigger("click");
    await wrapper.find('[data-model-root-pane="effort"]').trigger("click");
    const efforts = wrapper.findAll(".agent-composer__reasoning-option");
    expect(efforts.map((option) => option.text())).toEqual(["Off", "Low", "Medium", "High"]);
    expect(efforts[2].classes()).toContain("is-selected");
    await efforts[3].trigger("click");
    expect(wrapper.emitted("update:reasoning")?.[0]).toEqual(["high"]);
    expect(wrapper.find(".agent-composer__model-menu").exists()).toBe(false);
    await wrapper.find(".agent-composer__chip-remove").trigger("click");
    expect(wrapper.emitted("remove-context")?.[0]).toEqual(["page"]);
  });

  it("switches between multiple models and includes the selected model in sends", async () => {
    const wrapper = mountTracked(AgentComposer, {
      props: {
        modelValue: "Compare methods",
        model: "gpt-4o",
        modelOptions: ["gpt-4o", "gpt-4o-mini", "gpt-4o"],
        reasoning: "high",
      },
    });
    const trigger = wrapper.find(".agent-composer__model-trigger");
    expect(trigger.exists()).toBe(true);
    expect(trigger.text()).toContain("gpt-4o");
    expect(trigger.text()).toContain("High");
    await trigger.trigger("click");
    await wrapper.find('[data-model-root-pane="model"]').trigger("click");
    const options = wrapper.findAll(".agent-composer__model-option");
    expect(options.map((option) => option.text())).toEqual(["gpt-4o", "gpt-4o-mini"]);
    await options[1].trigger("click");
    expect(wrapper.emitted("update:model")?.[0]).toEqual(["gpt-4o-mini"]);
    expect(wrapper.find(".agent-composer__model-menu").exists()).toBe(false);

    await wrapper.setProps({ model: "gpt-4o-mini" });
    await wrapper.find(".agent-composer__action").trigger("click");
    expect(wrapper.emitted("send")?.[0]?.[0]).toMatchObject({
      text: "Compare methods",
      reasoning: "high",
      model: "gpt-4o-mini",
    });
  });

  it("filters models and supports keyboard selection in the model pane", async () => {
    const wrapper = mountTracked(AgentComposer, {
      props: {
        modelValue: "Compare methods",
        model: "gpt-4o",
        modelOptions: ["gpt-4o", "gpt-4o-mini", "claude-3-7-sonnet"],
      },
    });
    await wrapper.find(".agent-composer__model-trigger").trigger("click");
    await wrapper.find('[data-model-root-pane="model"]').trigger("click");
    const search = wrapper.find<HTMLInputElement>(".agent-composer__model-search-input");
    expect(search.exists()).toBe(true);

    await search.setValue("mini");
    expect(wrapper.findAll(".agent-composer__model-option").map((option) => option.text())).toEqual(["gpt-4o-mini"]);
    expect(wrapper.find(".agent-composer__model-search-clear").exists()).toBe(true);
    await wrapper.find(".agent-composer__model-search-clear").trigger("click");
    expect(wrapper.findAll(".agent-composer__model-option").map((option) => option.text())).toEqual([
      "gpt-4o",
      "gpt-4o-mini",
      "claude-3-7-sonnet",
    ]);

    await search.setValue("not-a-model");
    expect(wrapper.findAll(".agent-composer__model-option")).toHaveLength(0);
    expect(wrapper.find(".agent-composer__model-empty").text()).toBe("No matching models");
    await search.setValue("");

    const menu = wrapper.find(".agent-composer__model-menu");
    await menu.trigger("keydown", { key: "ArrowDown" });
    expect(wrapper.findAll(".agent-composer__model-option")[1].classes()).toContain("is-active");
    await menu.trigger("keydown", { key: "End" });
    expect(wrapper.findAll(".agent-composer__model-option")[2].classes()).toContain("is-active");
    await menu.trigger("keydown", { key: "ArrowUp" });
    expect(wrapper.findAll(".agent-composer__model-option")[1].classes()).toContain("is-active");
    await menu.trigger("keydown", { key: "Home" });
    expect(wrapper.findAll(".agent-composer__model-option")[0].classes()).toContain("is-active");
    await menu.trigger("keydown", { key: "ArrowDown" });
    await menu.trigger("keydown", { key: "Enter" });
    expect(wrapper.emitted("update:model")?.[0]).toEqual(["gpt-4o-mini"]);
    expect(wrapper.find(".agent-composer__model-menu").exists()).toBe(false);
  });

  it("groups grouped model options by provider, searches provider/model and sends providerId", async () => {
    const wrapper = mountTracked(AgentComposer, {
      props: {
        modelValue: "Compare methods",
        model: "gpt-4o",
        providerId: "anthropic",
        groupedModelOptions: [
          { providerId: "openai", providerName: "OpenAI", model: "gpt-4o" },
          { providerId: "openai", providerName: "OpenAI", model: "gpt-4o-mini" },
          { providerId: "anthropic", providerName: "Anthropic", model: "gpt-4o" },
          { providerId: "anthropic", providerName: "Anthropic", model: "claude-3-7-sonnet" },
        ],
        reasoning: "high",
      },
    });

    expect(wrapper.find(".agent-composer__model-provider").text()).toBe("Anthropic");
    expect(wrapper.find(".agent-composer__model-name").text()).toBe("gpt-4o");
    expect(wrapper.find(".agent-composer__model-trigger").text()).toContain("Anthropic");
    await wrapper.find(".agent-composer__model-trigger").trigger("click");
    expect(wrapper.find('[data-model-root-pane="model"] .agent-composer__model-nav-value').text()).toBe("Anthropic / gpt-4o");
    await wrapper.find('[data-model-root-pane="model"]').trigger("click");

    expect(wrapper.find(".agent-composer__model-options").attributes("role")).toBe("listbox");
    expect(wrapper.findAll(".agent-composer__model-group").map((group) => group.attributes("aria-label"))).toEqual([
      "OpenAI",
      "Anthropic",
    ]);
    expect(wrapper.findAll(".agent-composer__model-group-label").map((label) => label.text())).toEqual([
      "OpenAI",
      "Anthropic",
    ]);
    const options = wrapper.findAll(".agent-composer__model-option");
    expect(options).toHaveLength(4);
    expect(options[0].attributes("aria-selected")).toBe("false");
    expect(options[2].attributes("aria-selected")).toBe("true");
    expect(options[2].classes()).toContain("is-selected");

    const search = wrapper.find<HTMLInputElement>(".agent-composer__model-search-input");
    await search.setValue("openai mini");
    expect(wrapper.findAll(".agent-composer__model-group-label").map((label) => label.text())).toEqual(["OpenAI"]);
    expect(wrapper.findAll(".agent-composer__model-option").map((option) => option.text())).toEqual(["gpt-4o-mini"]);
    await search.setValue("oai mini");
    expect(wrapper.findAll(".agent-composer__model-option").map((option) => option.text())).toEqual(["gpt-4o-mini"]);
    await search.setValue("anthropic/claude");
    expect(wrapper.findAll(".agent-composer__model-group-label").map((label) => label.text())).toEqual(["Anthropic"]);
    expect(wrapper.findAll(".agent-composer__model-option").map((option) => option.text())).toEqual(["claude-3-7-sonnet"]);

    await wrapper.find(".agent-composer__model-option").trigger("click");
    expect(wrapper.emitted("update:model")?.[0]).toEqual(["claude-3-7-sonnet"]);
    expect(wrapper.emitted("select-model")?.[0]).toEqual([{
      providerId: "anthropic",
      providerName: "Anthropic",
      model: "claude-3-7-sonnet",
    }]);

    await wrapper.setProps({ model: "claude-3-7-sonnet", providerId: "anthropic" });
    await wrapper.find(".agent-composer__action").trigger("click");
    expect(wrapper.emitted("send")?.[0]?.[0]).toMatchObject({
      text: "Compare methods",
      reasoning: "high",
      providerId: "anthropic",
      model: "claude-3-7-sonnet",
    });
  });

  it("supports grouped menu keyboard navigation, focus and Escape handling", async () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const wrapper = mountTracked(AgentComposer, {
      attachTo: host,
      props: {
        modelValue: "Hello",
        model: "claude-3-7-sonnet",
        providerId: "anthropic",
        groupedModelOptions: [
          { providerId: "anthropic", providerName: "Anthropic", model: "claude-3-7-sonnet" },
          { providerId: "anthropic", providerName: "Anthropic", model: "claude-3-5-haiku" },
          { providerId: "openai", providerName: "OpenAI", model: "gpt-4o" },
        ],
      },
    });

    await wrapper.find(".agent-composer__model-trigger").trigger("click");
    await wrapper.find('[data-model-root-pane="model"]').trigger("click");
    await nextTick();
    const search = wrapper.find<HTMLInputElement>(".agent-composer__model-search-input");
    expect(document.activeElement).toBe(search.element);

    const menu = wrapper.find(".agent-composer__model-menu");
    await menu.trigger("keydown", { key: "ArrowDown" });
    expect(wrapper.findAll(".agent-composer__model-option")[1].classes()).toContain("is-active");
    await menu.trigger("keydown", { key: "Enter" });
    expect(wrapper.emitted("update:model")?.[0]).toEqual(["claude-3-5-haiku"]);
    expect(wrapper.emitted("select-model")?.[0]).toEqual([{
      providerId: "anthropic",
      providerName: "Anthropic",
      model: "claude-3-5-haiku",
    }]);
    expect(wrapper.find(".agent-composer__model-menu").exists()).toBe(false);

    await wrapper.find(".agent-composer__model-trigger").trigger("keydown", { key: "ArrowDown" });
    await wrapper.find('[data-model-root-pane="model"]').trigger("click");
    await wrapper.find(".agent-composer__model-search-input").setValue("openai");
    expect(wrapper.findAll(".agent-composer__model-group-label").map((label) => label.text())).toEqual(["OpenAI"]);
    expect(wrapper.findAll(".agent-composer__model-option").map((option) => option.text())).toEqual(["gpt-4o"]);
    await wrapper.find(".agent-composer__model-menu").trigger("keydown", { key: "Escape" });
    expect(wrapper.find('[data-model-root-pane="model"]').exists()).toBe(true);
    await wrapper.find(".agent-composer__model-menu").trigger("keydown", { key: "Escape" });
    expect(wrapper.find(".agent-composer__model-menu").exists()).toBe(false);
    wrapper.unmount();
    const wrapperIndex = wrappers.indexOf(wrapper);
    if (wrapperIndex >= 0) wrappers.splice(wrapperIndex, 1);
    host.remove();
  });

  it("renders a single configured provider group clearly", async () => {
    const wrapper = mountTracked(AgentComposer, {
      props: {
        modelValue: "",
        model: "deepseek-chat",
        providerId: "deepseek",
        groupedModelOptions: [
          { providerId: "deepseek", providerName: "DeepSeek", model: "deepseek-chat" },
        ],
      },
    });

    expect(wrapper.find(".agent-composer__model-provider").text()).toBe("DeepSeek");
    expect(wrapper.find(".agent-composer__model-name").text()).toBe("deepseek-chat");
    await wrapper.find(".agent-composer__model-trigger").trigger("click");
    await wrapper.find('[data-model-root-pane="model"]').trigger("click");
    expect(wrapper.findAll(".agent-composer__model-group-label").map((label) => label.text())).toEqual(["DeepSeek"]);
    expect(wrapper.findAll(".agent-composer__model-option")).toHaveLength(1);
    expect(wrapper.find(".agent-composer__model-option").attributes("aria-selected")).toBe("true");
  });

  it("backs out of the effort pane with Escape before closing the root menu", async () => {
    const wrapper = mountTracked(AgentComposer, {
      props: {
        modelValue: "",
        model: "gpt-4o",
        modelOptions: ["gpt-4o"],
        reasoning: "medium",
      },
    });
    await wrapper.find(".agent-composer__model-trigger").trigger("keydown", { key: "ArrowDown" });
    expect(wrapper.find(".agent-composer__model-menu").exists()).toBe(true);
    await wrapper.find('[data-model-root-pane="effort"]').trigger("click");
    expect(wrapper.find(".agent-composer__reasoning-option").exists()).toBe(true);

    const menu = wrapper.find(".agent-composer__model-menu");
    await menu.trigger("keydown", { key: "Escape" });
    expect(wrapper.find('[data-model-root-pane="effort"]').exists()).toBe(true);
    expect(wrapper.find(".agent-composer__reasoning-option").exists()).toBe(false);

    await wrapper.find(".agent-composer__model-menu").trigger("keydown", { key: "Escape" });
    expect(wrapper.find(".agent-composer__model-menu").exists()).toBe(false);
  });

  it("shows the model selector when only one model is available", () => {
    const wrapper = mountTracked(AgentComposer, {
      props: { modelValue: "", model: "only-model", modelOptions: ["only-model"] },
    });
    expect(wrapper.find(".agent-composer__model-trigger").exists()).toBe(true);
    expect(wrapper.find(".agent-composer__model-name").text()).toBe("only-model");
  });

  it("handles Shift+Enter, IME composition, empty sends and busy stop", async () => {
    const wrapper = mountTracked(AgentComposer, { props: { modelValue: "Line 1" } });
    const textarea = wrapper.find("textarea");

    await textarea.trigger("keydown", { key: "Enter", shiftKey: true });
    expect(wrapper.emitted("send")).toBeUndefined();

    await textarea.trigger("compositionstart");
    await textarea.trigger("keydown", { key: "Enter" });
    expect(wrapper.emitted("send")).toBeUndefined();
    await textarea.trigger("compositionend");
    await textarea.trigger("keydown", { key: "Enter" });
    expect(wrapper.emitted("send")).toHaveLength(1);

    await wrapper.setProps({ modelValue: "   " });
    await textarea.trigger("keydown", { key: "Enter" });
    expect(wrapper.emitted("send")).toHaveLength(1);

    await wrapper.setProps({ busy: true, modelValue: "Still here" });
    expect(wrapper.find(".agent-composer__action.is-stop").exists()).toBe(true);
    await wrapper.find(".agent-composer__action.is-stop").trigger("click");
    expect(wrapper.emitted("stop")).toHaveLength(1);
  });

  it("respects disabled and custom placeholder overrides", () => {
    const wrapper = mountTracked(AgentComposer, {
      props: {
        modelValue: "Hi",
        model: "gpt-4o",
        modelOptions: ["gpt-4o"],
        disabled: true,
        placeholder: "输入问题",
        labels: { composerSend: "发出" },
      },
    });
    expect(wrapper.find("textarea").attributes("disabled")).toBeDefined();
    expect(wrapper.find("textarea").attributes("placeholder")).toBe("输入问题");
    expect(wrapper.find(".agent-composer__model-trigger").attributes("disabled")).toBeDefined();
    expect(wrapper.find(".agent-composer__action").attributes("aria-label")).toBe("发出");
  });

  it("applies the hero layout class when requested", () => {
    const wrapper = mountTracked(AgentComposer, { props: { modelValue: "", hero: true } });
    expect(wrapper.find(".agent-composer").classes()).toContain("is-hero");
  });

  it("exposes focusInput so follow-up suggestions can focus the composer", async () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const wrapper = mountTracked(AgentComposer, {
      attachTo: host,
      props: { modelValue: "Suggested question?" },
    });
    const exposed = wrapper.vm as unknown as { focusInput: () => void };
    exposed.focusInput();
    await nextTick();
    expect(document.activeElement).toBe(wrapper.find("textarea").element);
  });
});

describe("AgentHistoryPanel", () => {
  const conversations: AgentConversationSummary[] = [
    {
      id: "c1",
      title: "Figure 2 discussion",
      preview: "The plot shows an ablation study",
      messageCount: 4,
      updatedAt: "2026-12-26T12:00:00.000Z",
    },
    {
      id: "c2",
      preview: "Cited method overview",
      messageCount: 2,
    },
  ];

  it("lists conversations, marks active and emits selection and new events", async () => {
    const wrapper = mountTracked(AgentHistoryPanel, {
      props: { conversations, activeConversationId: "c1", locale: "en-US" },
    });
    const items = wrapper.findAll(".agent-history__item");
    expect(items).toHaveLength(2);
    expect(items[0].classes()).toContain("is-active");
    expect(items[0].attributes("aria-current")).toBe("page");
    expect(items[0].text()).toContain("Figure 2 discussion");
    expect(items[0].text()).toContain("4 messages");
    expect(items[0].find("time").attributes("datetime")).toBe("2026-12-26T12:00:00.000Z");
    expect(items[1].text()).toContain("Untitled conversation");

    await items[1].trigger("click");
    expect(wrapper.emitted("select")?.[0]).toEqual(["c2"]);
    await wrapper.find(".agent-history__new").trigger("click");
    expect(wrapper.emitted("new")).toHaveLength(1);
  });

  it("search filters locally, emits search events and clears", async () => {
    const wrapper = mountTracked(AgentHistoryPanel, { props: { conversations } });
    const input = wrapper.find("input[type='search']");
    await input.setValue("cited");
    expect(wrapper.emitted("update:searchQuery")?.[0]).toEqual(["cited"]);
    expect(wrapper.emitted("search")?.[0]).toEqual(["cited"]);
    expect(wrapper.findAll(".agent-history__item")).toHaveLength(1);
    expect(wrapper.find(".agent-history__item").text()).toContain("Cited method overview");

    await input.setValue("nothing matches");
    expect(wrapper.find(".agent-history__status").text()).toBe("No matching conversations");

    await wrapper.find(".agent-history__clear").trigger("click");
    expect(wrapper.emitted("search")?.at(-1)).toEqual([""]);
    expect(wrapper.findAll(".agent-history__item")).toHaveLength(2);
    expect(wrapper.find(".agent-history__clear").exists()).toBe(false);
  });

  it("supports external search state, loading and empty states", async () => {
    const wrapper = mountTracked(AgentHistoryPanel, {
      props: { conversations, loading: true, searchQuery: "figure", filterLocally: false },
    });
    expect(wrapper.find<HTMLInputElement>("input[type='search']").element.value).toBe("figure");
    expect(wrapper.find(".agent-history__status").text()).toBe("Loading conversations…");

    await wrapper.setProps({ loading: false });
    expect(wrapper.findAll(".agent-history__item")).toHaveLength(2);

    await wrapper.setProps({ conversations: [], searchQuery: "" });
    expect(wrapper.find(".agent-history__status").text()).toBe("No conversations yet");
    await wrapper.setProps({ searchQuery: "none" });
    expect(wrapper.find(".agent-history__status").text()).toBe("No matching conversations");
  });

  it("renames conversations inline and keeps virtual search hits read-only", async () => {
    const wrapper = mountTracked(AgentHistoryPanel, {
      props: {
        conversations: [
          ...conversations,
          { id: "hit:c1:m1", title: "Search hit", preview: "snippet" },
        ],
      },
    });
    const rows = wrapper.findAll(".agent-history__row");
    expect(rows[2].find(".agent-history__rename-trigger").exists()).toBe(false);

    await rows[0].find(".agent-history__rename-trigger").trigger("click");
    const input = wrapper.find(".agent-history__rename-input");
    expect(input.exists()).toBe(true);
    await input.setValue("Renamed title");
    await input.trigger("keydown.enter");
    expect(wrapper.emitted("rename")?.[0]).toEqual(["c1", "Renamed title"]);
    expect(wrapper.find(".agent-history__rename-input").exists()).toBe(false);

    await rows[1].find(".agent-history__rename-trigger").trigger("click");
    const cancelInput = wrapper.find(".agent-history__rename-input");
    await cancelInput.setValue("Discarded");
    await cancelInput.trigger("keydown", { key: "Escape" });
    expect(wrapper.emitted("rename")).toHaveLength(1);
    expect(wrapper.find(".agent-history__rename-input").exists()).toBe(false);
  });

  it("emits delete for real conversations but not virtual search hits", async () => {
    const wrapper = mountTracked(AgentHistoryPanel, {
      props: {
        conversations: [
          ...conversations,
          { id: "hit:c1:m1", title: "Search hit", preview: "snippet" },
        ],
      },
    });
    const rows = wrapper.findAll(".agent-history__row");
    expect(rows[2].find(".agent-history__delete-trigger").exists()).toBe(false);
    expect(rows[0].find(".agent-history__delete-trigger").attributes("aria-label"))
      .toBe("Delete conversation");

    await rows[0].find(".agent-history__delete-trigger").trigger("click");
    expect(wrapper.emitted("delete")?.[0]).toEqual(["c1"]);
    expect(wrapper.emitted("select")).toBeUndefined();
  });
});

describe("AgentSidebar", () => {
  it("renders slots, width, resizer ARIA and collapses", async () => {
    const wrapper = mountTracked(AgentSidebar, {
      props: { width: 420, minWidth: 300, maxWidth: 640 },
      slots: {
        header: '<div class="sidebar-header">Header</div>',
        default: '<div class="sidebar-body">Body</div>',
        footer: '<div class="sidebar-footer">Footer</div>',
      },
    });
    expect(wrapper.attributes("style")).toContain("width: 420px");
    expect(wrapper.attributes("aria-label")).toBe("Agent");
    expect(wrapper.find(".sidebar-header").text()).toBe("Header");
    expect(wrapper.find(".sidebar-body").text()).toBe("Body");
    expect(wrapper.find(".sidebar-footer").text()).toBe("Footer");
    const resizer = wrapper.find(".agent-sidebar__resizer");
    expect(resizer.attributes("role")).toBe("separator");
    expect(resizer.attributes("aria-orientation")).toBe("vertical");
    expect(resizer.attributes("aria-valuemin")).toBe("300");
    expect(resizer.attributes("aria-valuemax")).toBe("640");
    expect(resizer.attributes("aria-valuenow")).toBe("420");

    await wrapper.find(".agent-sidebar__collapse").trigger("click");
    expect(wrapper.emitted("update:collapsed")?.[0]).toEqual([true]);
    expect(wrapper.emitted("toggle-collapse")?.[0]).toEqual([true]);
  });

  it("renders a collapsed rail that expands again", async () => {
    const wrapper = mountTracked(AgentSidebar, { props: { collapsed: true } });
    expect(wrapper.classes()).toContain("is-collapsed");
    expect(wrapper.find(".agent-sidebar__resizer").exists()).toBe(false);
    const button = wrapper.find(".agent-sidebar__rail-button");
    expect(button.attributes("aria-label")).toBe("Expand agent panel");
    await button.trigger("click");
    expect(wrapper.emitted("update:collapsed")?.[0]).toEqual([false]);
    expect(wrapper.emitted("toggle-collapse")?.[0]).toEqual([false]);
  });

  it("clamps widths, supports overlay/side classes and hides resizer when disabled", async () => {
    const wrapper = mountTracked(AgentSidebar, {
      props: { width: 900, minWidth: 300, maxWidth: 640, overlay: true, side: "left" },
    });
    expect(wrapper.classes()).toContain("is-overlay");
    expect(wrapper.classes()).toContain("is-left");
    expect(wrapper.attributes("style")).toContain("width: 640px");
    await wrapper.setProps({ width: 100 });
    expect(wrapper.attributes("style")).toContain("width: 300px");
    await wrapper.setProps({ resizable: false });
    expect(wrapper.find(".agent-sidebar__resizer").exists()).toBe(false);
  });

  it("resizes with keyboard and emits width updates", async () => {
    const wrapper = mountTracked(AgentSidebar, {
      props: { width: 380, minWidth: 300, maxWidth: 640, side: "right", step: 16 },
    });
    const resizer = wrapper.find(".agent-sidebar__resizer");
    await resizer.trigger("keydown", { key: "ArrowLeft" });
    expect(wrapper.emitted("update:width")?.[0]).toEqual([396]);
    expect(wrapper.emitted("width-change")?.[0]).toEqual([396]);
    expect(wrapper.attributes("style")).toContain("width: 396px");
    await resizer.trigger("keydown", { key: "Home" });
    expect(wrapper.attributes("style")).toContain("width: 300px");
    await resizer.trigger("keydown", { key: "End" });
    expect(wrapper.attributes("style")).toContain("width: 640px");
  });

  it("resizes by pointer drag and stops listening after pointerup", async () => {
    const wrapper = mountTracked(AgentSidebar, {
      props: { width: 380, minWidth: 300, maxWidth: 640, side: "right" },
    });
    const resizer = wrapper.find(".agent-sidebar__resizer").element;
    resizer.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, cancelable: true, clientX: 500, button: 0 }));
    await nextTick();
    expect(wrapper.classes()).toContain("is-resizing");
    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 450 }));
    await nextTick();
    expect(wrapper.emitted("width-change")?.[0]).toEqual([430]);
    expect(wrapper.attributes("style")).toContain("width: 430px");

    window.dispatchEvent(new MouseEvent("pointerup", { clientX: 450 }));
    await nextTick();
    expect(wrapper.classes()).not.toContain("is-resizing");
    const count = wrapper.emitted("width-change")?.length ?? 0;
    window.dispatchEvent(new MouseEvent("pointermove", { clientX: 100 }));
    await nextTick();
    expect(wrapper.emitted("width-change")?.length ?? 0).toBe(count);
  });
});
