import { mount } from "@vue/test-utils";
import { defineComponent, h, nextTick } from "vue";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { usePdfMarkColor } from "../../../src/composables/usePdfMarkColor";
import { PDF_MARK_COLORS } from "../../../src/domain/pdfAnnotations";

function mountMarkColor() {
  let state!: ReturnType<typeof usePdfMarkColor>;
  const Wrapper = defineComponent({
    setup() {
      state = usePdfMarkColor();
      return () => h("div");
    },
  });
  const wrapper = mount(Wrapper);
  return { wrapper, state };
}

beforeEach(() => {
  window.localStorage.clear();
});

afterEach(() => {
  vi.restoreAllMocks();
});

describe("usePdfMarkColor", () => {
  it("defaults to the first palette color and builds the overlay style", () => {
    const { state, wrapper } = mountMarkColor();
    expect(state.markColor.value).toBe("#ffd84d");
    expect(state.activeMarkColor.value).toEqual(PDF_MARK_COLORS[0]);
    expect(state.overlayStyle.value).toEqual({ "--epdf-text-selection": "rgb(255 216 77 / 0.32)" });
    expect(state.colorPaletteOpen.value).toBe(false);
    wrapper.unmount();
  });

  it("restores a persisted valid color and ignores invalid stored values", () => {
    window.localStorage.setItem("dailypaper.pdfMarkColor", "#71b7ff");
    const first = mountMarkColor();
    expect(first.state.markColor.value).toBe("#71b7ff");
    expect(first.state.activeMarkColor.value.colorKey).toBe("blue");
    expect(first.state.overlayStyle.value["--epdf-text-selection"]).toBe("rgb(113 183 255 / 0.32)");
    first.wrapper.unmount();

    window.localStorage.setItem("dailypaper.pdfMarkColor", "#000000");
    const second = mountMarkColor();
    expect(second.state.markColor.value).toBe("#ffd84d");
    second.wrapper.unmount();
  });

  it("selects valid colors, persists them and ignores unknown colors", () => {
    const { state, wrapper } = mountMarkColor();
    state.chooseMarkColor("#ff8fb3");
    expect(state.markColor.value).toBe("#ff8fb3");
    expect(window.localStorage.getItem("dailypaper.pdfMarkColor")).toBe("#ff8fb3");
    expect(state.colorPaletteOpen.value).toBe(false);

    state.chooseMarkColor("#000000");
    expect(state.markColor.value).toBe("#ff8fb3");
    expect(window.localStorage.getItem("dailypaper.pdfMarkColor")).toBe("#ff8fb3");
    wrapper.unmount();
  });

  it("toggles and positions the palette based on the trigger position", () => {
    const { state, wrapper } = mountMarkColor();
    const trigger = document.createElement("button");
    document.body.appendChild(trigger);
    trigger.getBoundingClientRect = () => ({ top: 10 } as DOMRect);
    state.colorTriggerRef.value = trigger;

    state.onColorTriggerClick({ detail: 0 } as MouseEvent);
    expect(state.colorPaletteOpen.value).toBe(true);
    expect(state.colorPaletteBelow.value).toBe(true);

    state.onColorTriggerClick({ detail: 0 } as MouseEvent);
    expect(state.colorPaletteOpen.value).toBe(false);

    trigger.getBoundingClientRect = () => ({ top: 120 } as DOMRect);
    state.onColorTriggerClick({ detail: 0 } as MouseEvent);
    expect(state.colorPaletteOpen.value).toBe(true);
    expect(state.colorPaletteBelow.value).toBe(false);
    wrapper.unmount();
  });

  it("opens the palette on hover-capable pointer clicks instead of toggling closed", () => {
    vi.spyOn(window, "matchMedia").mockReturnValue({ matches: true } as MediaQueryList);
    const { state, wrapper } = mountMarkColor();
    state.onColorTriggerClick({ detail: 1 } as MouseEvent);
    expect(state.colorPaletteOpen.value).toBe(true);
    state.onColorTriggerClick({ detail: 1 } as MouseEvent);
    expect(state.colorPaletteOpen.value).toBe(true);
    wrapper.unmount();
  });

  it("handles pointer enter/leave only for mouse pointers", () => {
    const { state, wrapper } = mountMarkColor();
    state.onColorPickerPointerEnter({ pointerType: "touch" } as PointerEvent);
    expect(state.colorPaletteOpen.value).toBe(false);
    state.onColorPickerPointerEnter({ pointerType: "mouse" } as PointerEvent);
    expect(state.colorPaletteOpen.value).toBe(true);

    state.onColorPickerPointerLeave({ pointerType: "mouse" } as PointerEvent);
    expect(state.colorPaletteOpen.value).toBe(false);
    state.onColorPickerPointerEnter({ pointerType: "mouse" } as PointerEvent);
    state.onColorPickerPointerLeave({ pointerType: "touch" } as PointerEvent);
    expect(state.colorPaletteOpen.value).toBe(true);
    wrapper.unmount();
  });

  it("closes the palette on focus out unless focus stays inside the picker", () => {
    const { state, wrapper } = mountMarkColor();
    const picker = document.createElement("div");
    const inside = document.createElement("button");
    picker.appendChild(inside);
    document.body.appendChild(picker);
    state.colorPickerRef.value = picker;
    state.colorTriggerRef.value = document.createElement("button");
    document.body.appendChild(state.colorTriggerRef.value);

    state.onColorTriggerClick({ detail: 0 } as MouseEvent);
    expect(state.colorPaletteOpen.value).toBe(true);
    state.onColorPickerFocusOut({ relatedTarget: inside } as unknown as FocusEvent);
    expect(state.colorPaletteOpen.value).toBe(true);

    state.onColorPickerFocusOut({ relatedTarget: null } as unknown as FocusEvent);
    expect(state.colorPaletteOpen.value).toBe(false);
    wrapper.unmount();
  });

  it("closes on Escape and restores focus to the trigger", async () => {
    const { state, wrapper } = mountMarkColor();
    const trigger = document.createElement("button");
    document.body.appendChild(trigger);
    state.colorTriggerRef.value = trigger;
    state.onColorTriggerClick({ detail: 0 } as MouseEvent);

    const otherEvent = new KeyboardEvent("keydown", { key: "Enter", cancelable: true });
    state.onColorPickerKeydown(otherEvent);
    expect(state.colorPaletteOpen.value).toBe(true);

    const escape = new KeyboardEvent("keydown", { key: "Escape", cancelable: true });
    const preventDefault = vi.spyOn(escape, "preventDefault");
    const stopPropagation = vi.spyOn(escape, "stopPropagation");
    state.onColorPickerKeydown(escape);
    expect(preventDefault).toHaveBeenCalled();
    expect(stopPropagation).toHaveBeenCalled();
    expect(state.colorPaletteOpen.value).toBe(false);
    await nextTick();
    await nextTick();
    expect(document.activeElement).toBe(trigger);
    wrapper.unmount();
  });

  it("ignores Escape when the palette is closed", () => {
    const { state, wrapper } = mountMarkColor();
    const escape = new KeyboardEvent("keydown", { key: "Escape", cancelable: true });
    const preventDefault = vi.spyOn(escape, "preventDefault");
    state.onColorPickerKeydown(escape);
    expect(preventDefault).not.toHaveBeenCalled();
    wrapper.unmount();
  });

  it("closes when clicking outside the picker and stays open for inside clicks", () => {
    const { state, wrapper } = mountMarkColor();
    const picker = document.createElement("div");
    const inside = document.createElement("button");
    picker.appendChild(inside);
    document.body.appendChild(picker);
    state.colorPickerRef.value = picker;
    state.onColorTriggerClick({ detail: 0 } as MouseEvent);
    expect(state.colorPaletteOpen.value).toBe(true);

    inside.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    expect(state.colorPaletteOpen.value).toBe(true);

    document.body.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    expect(state.colorPaletteOpen.value).toBe(false);
    wrapper.unmount();
  });

  it("removes the document pointerdown listener on unmount", () => {
    const { state, wrapper } = mountMarkColor();
    state.onColorTriggerClick({ detail: 0 } as MouseEvent);
    wrapper.unmount();
    expect(state.colorPaletteOpen.value).toBe(true);
    document.body.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    expect(state.colorPaletteOpen.value).toBe(true);
  });
});
