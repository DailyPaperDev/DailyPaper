import { describe, expect, it } from "vitest";
import { nextTick } from "vue";
import AppSelect from "../../src/components/ui/AppSelect.vue";
import { keydown, mountWithI18n, pointerdown } from "./helpers";
import { translate as t } from "../../src/i18n";

const OPTIONS = [
  { value: "a", label: "Alpha" },
  { value: "b", label: "Beta" },
  { value: "c", label: "Gamma" },
];

function menuEl(): HTMLElement | null {
  return document.body.querySelector<HTMLElement>(".app-select-menu");
}

function optionEls(): HTMLButtonElement[] {
  return [...document.body.querySelectorAll<HTMLButtonElement>(".app-select-option")];
}

describe("AppSelect", () => {
  it("renders the selected label and closed trigger attributes", () => {
    const wrapper = mountWithI18n(AppSelect, {
      props: { modelValue: "b", options: OPTIONS, id: "sel", ariaLabel: "选择项" },
    });
    const root = wrapper.find(".app-select");
    expect(root.classes()).not.toContain("is-open");
    expect(root.classes()).not.toContain("is-disabled");
    const trigger = wrapper.find("button.app-select__trigger");
    expect(trigger.attributes("id")).toBe("sel");
    expect(trigger.attributes("type")).toBe("button");
    expect(trigger.attributes("aria-haspopup")).toBe("listbox");
    expect(trigger.attributes("aria-expanded")).toBe("false");
    expect(trigger.attributes("aria-controls")).toBe("sel-menu");
    expect(trigger.attributes("aria-label")).toBe("选择项");
    expect(wrapper.find(".app-select__label").text()).toBe("Beta");
    expect(wrapper.find("svg.app-select__chevron").exists()).toBe(true);
    expect(menuEl()).toBeNull();
  });

  it("matches numeric values, falls back to placeholder or default label", () => {
    const numeric = mountWithI18n(AppSelect, {
      props: { modelValue: 2, options: [{ value: 1, label: "One" }, { value: 2, label: "Two" }] },
    });
    expect(numeric.find(".app-select__label").text()).toBe("Two");

    const placeholder = mountWithI18n(AppSelect, {
      props: { modelValue: "missing", options: OPTIONS, placeholder: "请选择项目" },
    });
    expect(placeholder.find(".app-select__label").text()).toBe("请选择项目");

    const fallback = mountWithI18n(AppSelect, { props: { modelValue: "missing", options: OPTIONS } });
    expect(fallback.find(".app-select__label").text()).toBe(t("common.select"));
  });

  it("opens menu to body and selects an option", async () => {
    const wrapper = mountWithI18n(AppSelect, {
      props: { modelValue: "b", options: OPTIONS, id: "sel", ariaLabel: "选择项" },
    });
    await wrapper.find("button.app-select__trigger").trigger("click");
    await nextTick();

    expect(wrapper.find(".app-select").classes()).toContain("is-open");
    expect(wrapper.find("button.app-select__trigger").attributes("aria-expanded")).toBe("true");

    const menu = menuEl();
    expect(menu).not.toBeNull();
    expect(menu!.id).toBe("sel-menu");
    expect(menu!.getAttribute("role")).toBe("listbox");
    expect(menu!.getAttribute("aria-label")).toBe("选择项");
    expect(menu!.parentElement).toBe(document.body);
    expect(menu!.style.width).not.toBe("");

    const options = optionEls();
    expect(options).toHaveLength(3);
    expect(options.map((el) => el.textContent?.trim())).toEqual(["Alpha", "Beta", "Gamma"]);
    expect(options[0].getAttribute("role")).toBe("option");
    expect(options[1].classList.contains("is-selected")).toBe(true);
    expect(options[1].getAttribute("aria-selected")).toBe("true");
    expect(options[1].querySelector(".app-select-check")).not.toBeNull();
    expect(options[0].classList.contains("is-selected")).toBe(false);
    expect(options[0].getAttribute("aria-selected")).toBe("false");
    expect(options[0].querySelector(".app-select-check")).toBeNull();

    options[2].click();
    await nextTick();
    expect(wrapper.emitted("update:modelValue")).toEqual([["c"]]);
    expect(menuEl()).toBeNull();
    expect(wrapper.find("button.app-select__trigger").attributes("aria-expanded")).toBe("false");

    await wrapper.setProps({ modelValue: "c" });
    expect(wrapper.find(".app-select__label").text()).toBe("Gamma");
  });

  it("emits option values as strings for numeric options", async () => {
    const wrapper = mountWithI18n(AppSelect, {
      props: { modelValue: 1, options: [{ value: 1, label: "One" }, { value: 2, label: "Two" }] },
    });
    await wrapper.find("button.app-select__trigger").trigger("click");
    await nextTick();
    optionEls()[1].click();
    expect(wrapper.emitted("update:modelValue")).toEqual([["2"]]);
  });

  it("closes on Escape, Tab, outside pointerdown and window blur", async () => {
    const wrapper = mountWithI18n(AppSelect, {
      props: { modelValue: "a", options: OPTIONS },
    });
    const trigger = wrapper.find("button.app-select__trigger");
    await trigger.trigger("click");
    expect(menuEl()).not.toBeNull();
    keydown(trigger.element, "Escape");
    await nextTick();
    expect(menuEl()).toBeNull();

    await trigger.trigger("click");
    keydown(trigger.element, "Tab");
    await nextTick();
    expect(menuEl()).toBeNull();

    await trigger.trigger("click");
    pointerdown(document.body);
    await nextTick();
    expect(menuEl()).toBeNull();

    await trigger.trigger("click");
    window.dispatchEvent(new Event("blur"));
    await nextTick();
    expect(menuEl()).toBeNull();
  });

  it("does not close on pointerdown inside trigger or menu", async () => {
    const wrapper = mountWithI18n(AppSelect, {
      props: { modelValue: "a", options: OPTIONS },
    });
    await wrapper.find("button.app-select__trigger").trigger("click");
    await nextTick();
    pointerdown(wrapper.find("button.app-select__trigger").element);
    await nextTick();
    expect(menuEl()).not.toBeNull();
    pointerdown(optionEls()[0]);
    await nextTick();
    expect(menuEl()).not.toBeNull();
  });

  it("supports keyboard navigation and selection", async () => {
    const wrapper = mountWithI18n(AppSelect, {
      props: { modelValue: "b", options: OPTIONS },
    });
    const trigger = wrapper.find("button.app-select__trigger");

    // ArrowDown on closed opens the menu and activates the selected option
    keydown(trigger.element, "ArrowDown");
    await nextTick();
    expect(menuEl()).not.toBeNull();
    expect(optionEls()[1].classList.contains("is-active")).toBe(true);

    keydown(trigger.element, "ArrowDown");
    await nextTick();
    expect(optionEls()[2].classList.contains("is-active")).toBe(true);

    keydown(trigger.element, "ArrowDown");
    await nextTick();
    expect(optionEls()[0].classList.contains("is-active")).toBe(true);

    keydown(trigger.element, "ArrowUp");
    await nextTick();
    expect(optionEls()[2].classList.contains("is-active")).toBe(true);

    keydown(trigger.element, "Home");
    await nextTick();
    expect(optionEls()[0].classList.contains("is-active")).toBe(true);

    keydown(trigger.element, "End");
    await nextTick();
    expect(optionEls()[2].classList.contains("is-active")).toBe(true);

    keydown(trigger.element, "Enter");
    await nextTick();
    expect(wrapper.emitted("update:modelValue")).toEqual([["c"]]);
    expect(menuEl()).toBeNull();
  });

  it("opens with Space or Enter and selects with Enter", async () => {
    const wrapper = mountWithI18n(AppSelect, {
      props: { modelValue: "missing", options: OPTIONS },
    });
    const trigger = wrapper.find("button.app-select__trigger");
    keydown(trigger.element, " ");
    await nextTick();
    expect(menuEl()).not.toBeNull();
    // first option is active when nothing is selected
    expect(optionEls()[0].classList.contains("is-active")).toBe(true);
    keydown(trigger.element, "Enter");
    await nextTick();
    expect(wrapper.emitted("update:modelValue")).toEqual([["a"]]);

    keydown(trigger.element, "Enter");
    await nextTick();
    expect(menuEl()).not.toBeNull();
  });

  it("restores focus to trigger after selecting an option", async () => {
    const wrapper = mountWithI18n(AppSelect, {
      props: { modelValue: "a", options: OPTIONS },
      attachTo: document.body,
    });
    const trigger = wrapper.find<HTMLButtonElement>("button.app-select__trigger");
    trigger.element.focus();
    await trigger.trigger("click");
    await nextTick();
    optionEls()[2].click();
    await nextTick();
    await nextTick();
    expect(document.activeElement).toBe(trigger.element);
  });

  it("supports disabled state and ignores interaction", async () => {
    const wrapper = mountWithI18n(AppSelect, {
      props: { modelValue: "a", options: OPTIONS, disabled: true },
    });
    expect(wrapper.find(".app-select").classes()).toContain("is-disabled");
    expect(wrapper.find("button.app-select__trigger").attributes("disabled")).toBeDefined();
    await wrapper.find("button.app-select__trigger").trigger("click");
    await nextTick();
    expect(menuEl()).toBeNull();
    keydown(wrapper.find("button.app-select__trigger").element, "ArrowDown");
    await nextTick();
    expect(menuEl()).toBeNull();
  });

  it("closes the menu when disabled changes to true", async () => {
    const wrapper = mountWithI18n(AppSelect, {
      props: { modelValue: "a", options: OPTIONS, disabled: false },
    });
    await wrapper.find("button.app-select__trigger").trigger("click");
    await nextTick();
    expect(menuEl()).not.toBeNull();
    await wrapper.setProps({ disabled: true });
    await nextTick();
    expect(menuEl()).toBeNull();
  });

  it("updates active option state when options change while open", async () => {
    const wrapper = mountWithI18n(AppSelect, {
      props: { modelValue: "a", options: OPTIONS },
    });
    await wrapper.find("button.app-select__trigger").trigger("click");
    await nextTick();
    await wrapper.setProps({ options: [{ value: "x", label: "X" }, { value: "a", label: "A" }] });
    await nextTick();
    expect(optionEls()).toHaveLength(2);
    expect(optionEls()[1].classList.contains("is-active")).toBe(true);
  });
});
