import { afterEach, describe, expect, it, vi } from "vitest";
import { setAppLocale, translate as t } from "../../../src/i18n";
import {
  appScroller,
  copyTextToClipboard,
  isMacPlatform,
  paperAnchorTop,
  restorePaperAnchor,
} from "../../../src/domain/dom";
import { errorMessage } from "../../../src/domain/errors";
import { computeFit } from "../../../src/domain/fit";
import { compactUrl, iconSvg, resolveResourceIcon } from "../../../src/domain/icons";
import { insightPoints } from "../../../src/domain/insights";
import { APP_CHANGELOG, changelogText } from "../../../src/domain/changelog";
import { buildAiPrompt } from "../../../src/domain/prompt";
import { providerOption, providerOptions, switchProviderDefaults } from "../../../src/domain/providers";
import { readStorage, removeStorage, writeStorage } from "../../../src/domain/storage";
import { makePaper, makeRecommendationInfo } from "../helpers";

afterEach(() => {
  setAppLocale("zh-CN");
});

describe("errorMessage", () => {
  it("returns messages from Error instances, strings and message-like objects", () => {
    expect(errorMessage(new Error("boom"))).toBe("boom");
    expect(errorMessage("ipc failed")).toBe("ipc failed");
    expect(errorMessage({ message: "nested" })).toBe("nested");
  });

  it("uses the fallback for empty or nullish errors", () => {
    expect(errorMessage(null, "fallback")).toBe("fallback");
    expect(errorMessage(undefined, "fallback")).toBe("fallback");
    expect(errorMessage("", "fallback")).toBe("fallback");
    expect(errorMessage(new Error("  "), "fallback")).toBe("Error:   ");
    expect(errorMessage("   ", "fallback")).toBe("   ");
  });

  it("stringifies primitive errors", () => {
    expect(errorMessage(0, "fallback")).toBe("0");
    expect(errorMessage(false, "fallback")).toBe("false");
    expect(errorMessage(42)).toBe("42");
  });
});

describe("storage helpers", () => {
  it("reads, writes and removes values", () => {
    writeStorage("test.key", "value");
    expect(readStorage("test.key")).toBe("value");
    writeStorage("test.key", "next");
    expect(readStorage("test.key")).toBe("next");
    removeStorage("test.key");
    expect(readStorage("test.key")).toBeNull();
  });

  it("swallows storage access failures", () => {
    const getItem = vi.spyOn(window.localStorage, "getItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    const setItem = vi.spyOn(window.localStorage, "setItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    const removeItem = vi.spyOn(window.localStorage, "removeItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    expect(readStorage("x")).toBeNull();
    expect(() => writeStorage("x", "y")).not.toThrow();
    expect(() => removeStorage("x")).not.toThrow();
    getItem.mockRestore();
    setItem.mockRestore();
    removeItem.mockRestore();
  });
});

describe("copyTextToClipboard", () => {
  it("uses the Clipboard API when available", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText },
    });

    await expect(copyTextToClipboard("https://example.org/paper.pdf")).resolves.toBe(true);
    expect(writeText).toHaveBeenCalledWith("https://example.org/paper.pdf");
  });

  it("falls back to execCommand and removes the temporary textarea", async () => {
    const writeText = vi.fn().mockRejectedValue(new Error("denied"));
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText },
    });
    const execCommand = vi.fn().mockReturnValue(true);
    Object.defineProperty(document, "execCommand", {
      configurable: true,
      value: execCommand,
    });

    await expect(copyTextToClipboard("https://example.org/fallback.pdf")).resolves.toBe(true);
    expect(execCommand).toHaveBeenCalledWith("copy");
    expect(document.querySelector("textarea")).toBeNull();
  });

  it("reports failure when both clipboard paths fail", async () => {
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: undefined,
    });
    Object.defineProperty(document, "execCommand", {
      configurable: true,
      value: vi.fn().mockReturnValue(false),
    });

    await expect(copyTextToClipboard("https://example.org/fail.pdf")).resolves.toBe(false);
  });
});

describe("providers", () => {
  it("lists the three provider types with localized labels and defaults", () => {
    const options = providerOptions();
    expect(options.map((option) => option.value)).toEqual(["openai-compatible", "anthropic", "gemini"]);
    expect(options.map((option) => option.baseUrl)).toEqual([
      "https://api.openai.com/v1",
      "https://api.anthropic.com",
      "https://generativelanguage.googleapis.com",
    ]);
    expect(options[0].label).toBe(t("providers.openaiCompatible"));
    expect(options[1].modelHint).toBe(t("providers.modelHintAnthropic"));
  });

  it("looks up known types and falls back to the first provider", () => {
    expect(providerOption("gemini").value).toBe("gemini");
    expect(providerOption("unknown").value).toBe("openai-compatible");
  });

  it("replaces empty or known default base URLs when switching provider types", () => {
    expect(switchProviderDefaults("openai-compatible", "anthropic", "", "")).toEqual({
      baseUrl: "https://api.anthropic.com",
      model: "",
    });
    expect(switchProviderDefaults(
      "openai-compatible",
      "gemini",
      "https://api.openai.com/v1",
      "gpt-4o-mini",
    )).toEqual({
      baseUrl: "https://generativelanguage.googleapis.com",
      model: "",
    });
  });

  it("keeps custom base URLs and existing models when the type is unchanged", () => {
    expect(switchProviderDefaults(
      "anthropic",
      "gemini",
      "https://proxy.example/v1",
      "claude",
    )).toEqual({
      baseUrl: "https://proxy.example/v1",
      model: "",
    });
    expect(switchProviderDefaults(
      "openai-compatible",
      "openai-compatible",
      "https://proxy.example/v1",
      "deepseek-chat",
    )).toEqual({
      baseUrl: "https://proxy.example/v1",
      model: "deepseek-chat",
    });
    expect(switchProviderDefaults(
      "gemini",
      "gemini",
      " https://generativelanguage.googleapis.com ",
      "gemini-2.5-flash",
    )).toEqual({
      baseUrl: "https://generativelanguage.googleapis.com",
      model: "gemini-2.5-flash",
    });
  });
});

describe("insightPoints", () => {
  it("splits lines and strips bullets, numbering, parentheses and bold wrappers", () => {
    expect(insightPoints([
      "- first point",
      "* second point",
      "• third",
      "1. numbered",
      "2、enumeration",
      "3) paren",
      "(4) full-width paren",
      "**bold entire line**",
      "  - **bold bullet**  ",
      "",
      "plain text",
    ].join("\n"))).toEqual([
      "first point",
      "second point",
      "third",
      "numbered",
      "enumeration",
      "paren",
      "full-width paren",
      "bold entire line",
      "bold bullet",
      "plain text",
    ]);
  });

  it("does not strip bold markers that wrap only part of a line", () => {
    expect(insightPoints("some **a** and **b**")).toEqual(["some **a** and **b**"]);
  });

  it("handles nullish and empty input", () => {
    expect(insightPoints(null)).toEqual([]);
    expect(insightPoints(undefined)).toEqual([]);
    expect(insightPoints("  \n\n ")).toEqual([]);
  });
});

describe("computeFit", () => {
  const target = makePaper({ id: "p1", title: "Target Paper" });
  const sourcePaper = makePaper({ id: "src", title: "A very long source paper title exceeding thirty chars", shortTitle: "Source Short" });

  function context(scoreOverrides: Record<string, unknown> = {}, hasSignal = true) {
    return {
      recommendation: makeRecommendationInfo({
        hasSignal,
        scores: {
          p1: {
            match: 82,
            tone: "positive",
            signal: true,
            reasons: [],
            dimensions: [],
            ...scoreOverrides,
          },
        },
      }),
      papers: [target, sourcePaper],
      ratingsLabels: {},
    };
  }

  it("returns null when there is no usable signal, rating, score or reason", () => {
    expect(computeFit(target, null, context({}, false))).toBeNull();
    expect(computeFit(target, 4, context())).toBeNull();
    expect(computeFit(makePaper({ id: "missing" }), null, context())).toBeNull();
    expect(computeFit(target, null, context({ signal: false }))).toBeNull();
    expect(computeFit(target, null, context({ tone: "neutral" }))).toBeNull();
    expect(computeFit(target, null, context({ tone: "positive" }))).toBeNull();
  });

  it("uses explicit reasons and falls back to the first reason entry", () => {
    const explicit = computeFit(target, null, context({ reason: "Explicit reason", reasons: ["A", "B", "C"] }));
    expect(explicit?.reason).toBe("A；B");
    expect(explicit?.reasons).toEqual(["A", "B", "C"]);
    expect(explicit).toMatchObject({ tone: "positive", match: 82 });

    const firstReason = computeFit(target, null, context({ reasons: ["First", "Second"] }));
    expect(firstReason?.reason).toBe("First；Second");
  });

  it("builds positive and negative reasons from top-rated source papers", () => {
    const positive = computeFit(target, null, context({
      tone: "positive",
      topPositive: { paperId: "src", rating: 5 },
    }));
    expect(positive?.reason).toBe(t("fit.positiveReason", { name: "Source Short", rating: 5 }));
    expect(positive?.reasons).toEqual([t("fit.positiveReason", { name: "Source Short", rating: 5 })]);

    const negative = computeFit(target, null, context({
      tone: "negative",
      topNegative: { paperId: "src", rating: 1 },
    }));
    expect(negative?.reason).toBe(t("fit.negativeReason", { name: "Source Short", rating: 1 }));
  });

  it("resolves source names from titles and the fallback label", () => {
    const longTitle = "Another source paper with a title longer than thirty characters";
    const fromTitle = computeFit(target, null, context({
      tone: "positive",
      topPositive: { paperId: "unknown", title: longTitle, rating: 4 },
    }));
    expect(fromTitle?.reason).toBe(t("fit.positiveReason", {
      name: `${longTitle.slice(0, 30)}…`,
      rating: 4,
    }));

    const shortSourceTitle = computeFit(target, null, context({
      tone: "positive",
      topPositive: { paperId: "unknown", title: "Short title", rating: 4 },
    }));
    expect(shortSourceTitle?.reason).toBe(t("fit.positiveReason", { name: "Short title", rating: 4 }));

    const fallback = computeFit(target, null, context({
      tone: "positive",
      topPositive: { paperId: "unknown", rating: 3 },
    }));
    expect(fallback?.reason).toBe(t("fit.positiveReason", { name: t("fit.ratedPaper"), rating: 3 }));
  });

  it("filters and caps visible dimensions", () => {
    const dims = [
      { key: "a", label: "A", percent: 5, tone: "low" },
      { key: "b", label: "B", percent: 10, tone: "mid" },
      { key: "c", label: "C", percent: 20, tone: "mid" },
      { key: "d", label: "D", percent: 30, tone: "high" },
      { key: "e", label: "E", percent: 40, tone: "high" },
      { key: "f", label: "F", percent: 50, tone: "high" },
      { key: "g", label: "G", percent: 60, tone: "high" },
      { key: "h", label: "H", percent: 70, tone: "high" },
    ];
    const filtered = computeFit(target, null, context({ reason: "r", dimensions: dims }));
    expect(filtered?.dimensions.map((dim) => dim.key)).toEqual(["b", "c", "d", "e", "f", "g"]);

    const lowDims = ["a", "b", "c", "d"].map((key, index) => ({
      key,
      label: key,
      percent: 5 + index,
      tone: "low",
    }));
    const lowOnly = computeFit(target, null, context({
      reason: "r",
      dimensions: lowDims,
    }));
    expect(lowOnly?.dimensions.map((dim) => dim.key)).toEqual(["a", "b", "c"]);
  });
});

describe("buildAiPrompt", () => {
  it("builds a detailed reading prompt for enriched papers", () => {
    const prompt = buildAiPrompt(makePaper({
      title: "Genome Paper",
      journal: "Genome Biology",
      published: "2026-02-01",
      doi: "10.1000/g",
      method: "Assemble reads",
      contribution: "New assembler",
      dataCode: "GEO:GSE9",
      tags: ["assembly", "long-read"],
      abstract: "An abstract",
    }));
    expect(prompt).toContain("Genome Paper");
    expect(prompt).toContain("Genome Biology");
    expect(prompt).toContain("2026-02-01");
    expect(prompt).toContain("10.1000/g");
    expect(prompt).toContain("Assemble reads");
    expect(prompt).toContain("New assembler");
    expect(prompt).toContain("GEO:GSE9");
    expect(prompt).toContain("assembly、long-read");
    expect(prompt).not.toContain("An abstract");
  });

  it("uses abstract (or method) content for pool-only papers", () => {
    const withAbstract = buildAiPrompt(makePaper({ poolOnly: true, abstract: "Pool abstract", method: "fallback" }));
    expect(withAbstract).toContain("Pool abstract");
    expect(withAbstract).not.toContain("New assembler");

    const fallbackMethod = buildAiPrompt(makePaper({ poolOnly: true, abstract: "", method: "Pool method" }));
    expect(fallbackMethod).toContain("Pool method");
  });
});

describe("changelog", () => {
  it("exposes release entries and selects localized text", () => {
    expect(APP_CHANGELOG.length).toBeGreaterThan(0);
    const first = APP_CHANGELOG[0];
    expect(first.version).toBeTruthy();
    expect(first.date).toBeTruthy();

    setAppLocale("zh-CN");
    expect(changelogText(first.title)).toBe(first.title["zh-CN"]);
    setAppLocale("en-US");
    expect(changelogText(first.title)).toBe(first.title["en-US"]);
  });
});

describe("icon helpers", () => {
  it("compacts URLs to host and decoded path", () => {
    expect(compactUrl("https://www.GitHub.com/org/repo/")).toBe("github.com/org/repo");
    expect(compactUrl("https://example.org/a%20b")).toBe("example.org/a b");
    expect(compactUrl("https://example.org/")).toBe("example.org");
  });

  it("truncates long URLs and leaves invalid values intact", () => {
    const long = `https://example.org/${"a".repeat(80)}`;
    const compact = compactUrl(long);
    expect(compact).toHaveLength(56);
    expect(compact.endsWith("…")).toBe(true);
    const rawLong = "x".repeat(70);
    expect(compactUrl(rawLong)).toBe(`${"x".repeat(55)}…`);
    expect(compactUrl("not a url")).toBe("not a url");
  });

  it("resolves brand hosts, DOI prefixes and keyword/fallback resources", () => {
    const github = resolveResourceIcon({ label: "Repository", url: "https://github.com/org/repo" });
    expect(github).toMatchObject({
      icon: "github",
      color: "github",
      typeLabel: t("resources.types.github"),
      label: "Repository",
      tooltip: `${t("resources.types.github")} · Repository`,
    });

    const bareGithub = resolveResourceIcon({ label: "github", url: "https://github.com/org/repo" });
    expect(bareGithub.label).toBe("github.com/org/repo");
    expect(bareGithub.tooltip).toBe(`${t("resources.types.github")} · github.com/org/repo`);

    const zenodo = resolveResourceIcon({ label: "Data", url: "https://doi.org/10.5281/zenodo.123" });
    expect(zenodo).toMatchObject({ icon: "zenodo", color: "zenodo" });
    expect(zenodo.label).toBe("doi.org/10.5281/zenodo.123");

    const dryad = resolveResourceIcon({ label: "Dryad dataset", url: "https://doi.org/10.5061/dryad.abc" });
    expect(dryad.icon).toBeNull();
    expect(dryad.badge).toBe(t("resources.badges.data"));
    expect(dryad.color).toBe("dryad");

    const dataset = resolveResourceIcon({ label: "Dataset", url: "https://example.org/files" });
    expect(dataset).toMatchObject({ icon: "database", color: "data", typeLabel: t("resources.types.dataset") });

    const supplement = resolveResourceIcon({ label: "Supplementary Table", url: "https://example.org/sup.pdf" });
    expect(supplement.icon).toBeNull();
    expect(supplement.color).toBe("supplement");
    expect(supplement.badge).toBe(t("resources.badges.supplement"));

    const unknown = resolveResourceIcon({ label: "Other", url: "https://example.org/x" });
    expect(unknown).toMatchObject({ icon: "external-link", color: "link", typeLabel: t("resources.types.external") });
    expect(unknown.label).toBe("Other");
  });

  it("falls back to a link badge when the URL is missing or invalid", () => {
    const noHost = resolveResourceIcon({ label: "Some resource", url: "" });
    expect(noHost.icon).toBeNull();
    expect(noHost.badge).toBe(t("resources.badges.link"));
    expect(noHost.color).toBe("link");
    expect(noHost.label).toBe("Some resource");

    const empty = resolveResourceIcon({ label: "  ", url: "not a url" });
    expect(empty.icon).toBeNull();
    expect(empty.label).toBe("not a url");
  });

  it("renders inline SVG markup for an icon", () => {
    const svg = iconSvg("github");
    expect(svg.startsWith("<svg")).toBe(true);
    expect(svg).toContain("</svg>");
    expect(svg).toContain("currentColor");
  });
});

describe("dom helpers", () => {
  it("detects macOS from navigator platform or user agent", () => {
    const originalPlatform = Object.getOwnPropertyDescriptor(navigator, "platform");
    const originalUserAgent = Object.getOwnPropertyDescriptor(navigator, "userAgent");
    const setNavigator = (platform: string, userAgent: string): void => {
      Object.defineProperty(navigator, "platform", { configurable: true, value: platform });
      Object.defineProperty(navigator, "userAgent", { configurable: true, value: userAgent });
    };

    try {
      setNavigator("MacIntel", "Mozilla/5.0");
      expect(isMacPlatform()).toBe(true);
      setNavigator("Linux x86_64", "Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0)");
      expect(isMacPlatform()).toBe(true);
      setNavigator("Linux x86_64", "Mozilla/5.0 (X11; Linux x86_64)");
      expect(isMacPlatform()).toBe(false);
    } finally {
      for (const [name, descriptor] of [["platform", originalPlatform], ["userAgent", originalUserAgent]] as const) {
        if (descriptor) Object.defineProperty(navigator, name, descriptor);
        else Reflect.deleteProperty(navigator, name);
      }
    }
  });

  it("returns #app as the scroller when present and documentElement otherwise", () => {
    expect(appScroller()).toBe(document.documentElement);
    const app = document.createElement("div");
    app.id = "app";
    document.body.appendChild(app);
    expect(appScroller()).toBe(app);
  });

  it("reads and restores relative paper anchors", () => {
    const app = document.createElement("div");
    app.id = "app";
    app.scrollBy = vi.fn();
    const entry = document.createElement("div");
    entry.className = "paper-entry";
    entry.dataset.paperId = "paper-1";
    entry.getBoundingClientRect = () => ({ top: 120 } as DOMRect);
    app.appendChild(entry);
    document.body.appendChild(app);

    expect(paperAnchorTop("paper-1")).toBe(120);
    expect(paperAnchorTop("missing")).toBeNull();
    restorePaperAnchor("paper-1", 100);
    expect(app.scrollBy).toHaveBeenCalledWith({ top: 20, left: 0, behavior: "instant" });

    (app.scrollBy as ReturnType<typeof vi.fn>).mockClear();
    restorePaperAnchor("paper-1", null);
    expect(app.scrollBy).not.toHaveBeenCalled();
  });
});
