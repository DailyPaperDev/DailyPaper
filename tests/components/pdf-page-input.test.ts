import { describe, expect, it } from "vitest";
import { nextTick } from "vue";
import PdfPageInput from "../../src/components/paper/PdfPageInput.vue";
import { mountWithI18n } from "./helpers";
import { translate as t } from "../../src/i18n";

function mountInput(props: Record<string, unknown> = {}) {
  const wrapper = mountWithI18n(PdfPageInput, {
    props: { page: 3, pageCount: 12, ready: true, ...props },
    attachTo: document.body,
  });
  return { wrapper, input: wrapper.find<HTMLInputElement>("input.pdf-page-input") };
}

describe("PdfPageInput", () => {
  it("renders ready state with group, input and total labels", () => {
    const { wrapper, input } = mountInput();
    const root = wrapper.find(".pdf-page-status");
    expect(root.attributes("id")).toBe("pdf-page-status");
    expect(root.attributes("role")).toBe("group");
    expect(root.attributes("aria-label")).toBe(t("pdfPageInput.groupAria"));
    expect(input.attributes("type")).toBe("text");
    expect(input.attributes("inputmode")).toBe("numeric");
    expect(input.attributes("pattern")).toBe("[0-9]*");
    expect(input.attributes("maxlength")).toBe("7");
    expect(input.element.value).toBe("3");
    expect(input.attributes("disabled")).toBeUndefined();
    expect(input.attributes("aria-label")).toBe(
      t("pdfPageInput.inputAriaReady", { page: 3, pageCount: 12 }),
    );
    expect(wrapper.find(".pdf-page-total").text()).toBe("/ 12");
  });

  it("renders fallback when not ready or page count is zero", async () => {
    const { wrapper, input } = mountInput({ page: 3, pageCount: 12, ready: false });
    expect(input.attributes("disabled")).toBeDefined();
    expect(input.element.value).toBe("");
    expect(input.attributes("aria-label")).toBe(t("pdfPageInput.inputAriaFallback"));
    expect(wrapper.find(".pdf-page-total").text()).toBe("/ …");

    await wrapper.setProps({ ready: true, pageCount: 0 });
    expect(input.attributes("disabled")).toBeDefined();
    expect(wrapper.find(".pdf-page-total").text()).toBe("/ 0");
  });

  it("omits id when inactive", () => {
    const { wrapper } = mountInput({ active: false });
    expect(wrapper.find(".pdf-page-status").attributes("id")).toBeUndefined();
  });

  it("updates draft when page or ready props change", async () => {
    const { wrapper, input } = mountInput();
    await wrapper.setProps({ page: 8 });
    await nextTick();
    expect(input.element.value).toBe("8");
    await wrapper.setProps({ ready: false });
    await nextTick();
    expect(input.element.value).toBe("");
  });

  it("focus refreshes draft from current page and selects input text", async () => {
    const { wrapper, input } = mountInput();
    const el = input.element;
    el.focus();
    await wrapper.find("input").trigger("focus");
    await nextTick();
    expect(el.value).toBe("3");
    expect(document.activeElement).toBe(el);
    expect(el.selectionStart).toBe(0);
    expect(el.selectionEnd).toBe(1);
  });

  it("commits page on Enter, clamps to page count and ignores unchanged pages", async () => {
    const { wrapper, input } = mountInput();
    input.element.focus();
    await input.setValue("5");
    await input.trigger("keydown", { key: "Enter" });
    expect(wrapper.emitted("go")).toEqual([[5]]);
    expect(input.element.value).toBe("5");

    await wrapper.setProps({ page: 5 });
    await input.setValue("5");
    await input.trigger("keydown", { key: "Enter" });
    expect(wrapper.emitted("go")).toHaveLength(1);

    await input.setValue("99");
    await input.trigger("keydown", { key: "Enter" });
    expect(wrapper.emitted("go")?.[1]).toEqual([12]);
    await nextTick();
    expect(input.element.value).toBe("12");

    await input.setValue("1");
    await input.trigger("keydown", { key: "Enter" });
    expect(wrapper.emitted("go")?.[2]).toEqual([1]);
  });

  it("restores current page for invalid or non-positive input on Enter", async () => {
    const { wrapper, input } = mountInput({ page: 3 });
    for (const raw of ["abc", "0", "-2", "2.5", "", "  "]) {
      await input.setValue(raw);
      await input.trigger("keydown", { key: "Enter" });
      expect(wrapper.emitted("go")).toBeUndefined();
      await nextTick();
      expect(input.element.value).toBe("3");
    }
  });

  it("commits on blur and clears draft when not ready", async () => {
    const { wrapper, input } = mountInput();
    input.element.focus();
    await input.setValue("7");
    input.element.blur();
    await nextTick();
    expect(wrapper.emitted("go")).toEqual([[7]]);
    expect(document.activeElement).not.toBe(input.element);

    await wrapper.setProps({ ready: false });
    await nextTick();
    expect(input.element.value).toBe("");
  });

  it("does not emit when pageCount is zero on blur", async () => {
    const { wrapper, input } = mountInput({ pageCount: 0 });
    expect(input.attributes("disabled")).toBeDefined();
    input.element.dispatchEvent(new Event("blur"));
    await nextTick();
    expect(wrapper.emitted("go")).toBeUndefined();
    expect(input.element.value).toBe("");
  });

  it("Escape restores current page, blurs and stops propagation", async () => {
    const { wrapper, input } = mountInput();
    const bubbled: Event[] = [];
    const listener = (event: Event) => bubbled.push(event);
    document.addEventListener("keydown", listener);
    try {
      input.element.focus();
      await input.setValue("9");
      const event = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
      input.element.dispatchEvent(event);
      expect(event.defaultPrevented).toBe(true);
      expect(bubbled).toHaveLength(0);
      expect(wrapper.emitted("go")).toBeUndefined();
      await nextTick();
      expect(input.element.value).toBe("3");
      expect(document.activeElement).not.toBe(input.element);
    } finally {
      document.removeEventListener("keydown", listener);
    }
  });
});
