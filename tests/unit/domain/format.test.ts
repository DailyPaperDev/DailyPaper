import { describe, expect, it } from "vitest";
import {
  formatBytes,
  formatDataDir,
  highlightText,
  parseQuery,
  shortTitleOf,
  sourceLabel,
} from "../../../src/domain/format";
import { makePaper } from "../helpers";

describe("formatDataDir", () => {
  it.each([
    ["\\\\?\\D:\\DailyPaper", "D:\\DailyPaper"],
    ["\\\\?\\c:\\", "c:\\"],
    ["\\\\?\\UNC\\server\\文献 库", "\\\\server\\文献 库"],
  ])("formats %s for display", (raw, expected) => {
    expect(formatDataDir(raw)).toBe(expected);
  });

  it.each(["/var/lib/papers", "D:\\papers", "\\\\server\\share", "\\\\?\\Volume{abc}\\", "\\\\?\\UNC\\host"])(
    "preserves ordinary paths and unsupported namespaces (%s)", (path) => {
      expect(formatDataDir(path)).toBe(path);
    },
  );
});

describe("parseQuery", () => {
  it("splits whitespace tokens and keeps quoted phrases", () => {
    expect(parseQuery('alpha "beta gamma" “中文 短语” delta')).toEqual([
      "alpha",
      "beta gamma",
      "中文 短语",
      "delta",
    ]);
  });

  it("returns an empty list for empty or whitespace-only input", () => {
    expect(parseQuery("")).toEqual([]);
    expect(parseQuery("   \t ")).toEqual([]);
    expect(parseQuery(null as unknown as string)).toEqual([]);
  });

  it("ignores whitespace-only quotes and trims tokens", () => {
    expect(parseQuery('"  "  "   "  a ')).toEqual(["a"]);
    expect(parseQuery("  spaced   \"quoted value\" ")).toEqual(["spaced", "quoted value"]);
  });
});

describe("highlightText", () => {
  it("escapes html when there are no tokens", () => {
    expect(highlightText(`<img src="x" onerror='y'>&`, [])).toBe(
      "&lt;img src=&quot;x&quot; onerror=&#39;y&#39;&gt;&amp;",
    );
  });

  it("wraps matches in mark tags case-insensitively and escapes the rest", () => {
    expect(highlightText("Genome & genome", ["GENOME"])).toBe(
      "<mark>Genome</mark> &amp; <mark>genome</mark>",
    );
  });

  it("prefers the longest overlapping token and deduplicates trimmed tokens", () => {
    expect(highlightText("genome sequencing", ["genome", "genome sequencing", " genome "])).toBe(
      "<mark>genome sequencing</mark>",
    );
  });

  it("escapes matched content and handles regex metacharacters in tokens", () => {
    expect(highlightText("a+b <script>", ["a+b", "<script>"])).toBe(
      "<mark>a+b</mark> <mark>&lt;script&gt;</mark>",
    );
  });

  it("handles nullish text", () => {
    expect(highlightText(null, ["x"])).toBe("");
    expect(highlightText(undefined, [])).toBe("");
  });
});

describe("shortTitleOf", () => {
  it("prefers an explicit short title", () => {
    expect(shortTitleOf(makePaper({ shortTitle: "Short", title: "A very long title" }))).toBe("Short");
  });

  it("keeps titles of at most 32 characters untouched", () => {
    const title = "12345678901234567890123456789012";
    expect(shortTitleOf(makePaper({ title }))).toBe(title);
  });

  it("truncates longer titles to 30 characters plus an ellipsis", () => {
    const title = "12345678901234567890123456789012345";
    expect(shortTitleOf(makePaper({ title }))).toBe("123456789012345678901234567890…");
  });
});

describe("sourceLabel", () => {
  it("maps known sources to display labels", () => {
    expect(sourceLabel("europepmc")).toBe("Europe PMC");
    expect(sourceLabel("pubmed")).toBe("PubMed");
    expect(sourceLabel("biorxiv")).toBe("bioRxiv");
    expect(sourceLabel("arxiv")).toBe("arXiv");
    expect(sourceLabel("openalex")).toBe("OpenAlex");
    expect(sourceLabel("frontiers")).toBe("Frontiers");
    expect(sourceLabel("mdpi")).toBe("MDPI");
  });

  it("falls back to the raw source identifier", () => {
    expect(sourceLabel("custom")).toBe("custom");
  });
});

describe("formatBytes", () => {
  it("formats invalid and non-positive inputs as 0 B", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(-5)).toBe("0 B");
    expect(formatBytes(Number.NaN)).toBe("0 B");
    expect(formatBytes(Number.POSITIVE_INFINITY)).toBe("0 B");
  });

  it("formats bytes below 1 KB without decimals", () => {
    expect(formatBytes(1)).toBe("1 B");
    expect(formatBytes(1023)).toBe("1023 B");
  });

  it("rounds small values to one decimal and large values to integers", () => {
    expect(formatBytes(1024)).toBe("1 KB");
    expect(formatBytes(1536)).toBe("1.5 KB");
    expect(formatBytes(10240)).toBe("10 KB");
    expect(formatBytes(1024 * 1024)).toBe("1 MB");
    expect(formatBytes(1024 * 1024 * 1.25)).toBe("1.3 MB");
    expect(formatBytes(1024 * 1024 * 1024 * 2.5)).toBe("2.5 GB");
  });

  it("caps at GB for very large values", () => {
    expect(formatBytes(1024 ** 4)).toBe("1024 GB");
  });
});
