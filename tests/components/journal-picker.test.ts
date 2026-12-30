import { describe, expect, it } from "vitest";
import JournalPicker from "../../src/components/settings/JournalPicker.vue";
import { COLLECT_SOURCE_OPTIONS } from "../../src/components/settings/sources";
import { mountWithI18n } from "./helpers";
import { translate as t } from "../../src/i18n";

const CORE = ["Nature", "Science"];
const EXTENDED = ["Cell", "PNAS"];

function mountPicker(props: Record<string, unknown> = {}) {
  return mountWithI18n(JournalPicker, {
    props: { core: CORE, extended: EXTENDED, selected: ["Nature"], ...props },
  });
}

describe("JournalPicker", () => {
  it("renders settings variant with groups, checkbox states and aria label", () => {
    const wrapper = mountPicker();
    const root = wrapper.find(".collector-journals");
    expect(root.exists()).toBe(true);
    expect(root.attributes("aria-label")).toBe(t("settingsPage.collector.journalsAria"));
    expect(wrapper.find(".onboarding-journals").exists()).toBe(false);
    expect(wrapper.find(".onboarding-journal-actions").exists()).toBe(false);

    const groups = wrapper.findAll(".journal-group");
    expect(groups).toHaveLength(2);
    expect(groups[0].find(".journal-group-title").text()).toBe(t("settingsPage.collector.coreJournals"));
    expect(groups[1].find(".journal-group-title").text()).toBe(t("settingsPage.collector.extendedJournals"));
    expect(wrapper.findAll(".journal-group-count").map((node) => node.text())).toEqual(["1/2", "0/2"]);

    const boxes = wrapper.findAll<HTMLInputElement>(".collector-journal-item input");
    expect(boxes.map((b) => b.attributes("value"))).toEqual(["Nature", "Science", "Cell", "PNAS"]);
    expect(boxes.map((b) => b.element.checked)).toEqual([true, false, false, false]);
    expect(wrapper.findAll(".collector-journal-item span").map((s) => s.text())).toEqual([
      "Nature", "Science", "Cell", "PNAS",
    ]);
    expect(wrapper.findAll(".collector-journal-if").map((item) => item.text())).toEqual(["IF 56.1", "IF 47.3", "IF 45.1"]);

    const actions = wrapper.find(".settings-actions");
    expect(actions.exists()).toBe(true);
    expect(actions.findAll("button").map((b) => b.text())).toEqual([
      t("settingsPage.collector.selectAll"),
      t("settingsPage.collector.selectCore"),
      t("settingsPage.collector.clear"),
    ]);
  });

  it("emits selection changes when toggling checkboxes", async () => {
    const wrapper = mountPicker({ selected: ["Nature"] });
    const boxes = wrapper.findAll<HTMLInputElement>(".collector-journal-item input");
    await boxes[1].setValue(true);
    expect(wrapper.emitted("update:selected")).toEqual([[["Nature", "Science"]]]);
    await boxes[0].setValue(false);
    expect(wrapper.emitted("update:selected")?.[1]).toEqual([[]]);
  });

  it("does not duplicate an already selected journal", () => {
    const wrapper = mountPicker({ selected: ["Nature", "Science"] });
    const boxes = wrapper.findAll<HTMLInputElement>(".collector-journal-item input");
    // Simulate a change event with checked=true for already selected Nature
    boxes[0].element.checked = true;
    boxes[0].element.dispatchEvent(new Event("change"));
    expect(wrapper.emitted("update:selected")).toEqual([[["Nature", "Science"]]]);
  });

  it("emits select-all, select-core and clear from settings actions", async () => {
    const wrapper = mountPicker();
    const buttons = wrapper.findAll(".settings-actions button");
    await buttons[0].trigger("click");
    await buttons[1].trigger("click");
    await buttons[2].trigger("click");
    expect(wrapper.emitted("select-all")).toHaveLength(1);
    expect(wrapper.emitted("select-core")).toHaveLength(1);
    expect(wrapper.emitted("clear")).toHaveLength(1);
  });

  it("filters out empty groups", () => {
    const wrapper = mountPicker({ core: ["Nature"], extended: [] });
    expect(wrapper.findAll(".journal-group")).toHaveLength(1);
    expect(wrapper.findAll(".collector-journal-item input")).toHaveLength(1);

    const onlyExtended = mountPicker({ core: [], extended: ["Cell"] });
    expect(onlyExtended.findAll(".journal-group")).toHaveLength(1);
    expect(onlyExtended.find(".journal-group-title").text()).toBe(
      t("settingsPage.collector.extendedJournals"),
    );
  });

  it("searches journals, filters selected items and shows an empty state", async () => {
    const wrapper = mountPicker({ selected: ["Nature", "Cell"] });
    const search = wrapper.get<HTMLInputElement>(".collector-picker-search");

    await search.setValue("cell");
    expect(wrapper.findAll(".journal-group")).toHaveLength(1);
    expect(wrapper.findAll(".collector-journal-item span").map((item) => item.text())).toEqual(["Cell"]);

    await search.setValue("missing");
    expect(wrapper.find(".collector-picker-empty").text()).toBe(t("collectorPicker.noMatches"));
    expect(wrapper.findAll(".collector-journal-item")).toHaveLength(0);

    await search.setValue("");
    const selectedOnly = wrapper.get<HTMLInputElement>(".collector-picker-filter input");
    await selectedOnly.setValue(true);
    expect(wrapper.findAll(".collector-journal-item span").map((item) => item.text())).toEqual(["Nature", "Cell"]);
    expect(wrapper.findAll(".journal-group-count").map((node) => node.text())).toEqual(["1/2", "1/2"]);
  });

  it("shows selected journals initially and searches all journals to add more", async () => {
    const wrapper = mountPicker({ selected: ["Cell"], initialSelectedOnly: true });
    const selectedOnly = wrapper.get<HTMLInputElement>(".collector-picker-filter input");
    expect(selectedOnly.element.checked).toBe(true);
    expect(wrapper.findAll(".collector-journal-item input").map((input) => input.attributes("value")))
      .toEqual(["Cell"]);

    await wrapper.get<HTMLInputElement>(".collector-picker-search").setValue("science");
    expect(wrapper.findAll(".collector-journal-item input").map((input) => input.attributes("value")))
      .toEqual(["Science"]);
    await wrapper.get<HTMLInputElement>('.collector-journal-item input[value="Science"]').setValue(true);
    expect(wrapper.emitted("update:selected")).toEqual([[["Cell", "Science"]]]);

    await wrapper.get<HTMLInputElement>(".collector-picker-search").setValue("");
    await wrapper.setProps({ selected: [] });
    expect(selectedOnly.element.checked).toBe(false);
  });

  it("applies selected-only mode when selected journals load after mount", async () => {
    const wrapper = mountPicker({ selected: [], initialSelectedOnly: true });
    const selectedOnly = wrapper.get<HTMLInputElement>(".collector-picker-filter input");
    expect(selectedOnly.element.checked).toBe(false);

    await wrapper.setProps({ selected: ["Cell"] });
    expect(selectedOnly.element.checked).toBe(true);
    expect(wrapper.findAll(".collector-journal-item input").map((input) => input.attributes("value")))
      .toEqual(["Cell"]);
  });

  it("collapses groups manually and auto-expands them while searching", async () => {
    const wrapper = mountPicker();
    const toggle = wrapper.get(".journal-group-toggle");
    expect(toggle.attributes("aria-expanded")).toBe("true");
    await toggle.trigger("click");
    expect(toggle.attributes("aria-expanded")).toBe("false");
    expect(wrapper.get(".collector-journal-list").attributes("style")).toContain("display: none");

    await wrapper.get<HTMLInputElement>(".collector-picker-search").setValue("science");
    expect(wrapper.get(".journal-group-toggle").attributes("aria-expanded")).toBe("true");
    expect(wrapper.findAll(".collector-journal-item")).toHaveLength(1);
  });

  it("collapses long extended journal lists by default", () => {
    const extended = Array.from({ length: 25 }, (_, index) => `Journal ${index + 1}`);
    const wrapper = mountPicker({ extended });
    const toggles = wrapper.findAll(".journal-group-toggle");
    expect(toggles[0].attributes("aria-expanded")).toBe("true");
    expect(toggles[1].attributes("aria-expanded")).toBe("false");
    expect(wrapper.findAll(".collector-journal-item")).toHaveLength(27);
  });

  it("renders onboarding variant with actions above list and count", async () => {
    const wrapper = mountPicker({ variant: "onboarding", availableCount: 12 });
    expect(wrapper.find(".onboarding-journals").exists()).toBe(true);
    expect(wrapper.find(".collector-journals").exists()).toBe(false);
    expect(wrapper.find(".onboarding-journals").attributes("aria-label")).toBeUndefined();
    expect(wrapper.find(".settings-actions").exists()).toBe(false);

    const actions = wrapper.find(".onboarding-journal-actions");
    expect(actions.exists()).toBe(true);
    expect(actions.findAll("button").map((b) => b.text())).toEqual([
      t("onboarding.selectAll"),
      t("onboarding.clear"),
    ]);
    expect(actions.find(".onboarding-count").text()).toBe("1 / 12");

    const titles = wrapper.findAll(".journal-group-title").map((el) => el.text());
    expect(titles).toEqual([]);

    await actions.findAll("button")[0].trigger("click");
    await actions.findAll("button")[1].trigger("click");
    expect(wrapper.emitted("select-all")).toHaveLength(1);
    expect(wrapper.emitted("select-core")).toBeUndefined();
    expect(wrapper.emitted("clear")).toHaveLength(1);

    const boxes = wrapper.findAll<HTMLInputElement>(".collector-journal-item input");
    await boxes[2].setValue(true);
    expect(wrapper.emitted("update:selected")).toEqual([[["Nature", "Cell"]]]);
  });
});

describe("settings/sources", () => {
  it("lists collection source options", () => {
    expect(COLLECT_SOURCE_OPTIONS).toEqual([
      { id: "europepmc", label: "Europe PMC" },
      { id: "pubmed", label: "PubMed" },
      { id: "biorxiv", label: "bioRxiv" },
      { id: "arxiv", label: "arXiv" },
      { id: "openalex", label: "OpenAlex" },
      { id: "frontiers", label: "Frontiers" },
      { id: "mdpi", label: "MDPI" },
    ]);
  });
});
