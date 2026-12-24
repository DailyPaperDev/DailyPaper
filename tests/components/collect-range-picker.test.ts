import { describe, expect, it } from "vitest";
import CollectRangePicker from "../../src/components/collector/CollectRangePicker.vue";
import {
  COLLECT_RANGE_PRESETS,
  collectRangePreview,
  defaultCollectRangeValue,
  type CollectRangeValue,
} from "../../src/domain/collectRange";
import { mountWithI18n } from "./helpers";
import { translate as t } from "../../src/i18n";

function mountPicker(modelValue: CollectRangeValue, props: Record<string, unknown> = {}) {
  const wrapper = mountWithI18n(CollectRangePicker, {
    props: { modelValue, ...props },
  });
  return wrapper;
}

function lastEmit(wrapper: ReturnType<typeof mountPicker>): CollectRangeValue {
  const events = wrapper.emitted("update:modelValue");
  if (!events?.length) throw new Error("no update:modelValue emitted");
  return events[events.length - 1][0] as CollectRangeValue;
}

describe("CollectRangePicker", () => {
  it("renders days mode with mode buttons, presets, summary and hint", () => {
    const value = defaultCollectRangeValue(30);
    const wrapper = mountPicker(value);
    expect(wrapper.find(".collect-range").classes()).not.toContain("is-disabled");

    const modes = wrapper.find(".collect-range-modes");
    expect(modes.attributes("role")).toBe("group");
    expect(modes.attributes("aria-label")).toBe(t("collectRange.modeAria"));
    const modeButtons = modes.findAll("button");
    expect(modeButtons.map((b) => b.text())).toEqual([
      t("collectRange.modeDays"),
      t("collectRange.modeCustom"),
    ]);
    expect(modeButtons[0].classes()).toContain("is-active");
    expect(modeButtons[0].attributes("aria-pressed")).toBe("true");
    expect(modeButtons[1].attributes("aria-pressed")).toBe("false");
    expect(modeButtons[0].attributes("type")).toBe("button");

    const daysInput = wrapper.find<HTMLInputElement>(".collect-range-days-input");
    expect(daysInput.attributes("type")).toBe("number");
    expect(daysInput.attributes("min")).toBe("1");
    expect(daysInput.attributes("max")).toBe("3650");
    expect(daysInput.attributes("step")).toBe("1");
    expect(daysInput.element.value).toBe("30");
    expect(daysInput.attributes("aria-invalid")).toBe("false");

    const presets = wrapper.find(".collect-range-presets");
    expect(presets.attributes("role")).toBe("group");
    expect(presets.attributes("aria-label")).toBe(t("collectRange.presetsAria"));
    const chips = presets.findAll("button.collect-range-chip");
    expect(chips).toHaveLength(COLLECT_RANGE_PRESETS.length);
    expect(chips.map((c) => c.attributes("aria-pressed"))).toEqual(["false", "true", "false", "false"]);
    expect(chips[1].classes()).toContain("is-active");

    const preview = collectRangePreview(value)!;
    const summary = wrapper.find(".collect-range-summary");
    expect(summary.attributes("role")).toBe("status");
    expect(summary.attributes("aria-live")).toBe("polite");
    expect(summary.classes()).not.toContain("is-error");
    expect(summary.text()).toBe(
      t("collectRange.rangeSummary", { since: preview.since, until: preview.until, days: preview.days }),
    );
    expect(wrapper.find(".collect-range-hint").text()).toBe(t("collectRange.dedupHint"));
    expect(wrapper.find(".collect-range-dates").exists()).toBe(false);
  });

  it("emits preset selection with recomputed dates", async () => {
    const wrapper = mountPicker(defaultCollectRangeValue(30));
    const chips = wrapper.findAll(".collect-range-chip");
    await chips[2].trigger("click");
    expect(lastEmit(wrapper)).toEqual(defaultCollectRangeValue(90));
    expect(wrapper.emitted("update:modelValue")).toHaveLength(1);
  });

  it("emits days input updates including empty input", async () => {
    const wrapper = mountPicker(defaultCollectRangeValue(30));
    const daysInput = wrapper.find(".collect-range-days-input");
    await daysInput.setValue("45");
    expect(lastEmit(wrapper)).toMatchObject({ mode: "days", days: 45 });
    await daysInput.setValue("");
    expect(lastEmit(wrapper)).toMatchObject({ mode: "days", days: 0 });
  });

  it("switches to custom mode carrying preview dates or defaults", async () => {
    const wrapper = mountPicker(defaultCollectRangeValue(30));
    await wrapper.findAll(".collect-range-modes button")[1].trigger("click");
    const emitted = lastEmit(wrapper);
    const preview = collectRangePreview(defaultCollectRangeValue(30))!;
    expect(emitted).toEqual({
      mode: "custom",
      days: 30,
      since: preview.since,
      until: preview.until,
    });
  });

  it("falls back to default dates when switching to custom from an invalid range", async () => {
    const wrapper = mountPicker({
      mode: "days",
      days: 0,
      since: defaultCollectRangeValue(30).since,
      until: defaultCollectRangeValue(30).until,
    });
    await wrapper.findAll(".collect-range-modes button")[1].trigger("click");
    const fallback = defaultCollectRangeValue();
    expect(lastEmit(wrapper)).toMatchObject({
      mode: "custom",
      since: fallback.since,
      until: fallback.until,
    });
  });

  it("switches back to days mode with normalized days", async () => {
    const wrapper = mountPicker({
      mode: "custom",
      days: 0,
      since: "2024-01-01",
      until: "2024-01-10",
    });
    await wrapper.findAll(".collect-range-modes button")[0].trigger("click");
    expect(lastEmit(wrapper)).toEqual({
      mode: "days",
      days: 1,
      since: "2024-01-01",
      until: "2024-01-10",
    });
  });

  it("renders custom date inputs, constraints and emits date changes", async () => {
    const wrapper = mountPicker({
      mode: "custom",
      days: 10,
      since: "2024-01-02",
      until: "2024-01-11",
    });
    expect(wrapper.find(".collect-range-presets").exists()).toBe(false);
    const dateInputs = wrapper.findAll<HTMLInputElement>(".collect-range-date input");
    expect(dateInputs).toHaveLength(2);
    expect(dateInputs[0].attributes("type")).toBe("date");
    expect(dateInputs[0].element.value).toBe("2024-01-02");
    expect(dateInputs[0].attributes("max")).toBe("2024-01-11");
    expect(dateInputs[1].element.value).toBe("2024-01-11");
    expect(dateInputs[1].attributes("min")).toBe("2024-01-02");
    expect(wrapper.find(".collect-range-arrow").attributes("aria-hidden")).toBe("true");

    const summary = wrapper.find(".collect-range-summary");
    expect(summary.classes()).not.toContain("is-error");
    expect(summary.text()).toBe(t("collectRange.rangeSummary", {
      since: "2024-01-02",
      until: "2024-01-11",
      days: 10,
    }));

    await dateInputs[0].setValue("2024-01-05");
    expect(lastEmit(wrapper)).toMatchObject({ since: "2024-01-05", until: "2024-01-11" });
    await dateInputs[1].setValue("2024-01-20");
    expect(lastEmit(wrapper)).toMatchObject({ since: "2024-01-02", until: "2024-01-20" });
  });

  it.each([
    [{ mode: "days", days: 0, since: "", until: "" }, "invalidDays", "invalidDays"],
    [{ mode: "days", days: 3651, since: "", until: "" }, "invalidDays", "invalidDays"],
    [{ mode: "days", days: 1.5, since: "", until: "" }, "invalidDays", "invalidDays"],
    [{ mode: "custom", days: 5, since: "2024/01/01", until: "2024-01-02" }, "invalidDates", "invalidDates"],
    [{ mode: "custom", days: 5, since: "2024-01-10", until: "2024-01-02" }, "invalidOrder", "invalidOrder"],
    [{ mode: "custom", days: 4000, since: "2020-01-01", until: "2030-01-01" }, "rangeTooLong", "rangeTooLong"],
  ] as const)("shows error for invalid value %j", (value, errorKey, messageKey) => {
    const wrapper = mountPicker(value);
    const summary = wrapper.find(".collect-range-summary");
    expect(summary.classes()).toContain("is-error");
    expect(summary.text()).toBe(t(`collectRange.errors.${messageKey}`));
    expect(wrapper.find(".collect-range-hint").exists()).toBe(false);
    expect(errorKey).toBeTruthy();
  });

  it("marks days input invalid when days error occurs", () => {
    const wrapper = mountPicker({ mode: "days", days: 0, since: "", until: "" });
    expect(wrapper.find(".collect-range-days-input").attributes("aria-invalid")).toBe("true");
  });

  it("supports disabled state and prevents interactions", async () => {
    const wrapper = mountPicker(defaultCollectRangeValue(30), { disabled: true });
    expect(wrapper.find(".collect-range").classes()).toContain("is-disabled");
    expect(wrapper.find(".collect-range-days-input").attributes("disabled")).toBeDefined();
    wrapper.findAll(".collect-range-modes button").forEach((b) => {
      expect(b.attributes("disabled")).toBeDefined();
    });
    wrapper.findAll(".collect-range-chip").forEach((c) => {
      expect(c.attributes("disabled")).toBeDefined();
    });

    await wrapper.findAll(".collect-range-chip")[0].trigger("click");
    await wrapper.findAll(".collect-range-modes button")[1].trigger("click");
    expect(wrapper.emitted("update:modelValue")).toBeUndefined();
  });

  it("supports v-model updates from parent", async () => {
    const wrapper = mountPicker(defaultCollectRangeValue(30));
    const next = defaultCollectRangeValue(7);
    await wrapper.setProps({ modelValue: next });
    expect(wrapper.find<HTMLInputElement>(".collect-range-days-input").element.value).toBe("7");
    expect(wrapper.findAll(".collect-range-chip")[0].classes()).toContain("is-active");
  });
});
