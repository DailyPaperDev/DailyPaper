import { describe, expect, it } from "vitest";
import AppSwitch from "../../src/components/ui/AppSwitch.vue";
import ToggleRow from "../../src/components/ui/ToggleRow.vue";
import { mountWithI18n } from "./helpers";

describe("AppSwitch", () => {
  it("renders a checkbox switch with id, aria label, track and slot label", () => {
    const wrapper = mountWithI18n(AppSwitch, {
      props: { checked: true, id: "sw", ariaLabel: "启用功能" },
      slots: { default: "<span>启用</span>" },
    });
    const root = wrapper.find(".app-switch");
    expect(root.exists()).toBe(true);
    expect(root.classes()).not.toContain("is-disabled");
    const input = wrapper.find<HTMLInputElement>("input");
    expect(input.attributes("type")).toBe("checkbox");
    expect(input.attributes("role")).toBe("switch");
    expect(input.element.checked).toBe(true);
    expect(input.attributes("aria-checked")).toBe("true");
    expect(input.attributes("aria-label")).toBe("启用功能");
    expect(input.attributes("id")).toBe("sw");
    expect(wrapper.find(".app-switch-track").attributes("aria-hidden")).toBe("true");
    expect(wrapper.find(".app-switch-label").text()).toBe("启用");
  });

  it("prefers modelValue over checked and defaults to false", () => {
    const withModel = mountWithI18n(AppSwitch, { props: { modelValue: false, checked: true } });
    expect(withModel.find<HTMLInputElement>("input").element.checked).toBe(false);
    expect(withModel.find("input").attributes("aria-checked")).toBe("false");

    const modelTrue = mountWithI18n(AppSwitch, { props: { modelValue: true, checked: false } });
    expect(modelTrue.find<HTMLInputElement>("input").element.checked).toBe(true);

    const fallback = mountWithI18n(AppSwitch, { props: { checked: true } });
    expect(fallback.find<HTMLInputElement>("input").element.checked).toBe(true);

    const empty = mountWithI18n(AppSwitch);
    expect(empty.find<HTMLInputElement>("input").element.checked).toBe(false);
    expect(empty.find(".app-switch-label").exists()).toBe(false);
  });

  it("emits update:modelValue, update:checked and change on toggle", async () => {
    const wrapper = mountWithI18n(AppSwitch, { props: { modelValue: false } });
    const input = wrapper.find<HTMLInputElement>("input");
    await input.setValue(true);
    expect(wrapper.emitted("update:modelValue")).toEqual([[true]]);
    expect(wrapper.emitted("update:checked")).toEqual([[true]]);
    expect(wrapper.emitted("change")).toEqual([[true]]);

    await input.setValue(false);
    expect(wrapper.emitted("update:modelValue")?.[1]).toEqual([false]);
    expect(wrapper.emitted("update:checked")?.[1]).toEqual([false]);
    expect(wrapper.emitted("change")?.[1]).toEqual([false]);
  });

  it("applies disabled state", () => {
    const wrapper = mountWithI18n(AppSwitch, { props: { disabled: true, checked: false } });
    expect(wrapper.find(".app-switch").classes()).toContain("is-disabled");
    expect(wrapper.find("input").attributes("disabled")).toBeDefined();
  });
});

describe("ToggleRow", () => {
  it("renders label, switch and forwards props", () => {
    const wrapper = mountWithI18n(ToggleRow, {
      props: { label: "自动更新", checked: true, id: "auto-update", disabled: true, ariaLabel: "自动更新开关" },
    });
    expect(wrapper.find("label").classes()).toContain("settings-row-toggle");
    expect(wrapper.find("label").attributes("for")).toBe("auto-update");
    expect(wrapper.find("strong").text()).toBe("自动更新");
    const input = wrapper.find<HTMLInputElement>("input");
    expect(input.attributes("id")).toBe("auto-update");
    expect(input.attributes("aria-label")).toBe("自动更新开关");
    expect(input.attributes("disabled")).toBeDefined();
    expect(input.element.checked).toBe(true);
    expect(wrapper.find(".app-switch").classes()).toContain("is-disabled");
  });

  it("emits change when the switch changes", async () => {
    const wrapper = mountWithI18n(ToggleRow, {
      props: { label: "开机自启", checked: false, id: "autostart" },
    });
    await wrapper.find("input").setValue(true);
    expect(wrapper.emitted("change")).toEqual([[true]]);
  });

  it("emits change when clicking the label area", async () => {
    const wrapper = mountWithI18n(ToggleRow, {
      props: { label: "点击标签", checked: false, id: "click-label" },
      attachTo: document.body,
    });
    const input = wrapper.find<HTMLInputElement>("input");
    await wrapper.find("strong").trigger("click");
    expect(input.element.checked).toBe(true);
    expect(wrapper.emitted("change")).toEqual([[true]]);
  });
});
