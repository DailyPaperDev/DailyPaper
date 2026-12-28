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
    expect(Object.keys(JOURNAL_IMPACT_FACTORS)).toHaveLength(97);
    expect(JOURNAL_IMPACT_FACTOR_META).toMatchObject({ jifYear: 2025, releaseYear: 2026 });
  });

  it("provides positive numeric IFs for 96 journals and marks eLife as unavailable", () => {
    const missing: string[] = [];
    for (const [name, entry] of Object.entries(JOURNAL_IMPACT_FACTORS)) {
      if (name === "eLife") {
        expect(entry.value).toBeNull();
        expect(entry.source).toBe("ailatest");
        continue;
      }
      if (typeof entry.value !== "number" || !Number.isFinite(entry.value) || entry.value <= 0) {
        missing.push(name);
      }
      expect(["ailatest", "journal-if"]).toContain(entry.source);
    }
    expect(missing).toEqual([]);
    expect(formatJournalImpactFactor(null)).toBe("");
    expect(formatJournalImpactFactor(JOURNAL_IMPACT_FACTORS["eLife"])).toBe("N/A");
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
  });
});
