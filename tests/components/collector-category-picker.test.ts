import { describe, expect, it } from "vitest";
import CollectorCategoryPicker from "../../src/components/settings/CollectorCategoryPicker.vue";
import { categoryGroupLabel, categoryLabel } from "../../src/domain/collectorCategories";
import { translate as t } from "../../src/i18n";
import { mountWithI18n } from "./helpers";

const ARXIV_GROUPS = [
  { id: "cs", categories: ["cs.LG", "cs.CV"] },
  { id: "stat", categories: ["stat.ML"] },
  { id: "q-bio", categories: ["q-bio.GN"] },
];

const BIORXIV_GROUPS = [
  { id: "all", categories: ["Bioinformatics", "Genomics", "Cell Biology"] },
];

function mountPicker(props: Record<string, unknown> = {}) {
  return mountWithI18n(CollectorCategoryPicker, {
    props: {
      source: "arxiv",
      groups: ARXIV_GROUPS,
      selected: ["cs.LG", "q-bio.GN"],
      defaults: ["cs.LG", "q-bio.GN"],
      maxSelected: 20,
      ...props,
    },
  });
}

describe("CollectorCategoryPicker", () => {
  it("renders grouped arXiv categories with localized labels and selected state", () => {
    const wrapper = mountPicker();
    const root = wrapper.find(".collector-journals.arxiv-categories");
    expect(root.exists()).toBe(true);
    expect(root.attributes("aria-label")).toBe(t("settingsPage.collector.arxivCategoryAria"));
    expect(wrapper.find(".collector-category-hint").text()).toBe(
      t("settingsPage.collector.arxivCategoryHint", { count: 20 }),
    );
    expect(wrapper.findAll(".journal-group-title").map((node) => node.text())).toEqual([
      categoryGroupLabel("arxiv", "cs", "zh-CN"),
      categoryGroupLabel("arxiv", "stat", "zh-CN"),
      categoryGroupLabel("arxiv", "q-bio", "zh-CN"),
    ]);
    expect(wrapper.findAll(".journal-group-count").map((node) => node.text())).toEqual(["1/2", "0/1", "1/1"]);

    const boxes = wrapper.findAll<HTMLInputElement>(".collector-journal-item input");
    expect(boxes.map((box) => box.attributes("value"))).toEqual([
      "cs.LG", "cs.CV", "stat.ML", "q-bio.GN",
    ]);
    expect(boxes.map((box) => box.element.checked)).toEqual([true, false, false, true]);
    expect(wrapper.findAll(".collector-journal-item span").map((node) => node.text())).toEqual([
      categoryLabel("arxiv", "cs.LG", "zh-CN"),
      categoryLabel("arxiv", "cs.CV", "zh-CN"),
      categoryLabel("arxiv", "stat.ML", "zh-CN"),
      categoryLabel("arxiv", "q-bio.GN", "zh-CN"),
    ]);
    expect(wrapper.findAll(".collector-journal-item span").map((node) => node.attributes("title"))).toEqual([
      "cs.LG", "cs.CV", "stat.ML", "q-bio.GN",
    ]);
    expect(wrapper.find(".collector-category-count").text()).toBe("2 / 20");
  });

  it("supports multi-select and removes a selected category on a second click", async () => {
    const wrapper = mountPicker({ selected: ["cs.LG"] });
    const boxes = wrapper.findAll<HTMLInputElement>(".collector-journal-item input");
    expect(boxes.map((box) => box.element.disabled)).toEqual([false, false, false, false]);

    await boxes[1].setValue(true);
    expect(wrapper.emitted("update:selected")).toEqual([[["cs.LG", "cs.CV"]]]);

    await boxes[0].setValue(false);
    expect(wrapper.emitted("update:selected")).toEqual([
      [["cs.LG", "cs.CV"]],
      [[]],
    ]);
  });

  it("shows an error and allows removing every selected category", async () => {
    const settings = mountPicker({ selected: [] });
    const hint = settings.get(".collector-category-hint");
    expect(hint.classes()).toContain("is-error");
    expect(hint.text()).toBe(t("settingsPage.toasts.needArxivCategory"));

    const onboarding = mountPicker({ selected: [], variant: "onboarding" });
    expect(onboarding.get(".collector-category-hint").text()).toBe(
      t("onboarding.errors.needArxivCategory"),
    );
  });

  it("shows only selected categories initially and searches all categories for additions", async () => {
    const wrapper = mountPicker({ selected: ["q-bio.GN"], initialSelectedOnly: true });
    const selectedOnly = wrapper.get<HTMLInputElement>(".collector-picker-filter input");
    expect(selectedOnly.element.checked).toBe(true);
    expect(wrapper.findAll(".collector-journal-item input").map((box) => box.attributes("value")))
      .toEqual(["q-bio.GN"]);

    await wrapper.get<HTMLInputElement>(".collector-picker-search").setValue("cs.");
    expect(wrapper.findAll(".collector-journal-item input").map((box) => box.attributes("value")))
      .toEqual(["cs.LG", "cs.CV"]);
    await wrapper.get<HTMLInputElement>('.collector-journal-item input[value="cs.CV"]').setValue(true);
    expect(wrapper.emitted("update:selected")).toEqual([[["q-bio.GN", "cs.CV"]]]);

    await wrapper.setProps({ selected: [] });
    expect(selectedOnly.element.checked).toBe(false);
  });

  it("disables additional categories at the limit and restores defaults when changed", async () => {
    const limited = mountPicker({ selected: ["cs.LG", "cs.CV"], maxSelected: 2 });
    const boxes = limited.findAll<HTMLInputElement>(".collector-journal-item input");
    expect(boxes.map((box) => box.element.disabled)).toEqual([false, false, true, true]);

    await boxes[0].setValue(false);
    expect(limited.emitted("update:selected")).toEqual([[["cs.CV"]]]);

    const changed = mountPicker({ selected: ["cs.CV"] });
    const changedButton = changed.get(".settings-actions .text-btn");
    expect(changedButton.text()).toBe(t("settingsPage.collector.restoreDefaultArxiv"));
    await changedButton.trigger("click");
    expect(changed.emitted("update:selected")).toEqual([[["cs.LG", "q-bio.GN"]]]);
  });

  it("renders the arXiv onboarding variant with actions above the list and fallback titles", async () => {
    const wrapper = mountPicker({
      variant: "onboarding",
      groups: [...ARXIV_GROUPS, { id: "custom", categories: ["custom.CAT"] }],
      maxSelected: 20,
    });
    expect(wrapper.find(".collector-journals").exists()).toBe(false);
    expect(wrapper.find(".onboarding-journals.arxiv-categories").attributes("aria-label")).toBeUndefined();
    const actions = wrapper.get(".onboarding-journal-actions.arxiv-category-actions");
    expect(actions.find(".onboarding-count").text()).toBe("2 / 20");
    expect(actions.get("button").text()).toBe(t("onboarding.restoreDefaultArxiv"));
    expect(wrapper.findAll(".journal-group-title").map((node) => node.text())).toEqual([
      categoryGroupLabel("arxiv", "cs", "zh-CN"),
      categoryGroupLabel("arxiv", "stat", "zh-CN"),
      categoryGroupLabel("arxiv", "q-bio", "zh-CN"),
      "custom",
    ]);

    const boxes = wrapper.findAll<HTMLInputElement>(".collector-journal-item input");
    await boxes[2].setValue(true);
    expect(wrapper.emitted("update:selected")).toEqual([[["cs.LG", "q-bio.GN", "stat.ML"]]]);
  });

  it("renders bioRxiv categories with source-specific labels, classes and limit", async () => {
    const wrapper = mountPicker({
      source: "biorxiv",
      groups: BIORXIV_GROUPS,
      selected: ["Bioinformatics", "Genomics", "Cell Biology"],
      defaults: ["Bioinformatics", "Genomics", "Cell Biology"],
      maxSelected: 27,
    });
    const root = wrapper.find(".collector-journals.biorxiv-categories");
    expect(root.exists()).toBe(true);
    expect(wrapper.find(".arxiv-categories").exists()).toBe(false);
    expect(root.attributes("aria-label")).toBe(t("settingsPage.collector.biorxivCategoryAria"));
    expect(wrapper.find(".collector-category-hint").text()).toBe(
      t("settingsPage.collector.biorxivCategoryHint", { count: 27 }),
    );
    expect(wrapper.find(".journal-group-title").text()).toBe(
      categoryGroupLabel("biorxiv", "all", "zh-CN"),
    );
    expect(wrapper.findAll(".collector-journal-item span").map((node) => node.text())).toEqual([
      categoryLabel("biorxiv", "Bioinformatics", "zh-CN"),
      categoryLabel("biorxiv", "Genomics", "zh-CN"),
      categoryLabel("biorxiv", "Cell Biology", "zh-CN"),
    ]);
    expect(wrapper.find(".collector-category-count").text()).toBe("3 / 27");

    const changed = mountPicker({
      source: "biorxiv",
      groups: BIORXIV_GROUPS,
      selected: ["Genomics"],
      defaults: ["Bioinformatics", "Genomics", "Cell Biology"],
      maxSelected: 27,
    });
    const restore = changed.get(".settings-actions.biorxiv-category-actions .text-btn");
    expect(restore.text()).toBe(t("settingsPage.collector.restoreDefaultBiorxiv"));
    await restore.trigger("click");
    expect(changed.emitted("update:selected")).toEqual([
      [["Bioinformatics", "Genomics", "Cell Biology"]],
    ]);
  });

  it("renders the bioRxiv onboarding variant", () => {
    const wrapper = mountPicker({
      source: "biorxiv",
      variant: "onboarding",
      groups: BIORXIV_GROUPS,
      selected: ["Genomics"],
      defaults: ["Genomics"],
      maxSelected: 27,
    });
    expect(wrapper.find(".onboarding-journals.biorxiv-categories").exists()).toBe(true);
    const actions = wrapper.get(".onboarding-journal-actions.biorxiv-category-actions");
    expect(actions.find(".onboarding-count").text()).toBe("1 / 27");
    expect(actions.get("button").text()).toBe(t("onboarding.restoreDefaultBiorxiv"));
    expect(wrapper.find(".journal-group-title").text()).toBe(
      categoryGroupLabel("biorxiv", "all", "zh-CN"),
    );
  });

  it("searches by readable label or raw ID, filters selected items and collapses groups", async () => {
    const wrapper = mountPicker();
    const search = wrapper.get<HTMLInputElement>(".collector-picker-search");

    await search.setValue("基因组");
    expect(wrapper.findAll(".collector-journal-item span").map((node) => node.text())).toEqual(["基因组学"]);
    await search.setValue("cs.cv");
    expect(wrapper.findAll(".collector-journal-item span").map((node) => node.text())).toEqual([
      categoryLabel("arxiv", "cs.CV", "zh-CN"),
    ]);
    await search.setValue("no-such-category");
    expect(wrapper.find(".collector-picker-empty").text()).toBe(t("collectorPicker.noMatches"));

    await search.setValue("");
    await wrapper.get<HTMLInputElement>(".collector-picker-filter input").setValue(true);
    expect(wrapper.findAll(".collector-journal-item input").map((input) => input.attributes("value"))).toEqual([
      "cs.LG", "q-bio.GN",
    ]);
    expect(wrapper.findAll(".journal-group")).toHaveLength(2);

    await wrapper.get<HTMLInputElement>(".collector-picker-filter input").setValue(false);
    const toggle = wrapper.get(".journal-group-toggle");
    await toggle.trigger("click");
    expect(toggle.attributes("aria-expanded")).toBe("false");
    expect(wrapper.get(".collector-journal-list").attributes("style")).toContain("display: none");
    await search.setValue("machine");
    expect(wrapper.get(".journal-group-toggle").attributes("aria-expanded")).toBe("true");
  });
});
