import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { mount, type VueWrapper } from "@vue/test-utils";
import { nextTick, type Component } from "vue";
import AgentCompactionCard from "../../src/components/agent/AgentCompactionCard.vue";
import AgentContextMeter from "../../src/components/agent/AgentContextMeter.vue";
import AgentContextPanel from "../../src/components/agent/AgentContextPanel.vue";
import AgentMemoryPanel from "../../src/components/agent/AgentMemoryPanel.vue";
import { i18n } from "../../src/i18n";
import type {
  AgentCompactionCheckpoint,
  AgentContextStatus,
  AgentMemoryRecord,
} from "../../src/types/agentContext";

const originalLocale = i18n.global.locale.value;
const wrappers: VueWrapper[] = [];

function track(wrapper: VueWrapper): VueWrapper {
  wrappers.push(wrapper);
  return wrapper;
}

function memoryFixture(overrides: Partial<AgentMemoryRecord> = {}): AgentMemoryRecord {
  return {
    id: "mem-1",
    scope: "paper",
    scopeId: "paper-1",
    paperId: "paper-1",
    conversationId: "conv-1",
    kind: "fact",
    text: "Transformer attention scales quadratically with sequence length.",
    importance: 0.8,
    confidence: 0.9,
    status: "active",
    sources: [
      {
        id: "source-1",
        sourceType: "paper_page",
        pageNumber: 7,
        quote: "attention scales quadratically",
      },
    ],
    createdAt: "2026-12-31T10:00:00Z",
    updatedAt: "2026-12-31T10:00:00Z",
    ...overrides,
  };
}

function checkpointFixture(overrides: Partial<AgentCompactionCheckpoint> = {}): AgentCompactionCheckpoint {
  return {
    id: "cmp-1",
    summary: "The user examined the attention mechanism and confirmed Figure 2 on page 7.",
    upToIndex: 9,
    coveredMessageIds: ["m1", "m2", "m3", "m4", "m5", "m6", "m7", "m8", "m9", "m10"],
    tokenBefore: 42_000,
    tokenAfter: 8_200,
    model: "gpt-5",
    createdAt: "2026-12-31T10:30:00Z",
    status: "completed",
    ...overrides,
  };
}

function statusFixture(overrides: Partial<AgentContextStatus> = {}): AgentContextStatus {
  return {
    conversationId: "conv-1",
    paperId: "paper-1",
    model: "gpt-5",
    contextWindow: 128_000,
    outputReserveTokens: 8_192,
    inputBudgetTokens: 96_000,
    thresholdTokens: 96_000,
    historyBudgetTokens: 86_400,
    safetyMarginTokens: 9_600,
    estimatedInputTokens: 53_760,
    usageRatio: 0.42,
    compacting: false,
    layers: [
      { kind: "system", tokens: 8_000, rawTokens: 8_000, itemCount: 1 },
      { kind: "paper", tokens: 8_000, rawTokens: 8_000, itemCount: 1 },
      { kind: "pinned-state", tokens: 2_000, rawTokens: 2_000, itemCount: 1 },
      { kind: "memory", tokens: 3_000, rawTokens: 3_000, itemCount: 1 },
      { kind: "recent-history", tokens: 32_760, rawTokens: 40_000, itemCount: 12 },
    ],
    compactionStatus: "completed",
    memoryEnabled: true,
    memoryCount: 2,
    usedMemoryIds: ["mem-1"],
    usedMemories: [memoryFixture()],
    latestCheckpoint: checkpointFixture(),
    ...overrides,
  };
}

function mountWithI18n(component: Component, props: Record<string, unknown>): VueWrapper {
  return track(mount(component, {
    props: props as never,
    global: { plugins: [i18n] },
  }) as VueWrapper);
}

function panelRoot(): HTMLElement {
  const root = document.body.querySelector<HTMLElement>(".agent-context-panel");
  expect(root).toBeTruthy();
  return root!;
}

function buttonWithText(root: ParentNode, text: string): HTMLButtonElement {
  const match = Array.from(root.querySelectorAll<HTMLButtonElement>("button"))
    .find((button) => button.textContent?.includes(text));
  expect(match, `button containing ${text}`).toBeTruthy();
  return match!;
}

beforeEach(() => {
  i18n.global.locale.value = "en-US";
});

afterEach(() => {
  while (wrappers.length > 0) wrappers.pop()?.unmount();
  i18n.global.locale.value = originalLocale;
});

describe("AgentContextMeter", () => {
  it("renders compact usage, token counts and an accessible dialog trigger", async () => {
    const wrapper = mountWithI18n(AgentContextMeter, { status: statusFixture() });

    expect(wrapper.text()).toContain("42%");
    expect(wrapper.text()).toContain("53.8K/128K");

    const button = wrapper.get("button.agent-context-meter");
    expect(button.attributes("type")).toBe("button");
    expect(button.attributes("aria-haspopup")).toBe("dialog");
    expect(button.attributes("aria-label")).toContain("42%");
    expect(button.attributes("aria-label")).toContain("53,760");
    expect(button.attributes("aria-label")).toContain("128,000");

    await button.trigger("click");
    expect(wrapper.emitted("open")).toHaveLength(1);
  });

  it("shows compressing state and suppresses interaction while disabled", async () => {
    const wrapper = mountWithI18n(AgentContextMeter, {
      status: statusFixture({ compressing: true }),
    });

    await wrapper.setProps({ status: statusFixture({ compacting: true }) });
    expect(wrapper.text()).toContain("Compacting");
    expect(wrapper.find(".agent-context-meter__spinner").exists()).toBe(true);
    expect(wrapper.get("button").attributes("aria-busy")).toBe("true");
    expect(wrapper.get("button").attributes("aria-label")).toContain("Context is compacting");

    await wrapper.setProps({ disabled: true });
    await wrapper.get("button").trigger("click");
    expect(wrapper.emitted("open")).toBeUndefined();
  });

  it("reads compatibility aliases when canonical fields are absent", () => {
    const wrapper = mountWithI18n(AgentContextMeter, {
      status: {
        windowTokens: 32_000,
        used_tokens: 16_000,
        layerTokens: [
          { key: "history", tokenCount: 10_000 },
          { key: "memory", estimatedTokens: 6_000 },
        ],
      },
    });

    expect(wrapper.text()).toContain("50%");
    expect(wrapper.text()).toContain("16K/32K");
    expect(wrapper.get("button").attributes("aria-label")).toContain("50%");
  });
});

describe("AgentCompactionCard", () => {
  it("starts collapsed and expands with summary, metadata and preservation note", async () => {
    const checkpoint = checkpointFixture();
    const wrapper = mountWithI18n(AgentCompactionCard, { checkpoint });
    const toggle = wrapper.get("button.agent-compaction-card__toggle");

    expect(toggle.attributes("type")).toBe("button");
    expect(toggle.attributes("aria-expanded")).toBe("false");
    expect(toggle.attributes("aria-controls")).toBeTruthy();
    expect(toggle.attributes("aria-label")).toContain("Expand compaction summary");
    expect(wrapper.text()).toContain("Earlier context compacted");
    expect(wrapper.text()).toContain("10 messages");
    expect(wrapper.text()).not.toContain(checkpoint.summary);
    expect(wrapper.find(".agent-compaction-card__body").exists()).toBe(false);

    await toggle.trigger("click");

    expect(toggle.attributes("aria-expanded")).toBe("true");
    expect(toggle.attributes("aria-label")).toContain("Collapse compaction summary");
    expect(wrapper.emitted("toggle")?.[0]).toEqual([true]);
    expect(wrapper.emitted("update:open")?.[0]).toEqual([true]);
    expect(wrapper.text()).toContain(checkpoint.summary);
    expect(wrapper.text()).toContain("Before 42K");
    expect(wrapper.text()).toContain("After 8.2K");
    expect(wrapper.text()).toContain("Saved 33.8K tokens");
    expect(wrapper.text()).toContain("Model gpt-5");
    expect(wrapper.text()).toContain("2026");
    expect(wrapper.text()).toContain("Original messages remain fully preserved and viewable.");

    await toggle.trigger("click");
    expect(toggle.attributes("aria-expanded")).toBe("false");
    expect(wrapper.emitted("toggle")?.[1]).toEqual([false]);
  });

  it("honors controlled open state and compatibility fields", async () => {
    const checkpoint: AgentCompactionCheckpoint = {
      id: "cmp-compat",
      summary: "Compatibility checkpoint",
      up_to_index: 2,
      token_before: 1_200,
      token_after: 400,
    };
    const wrapper = mountWithI18n(AgentCompactionCard, { checkpoint, open: true });

    expect(wrapper.get("button").attributes("aria-expanded")).toBe("true");
    expect(wrapper.text()).toContain("3 messages");
    expect(wrapper.text()).toContain("Before 1.2K");
    expect(wrapper.text()).toContain("After 400");

    await wrapper.get("button").trigger("click");
    expect(wrapper.emitted("update:open")?.[0]).toEqual([false]);
    expect(wrapper.find(".agent-compaction-card__body").exists()).toBe(true);
  });
});

describe("AgentMemoryPanel", () => {
  it("does not render when memory is disabled", () => {
    const wrapper = mountWithI18n(AgentMemoryPanel, {
      enabled: false,
      memories: [memoryFixture()],
    });

    expect(wrapper.find(".agent-memory-panel").exists()).toBe(false);
    expect(wrapper.text()).toBe("");
  });

  it("renders stable empty and paper-scoped states", () => {
    const wrapper = mountWithI18n(AgentMemoryPanel, {
      enabled: true,
      paperId: "paper-1",
    });

    expect(wrapper.text()).toContain("Memory");
    expect(wrapper.text()).toContain("0 memories");
    expect(wrapper.text()).toContain("Paper paper-1");
    expect(wrapper.text()).toContain("No long-term memories yet");
    expect(wrapper.find(".agent-memory-panel__delete").exists()).toBe(false);
  });

  it("renders records with used badges and emits the selected memory for deletion", async () => {
    const memory = memoryFixture();
    const wrapper = mountWithI18n(AgentMemoryPanel, {
      enabled: true,
      memories: [memory],
      usedMemoryIds: [memory.id],
      paperId: "paper-1",
      scope: "paper",
    });

    expect(wrapper.text()).toContain(memory.text);
    expect(wrapper.text()).toContain("Current paper");
    expect(wrapper.text()).toContain("Fact");
    expect(wrapper.text()).toContain("Used this turn");
    expect(wrapper.text()).toContain("1 sources");

    const deleteButton = wrapper.get("button.agent-memory-panel__delete");
    expect(deleteButton.attributes("aria-label")).toContain("Delete memory:");
    expect(deleteButton.attributes("aria-label")).toContain("Transformer attention");

    await deleteButton.trigger("click");
    expect(wrapper.emitted("delete")?.[0]).toEqual([memory]);
  });

  it("submits paper-scoped search queries and updates scope through the shared select", async () => {
    const wrapper = mountWithI18n(AgentMemoryPanel, {
      enabled: true,
      paperId: "paper-1",
      conversationId: "conv-1",
      scope: "paper",
    });

    const input = wrapper.get("input[type='search']");
    expect(input.attributes("aria-label")).toBe("Search memories");
    await input.setValue("quadratic attention");
    expect(wrapper.emitted("update:query")?.at(-1)).toEqual(["quadratic attention"]);

    await wrapper.get("form.agent-memory-panel__search").trigger("submit");
    expect(wrapper.emitted("search")?.at(-1)?.[0]).toEqual({
      query: "quadratic attention",
      scopes: ["paper"],
      includeInactive: false,
      limit: 50,
      paperId: "paper-1",
      conversationId: "conv-1",
    });

    await wrapper.get(".agent-memory-panel__scope .app-select__trigger").trigger("click");
    await nextTick();
    const userOption = Array.from(document.body.querySelectorAll<HTMLButtonElement>(".app-select-option"))
      .find((option) => option.textContent?.includes("User preferences"));
    expect(userOption).toBeTruthy();
    userOption!.click();
    await nextTick();

    expect(wrapper.emitted("update:scope")?.at(-1)).toEqual(["user"]);
    expect(wrapper.emitted("search")?.at(-1)?.[0]).toMatchObject({
      query: "quadratic attention",
      scopes: ["user"],
      paperId: "paper-1",
      conversationId: "conv-1",
    });
  });

  it("shows search errors with a retry action", async () => {
    const wrapper = mountWithI18n(AgentMemoryPanel, {
      enabled: true,
      error: "storage unavailable",
    });

    expect(wrapper.get("[role='alert']").text()).toContain("storage unavailable");
    await wrapper.get("button.agent-memory-panel__retry").trigger("click");
    expect(wrapper.emitted("search")).toHaveLength(1);
  });

  it("uses the server total, disables duplicate actions and emits reset", async () => {
    const memory = memoryFixture();
    const wrapper = mountWithI18n(AgentMemoryPanel, {
      enabled: true,
      memories: [memory],
      total: 12,
      deletingIds: [memory.id],
      resetting: true,
    });

    expect(wrapper.text()).toContain("12 memories");
    expect(wrapper.get("button.agent-memory-panel__delete").attributes("disabled")).toBeDefined();
    const clear = wrapper.get("button.agent-memory-panel__clear");
    expect(clear.attributes("disabled")).toBeDefined();
    expect(clear.text()).toContain("Clearing…");
  });

  it("emits reset only when clearing is available", async () => {
    const memory = memoryFixture();
    const wrapper = mountWithI18n(AgentMemoryPanel, {
      enabled: true,
      memories: [memory],
      total: 1,
    });

    await wrapper.get("button.agent-memory-panel__clear").trigger("click");
    expect(wrapper.emitted("reset")).toHaveLength(1);
  });
});

describe("AgentContextPanel", () => {
  it("renders context census, checkpoint, memory summary and emits all actions", async () => {
    const status = statusFixture();
    const memory = memoryFixture();
    const wrapper = mountWithI18n(AgentContextPanel, {
      open: true,
      status,
      memories: [memory],
      paperId: "paper-1",
      conversationId: "conv-1",
    });
    await nextTick();

    const root = panelRoot();
    expect(root.getAttribute("role")).toBe("dialog");
    expect(root.getAttribute("aria-modal")).toBe("true");
    expect(root.textContent).toContain("Context & memory");
    expect(root.textContent).toContain("42%");
    expect(root.textContent).toContain("53.8K / 128K");
    expect(root.textContent).toContain("Output reservation");
    expect(root.textContent).toContain("Input budget");
    expect(root.textContent).toContain("96K");
    expect(root.textContent).toContain("Complete");
    expect(root.textContent).toContain("System rules");
    expect(root.textContent).toContain("32.8K");
    expect(root.textContent).toContain("Latest checkpoint");
    expect(root.textContent).toContain("10 messages");
    expect(root.textContent).toContain(status.latestCheckpoint!.summary);
    expect(root.textContent).toContain(memory.text);
    expect(root.querySelector("[role='progressbar']")?.getAttribute("aria-valuenow")).toBe("42");

    const compactButton = buttonWithText(root, "Compact now");
    expect(compactButton.disabled).toBe(false);
    compactButton.click();
    await nextTick();
    expect(wrapper.emitted("compact")?.[0]).toEqual(["manual"]);

    const searchInput = root.querySelector<HTMLInputElement>(".agent-memory-panel__input");
    expect(searchInput).toBeTruthy();
    searchInput!.value = "attention";
    searchInput!.dispatchEvent(new Event("input", { bubbles: true }));
    await nextTick();
    const searchForm = root.querySelector<HTMLFormElement>(".agent-memory-panel__search");
    expect(searchForm).toBeTruthy();
    searchForm!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    await nextTick();
    expect(wrapper.emitted("search-memory")?.at(-1)?.[0]).toMatchObject({
      query: "attention",
      paperId: "paper-1",
      conversationId: "conv-1",
    });

    const deleteButton = root.querySelector<HTMLButtonElement>(".agent-memory-panel__delete");
    expect(deleteButton).toBeTruthy();
    deleteButton!.click();
    await nextTick();
    expect(wrapper.emitted("delete-memory")?.[0]).toEqual([memory]);

    const closeButton = root.querySelector<HTMLButtonElement>(".app-modal-close");
    expect(closeButton?.getAttribute("aria-label")).toBe("Close");
    closeButton!.click();
    await nextTick();
    expect(wrapper.emitted("close")).toHaveLength(1);
  });

  it("shows loading status and disables manual compaction", async () => {
    mountWithI18n(AgentContextPanel, { open: true, loading: true });
    await nextTick();

    const root = panelRoot();
    expect(root.textContent).toContain("Loading context status…");
    expect(buttonWithText(root, "Compact now").disabled).toBe(true);
  });

  it("merges used memory records and IDs without duplicating entries", async () => {
    const memory = memoryFixture({ id: "mem-1", text: "Recorded memory." });
    mountWithI18n(AgentContextPanel, {
      open: true,
      status: statusFixture({
        usedMemories: [memory],
        usedMemoryIds: ["mem-1", "mem-2"],
      }),
      usedMemories: [memory],
      usedMemoryIds: ["mem-1", "mem-2"],
    });
    await nextTick();

    const rows = Array.from(
      panelRoot().querySelectorAll<HTMLElement>(".agent-context-panel__used-memory"),
    );
    expect(rows).toHaveLength(2);
    expect(rows.map((row) => row.textContent)).toEqual([
      expect.stringContaining("Recorded memory."),
      expect.stringContaining("mem-2"),
    ]);
  });

  it("shows empty, error and compressing states cleanly", async () => {
    const emptyWrapper = mountWithI18n(AgentContextPanel, { open: true });
    await nextTick();
    expect(panelRoot().textContent).toContain("No context data");
    expect(buttonWithText(panelRoot(), "Compact now").disabled).toBe(true);
    emptyWrapper.unmount();

    const errorWrapper = mountWithI18n(AgentContextPanel, {
      open: true,
      error: "local store offline",
    });
    await nextTick();
    expect(panelRoot().querySelector("[role='alert']")?.textContent).toContain("local store offline");
    expect(buttonWithText(panelRoot(), "Compact now").disabled).toBe(true);
    errorWrapper.unmount();

    const compressingWrapper = mountWithI18n(AgentContextPanel, {
      open: true,
      status: statusFixture({ compacting: true }),
    });
    await nextTick();
    expect(panelRoot().textContent).toContain("Compacting…");
    expect(buttonWithText(panelRoot(), "Compacting…").disabled).toBe(true);
    compressingWrapper.unmount();
  });

  it("shows compaction notices and retries failed status loads", async () => {
    const wrapper = mountWithI18n(AgentContextPanel, {
      open: true,
      error: "local store offline",
      compactNotice: "No older messages are eligible.",
      conversationId: "conv-1",
      status: statusFixture(),
    });
    await nextTick();

    expect(panelRoot().querySelector(".agent-context-panel__notice")?.textContent)
      .toContain("No older messages are eligible.");
    await panelRoot().querySelector<HTMLButtonElement>(".agent-context-panel__retry")!.click();
    await nextTick();
    expect(wrapper.emitted("retry-status")).toHaveLength(1);
  });

  it("hides memory management when memory is disabled", async () => {
    mountWithI18n(AgentContextPanel, {
      open: true,
      status: statusFixture({ memoryEnabled: false }),
      memories: [memoryFixture()],
    });
    await nextTick();

    const root = panelRoot();
    expect(root.textContent).toContain("Memory is off.");
    expect(root.querySelector(".agent-memory-panel")).toBeNull();
    expect(root.querySelector(".agent-memory-panel__search")).toBeNull();
  });
});

describe("agent-context stylesheet", () => {
  it("uses DailyPaper semantic tokens, responsive rules, focus and reduced-motion handling", () => {
    const css = readFileSync(
      resolve(process.cwd(), "src/styles/agent-context.css"),
      "utf8",
    );

    expect(css).toContain("var(--paper)");
    expect(css).toContain("var(--line)");
    expect(css).toContain("var(--blue)");
    expect(css).toContain(":focus-visible");
    expect(css).toContain("@media (max-width: 560px)");
    expect(css).toContain("@media (prefers-reduced-motion: reduce)");
    expect(css).not.toMatch(/#[0-9a-f]{3,8}\b/i);
    expect(css).not.toMatch(/deepseek/i);
  });
});
