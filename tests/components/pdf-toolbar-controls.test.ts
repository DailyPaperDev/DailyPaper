import { describe, expect, it } from "vitest";
import PdfToolbarControls from "../../src/components/paper/PdfToolbarControls.vue";
import { mountWithI18n } from "./helpers";
import { translate as t } from "../../src/i18n";

function mountControls(props: Record<string, unknown> = {}) {
  return mountWithI18n(PdfToolbarControls, {
    props: {
      notesOpen: false,
      infoOpen: false,
      movingWindow: false,
      windowStandalone: false,
      canToggleWindow: true,
      ...props,
    },
  });
}

describe("PdfToolbarControls", () => {
  it("renders toolbar with three icon buttons and active/aria states", () => {
    const wrapper = mountControls({ notesOpen: true, infoOpen: false });
    const toolbar = wrapper.find("[role='toolbar']");
    expect(toolbar.exists()).toBe(true);
    expect(toolbar.classes()).toContain("pdf-overlay-tools");
    expect(toolbar.attributes("aria-label")).toBe(t("pdfToolbar.toolbarAria"));
    expect(wrapper.findAll("button")).toHaveLength(3);

    const notes = wrapper.find<HTMLButtonElement>("#pdf-notes-toggle");
    expect(notes.exists()).toBe(true);
    expect(notes.classes()).toEqual(expect.arrayContaining(["pdf-tool-btn", "pdf-icon-btn", "is-active"]));
    expect(notes.attributes("aria-controls")).toBe("pdf-notes-panel");
    expect(notes.attributes("aria-expanded")).toBe("true");
    expect(notes.attributes("aria-label")).toBe(t("pdfToolbar.notes"));
    expect(notes.attributes("data-tooltip")).toBe(t("pdfToolbar.notes"));
    expect(notes.find("span.icon-svg").exists()).toBe(true);

    const info = wrapper.find<HTMLButtonElement>("#pdf-info-btn");
    expect(info.exists()).toBe(true);
    expect(info.classes()).not.toContain("is-active");
    expect(info.attributes("aria-controls")).toBe("pdf-metadata-panel");
    expect(info.attributes("aria-expanded")).toBe("false");
    expect(info.attributes("aria-label")).toBe(t("pdfToolbar.metadata"));
    expect(info.attributes("data-tooltip")).toBe(t("pdfToolbar.metadataTip"));

    const windowButton = wrapper.find<HTMLButtonElement>("#pdf-window-toggle");
    expect(windowButton.exists()).toBe(true);
    expect(windowButton.classes()).not.toContain("is-active");
    expect(windowButton.attributes("disabled")).toBeUndefined();
    expect(windowButton.attributes("aria-label")).toBe(t("pdfToolbar.detachWindow"));
    expect(windowButton.attributes("data-tooltip")).toBe(t("pdfToolbar.detachWindow"));
  });

  it("emits toggle events for each button", async () => {
    const wrapper = mountControls();
    await wrapper.find("#pdf-notes-toggle").trigger("click");
    await wrapper.find("#pdf-window-toggle").trigger("click");
    await wrapper.find("#pdf-info-btn").trigger("click");
    expect(wrapper.emitted("toggle-notes")).toHaveLength(1);
    expect(wrapper.emitted("toggle-window")).toHaveLength(1);
    expect(wrapper.emitted("toggle-info")).toHaveLength(1);
  });

  it("uses restore label in standalone mode and disables window toggle when moving or unavailable", async () => {
    const wrapper = mountControls({ windowStandalone: true });
    const windowButton = wrapper.find("#pdf-window-toggle");
    expect(windowButton.attributes("aria-label")).toBe(t("pdfToolbar.restoreMain"));
    expect(windowButton.attributes("data-tooltip")).toBe(t("pdfToolbar.restoreMain"));

    await wrapper.setProps({ movingWindow: true });
    expect(wrapper.find("#pdf-window-toggle").attributes("disabled")).toBeDefined();
    await wrapper.find("#pdf-window-toggle").trigger("click");
    expect(wrapper.emitted("toggle-window")).toBeUndefined();

    await wrapper.setProps({ movingWindow: false, canToggleWindow: false });
    expect(wrapper.find("#pdf-window-toggle").attributes("disabled")).toBeDefined();
    await wrapper.find("#pdf-window-toggle").trigger("click");
    expect(wrapper.emitted("toggle-window")).toBeUndefined();

    await wrapper.setProps({ canToggleWindow: true });
    await wrapper.find("#pdf-window-toggle").trigger("click");
    expect(wrapper.emitted("toggle-window")).toHaveLength(1);
  });

  it("omits DOM ids and aria-controls when inactive", () => {
    const wrapper = mountControls({ active: false, notesOpen: true, infoOpen: true });
    expect(wrapper.find("#pdf-notes-toggle").exists()).toBe(false);
    expect(wrapper.find("#pdf-window-toggle").exists()).toBe(false);
    expect(wrapper.find("#pdf-info-btn").exists()).toBe(false);
    const notes = wrapper.findAll("button")[0];
    expect(notes.attributes("id")).toBeUndefined();
    expect(notes.attributes("aria-controls")).toBeUndefined();
    expect(notes.attributes("aria-expanded")).toBe("true");
    expect(notes.classes()).toContain("is-active");
    const info = wrapper.findAll("button")[2];
    expect(info.attributes("id")).toBeUndefined();
    expect(info.attributes("aria-controls")).toBeUndefined();
    expect(info.classes()).toContain("is-active");
  });
});
