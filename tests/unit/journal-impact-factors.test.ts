import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import {
  JOURNAL_IMPACT_FACTOR_META,
  JOURNAL_IMPACT_FACTORS,
  formatJournalImpactFactor,
  journalImpactFactorFor,
} from "../../src/domain/journalImpactFactors";

interface CollectorConfigShape {
  journals: { core: string[]; extended: string[] };
}

const config = JSON.parse(
  readFileSync(resolve(process.cwd(), "config/collector.json"), "utf8"),
) as CollectorConfigShape;
const tracked = [...config.journals.core, ...config.journals.extended];

describe("journalImpactFactors", () => {
  it("covers exactly every tracked collector journal", () => {
    expect(JOURNAL_IMPACT_FACTORS).toBeTruthy();
    expect(Object.keys(JOURNAL_IMPACT_FACTORS)).toEqual(tracked);
    expect(Object.keys(JOURNAL_IMPACT_FACTORS)).toHaveLength(193);
    expect(JOURNAL_IMPACT_FACTOR_META).toMatchObject({ jifYear: 2025, releaseYear: 2026 });
  });

  it("keeps verified IFs numeric and marks unverified journals without fabricated values", () => {
    const missing: string[] = [];
    const unverified: string[] = [];
    let numeric = 0;
    for (const [name, entry] of Object.entries(JOURNAL_IMPACT_FACTORS)) {
      if (entry.source === "unverified") {
        expect(entry.value, name).toBeNull();
        unverified.push(name);
        continue;
      }
      if (name === "eLife") {
        expect(entry.value).toBeNull();
        expect(entry.source).toBe("ailatest");
        continue;
      }
      if (typeof entry.value !== "number" || !Number.isFinite(entry.value) || entry.value <= 0) {
        missing.push(name);
      }
      expect(["ailatest", "journal-if"]).toContain(entry.source);
      if (typeof entry.value === "number") numeric += 1;
    }
    expect(missing).toEqual([]);
    expect(numeric).toBe(96);
    expect(unverified).toHaveLength(96);
    expect(formatJournalImpactFactor(null)).toBe("");
    expect(formatJournalImpactFactor(JOURNAL_IMPACT_FACTORS["eLife"])).toBe("N/A");
    expect(formatJournalImpactFactor(JOURNAL_IMPACT_FACTORS["Physical Review Letters"])).toBe("N/A");
  });

  it("looks up canonical names case-insensitively and ignores preprints/unknown venues", () => {
    expect(journalImpactFactorFor("Nature")?.value).toBe(56.1);
    expect(journalImpactFactorFor("nature")?.value).toBe(56.1);
    expect(journalImpactFactorFor("The EMBO Journal")?.value).toBe(8.7);
    expect(journalImpactFactorFor("EMBO Journal")?.value).toBe(8.7);
    expect(journalImpactFactorFor("Nature Communications")?.value).toBe(18.1);
    expect(journalImpactFactorFor("Nature Communications Medicine")).toBeNull();
    expect(journalImpactFactorFor("bioRxiv")).toBeNull();
    expect(journalImpactFactorFor("Plant Phenomics")?.value).toBe(8.2);
    expect(journalImpactFactorFor("Sensors")?.value).toBe(4.0);
    expect(journalImpactFactorFor("The International Journal of Robotics Research")?.value).toBe(7.7);
    expect(journalImpactFactorFor("The Plant Phenome Journal")?.value).toBe(4.3);
    expect(formatJournalImpactFactor(journalImpactFactorFor("Nature"))).toBe("56.1");
    expect(journalImpactFactorFor("Physical Review Letters")).toMatchObject({ value: null, source: "unverified" });
  });
});
