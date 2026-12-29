import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { ARXIV_CATEGORY_LABELS, BIORXIV_CATEGORY_LABELS } from "../../../src/domain/collectorCategories";
import {
  COLLECTOR_PRESETS,
  COLLECTOR_PRESET_FIELDS,
  activePresetId,
  fieldForPreset,
  presetFieldName,
  presetName,
  resolvePresetSelection,
  resolvePresetSelections,
  type CollectorPreset,
} from "../../../src/domain/collectorPresets";

interface CollectorConfigShape {
  journals: { core: string[]; extended: string[] };
}

const config = JSON.parse(
  readFileSync(resolve(process.cwd(), "config/collector.json"), "utf8"),
) as CollectorConfigShape;
const trackedJournals = [...config.journals.core, ...config.journals.extended];
const availability = {
  journals: trackedJournals,
  arxiv: Object.keys(ARXIV_CATEGORY_LABELS),
  biorxiv: Object.keys(BIORXIV_CATEGORY_LABELS),
};

describe("collector presets", () => {
  it("bundles 193 tracked journals for preset and settings totals", () => {
    expect(config.journals.core).toHaveLength(12);
    expect(config.journals.extended).toHaveLength(181);
    expect(trackedJournals).toHaveLength(193);
  });

  it("organizes 31 presets across seven research fields", () => {
    expect(COLLECTOR_PRESET_FIELDS).toHaveLength(7);
    expect(COLLECTOR_PRESETS).toHaveLength(31);
    expect(new Set(COLLECTOR_PRESETS.map((preset) => preset.id)).size).toBe(31);
    for (const field of COLLECTOR_PRESET_FIELDS) {
      expect(field.presets.length).toBeGreaterThan(0);
      for (const preset of field.presets) expect(preset.field).toBe(field.id);
    }
  });

  it("covers concrete animal/plant and physics subfields with readable bilingual names", () => {
    const ids = COLLECTOR_PRESETS.map((preset) => preset.id);
    expect(ids).toEqual(expect.arrayContaining([
      "plant-science",
      "zoology-ecology",
      "mechanics",
      "electromagnetism-optics",
      "condensed-matter",
      "astrophysics",
    ]));
    expect(COLLECTOR_PRESETS.find((preset) => preset.id === "plant-science")?.name).toEqual({
      zh: "植物科学",
      en: "Plant Science",
    });
    expect(COLLECTOR_PRESETS.find((preset) => preset.id === "mechanics")?.name).toEqual({
      zh: "力学",
      en: "Mechanics",
    });
  });

  it("only references journals and categories available in the collector config", () => {
    const journals = new Set(availability.journals);
    const arxiv = new Set(availability.arxiv);
    const biorxiv = new Set(availability.biorxiv);
    for (const preset of COLLECTOR_PRESETS) {
      for (const journal of preset.journals) expect(journals.has(journal), `${preset.id}: ${journal}`).toBe(true);
      for (const category of preset.arxiv ?? []) expect(arxiv.has(category), `${preset.id}: ${category}`).toBe(true);
      for (const category of preset.biorxiv ?? []) expect(biorxiv.has(category), `${preset.id}: ${category}`).toBe(true);
    }
  });

  it("keeps every preset within collector selection limits", () => {
    for (const preset of COLLECTOR_PRESETS) {
      expect(new Set(preset.journals).size, preset.id).toBeLessThanOrEqual(200);
      expect(new Set(preset.arxiv ?? []).size, preset.id).toBeLessThanOrEqual(20);
      expect(new Set(preset.biorxiv ?? []).size, preset.id).toBeLessThanOrEqual(27);
    }
  });

  it("resolves only available items without duplicates", () => {
    const preset: CollectorPreset = {
      id: "demo",
      field: "life-sciences",
      name: { zh: "示例", en: "Demo" },
      journals: ["Nature", "Nature", "Missing"],
      arxiv: ["cs.LG", "missing.CAT"],
      biorxiv: ["Genomics", "Genomics"],
    };
    expect(resolvePresetSelection(preset, {
      journals: ["Nature", "Science"],
      arxiv: ["cs.LG"],
      biorxiv: ["Genomics"],
    })).toEqual({ journals: ["Nature"], arxiv: ["cs.LG"], biorxiv: ["Genomics"] });
  });

  it("detects active presets and custom selections by scope", () => {
    const preset = COLLECTOR_PRESETS.find((item) => item.id === "bioinformatics")!;
    const resolved = resolvePresetSelection(preset, availability);
    expect(activePresetId(resolved, availability, "all")).toBe("bioinformatics");
    expect(activePresetId({ ...resolved, journals: ["Nature"] }, availability, "journals")).toBeNull();
    expect(activePresetId({ ...resolved, journals: [] }, availability, "categories")).toBe("bioinformatics");
    expect(activePresetId(resolved, availability, "journals")).toBe("bioinformatics");
    expect(activePresetId({ journals: resolved.journals, arxiv: [], biorxiv: [] }, availability, "categories")).toBeNull();
    expect(fieldForPreset("bioinformatics")).toBe("life-sciences");
    expect(fieldForPreset("missing")).toBeNull();
  });

  it("merges multiple presets into one deduplicated selection", () => {
    const presets = ["molecular-cell", "machine-learning"]
      .map((id) => COLLECTOR_PRESETS.find((item) => item.id === id)!);
    const merged = resolvePresetSelections(presets, availability);

    expect(merged.journals).toContain("Nature");
    expect(merged.arxiv).toEqual(expect.arrayContaining(["cs.LG", "stat.ML", "cs.CV"]));
    expect(merged.biorxiv).toEqual(expect.arrayContaining(["Molecular Biology", "Cell Biology"]));
    expect(new Set(merged.journals).size).toBe(merged.journals.length);
    expect(new Set(merged.arxiv).size).toBe(merged.arxiv.length);
    expect(new Set(merged.biorxiv).size).toBe(merged.biorxiv.length);
  });

  it("localizes field and preset labels with English fallback", () => {
    const field = COLLECTOR_PRESET_FIELDS.find((item) => item.id === "physics")!;
    expect(presetFieldName(field, "zh-CN")).toBe("物理学");
    expect(presetFieldName(field, "en-US")).toBe("Physics");
    const preset = COLLECTOR_PRESETS.find((item) => item.id === "astrophysics")!;
    expect(presetName(preset, "zh-CN")).toBe("天体物理与宇宙学");
    expect(presetName(preset, "en-US")).toBe("Astrophysics & Cosmology");
  });
});
