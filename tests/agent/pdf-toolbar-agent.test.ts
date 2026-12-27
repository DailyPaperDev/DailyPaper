import { describe, expect, it } from "vitest";
import PdfToolbarControls from "../../src/components/paper/PdfToolbarControls.vue";
import { mountWithI18n } from "../components/helpers";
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

describe("PdfToolbarControls Agent integration", () => {
  it("renders the Agent toggle only when enabled", () => {
    expect(mountControls().find("#pdf-agent-toggle").exists()).toBe(false);

    const wrapper = mountControls({ agentEnabled: true, agentOpen: false });
    expect(wrapper.findAll("button")).toHaveLength(4);
    const toggle = wrapper.find<HTMLButtonElement>("#pdf-agent-toggle");
    expect(toggle.exists()).toBe(true);
    expect(toggle.classes()).not.toContain("is-active");
    expect(toggle.attributes("aria-controls")).toBe("pdf-agent-panel");
    expect(toggle.attributes("aria-expanded")).toBe("false");
    expect(toggle.attributes("aria-label")).toBe(t("agent.ui.sidebarExpand"));
    expect(toggle.attributes("data-tooltip")).toBe(t("agent.ui.sidebarExpand"));
    expect(toggle.find("span.icon-svg").exists()).toBe(true);
  });

  it("reflects open state and emits toggle-agent", async () => {
    const wrapper = mountControls({ agentEnabled: true, agentOpen: false });
    await wrapper.find("#pdf-agent-toggle").trigger("click");
    expect(wrapper.emitted("toggle-agent")).toHaveLength(1);

    await wrapper.setProps({ agentOpen: true });
    const toggle = wrapper.find("#pdf-agent-toggle");
    expect(toggle.classes()).toContain("is-active");
    expect(toggle.attributes("aria-expanded")).toBe("true");
    expect(toggle.attributes("aria-label")).toBe(t("agent.ui.sidebarCollapse"));
    expect(toggle.attributes("data-tooltip")).toBe(t("agent.ui.sidebarCollapse"));
  });

  it("omits DOM ids for inactive instances while preserving expanded state", () => {
    const wrapper = mountControls({ active: false, agentEnabled: true, agentOpen: true });
    const toggle = wrapper.find("#pdf-agent-toggle");
    expect(toggle.exists()).toBe(false);
    const button = wrapper.findAll("button")[3];
    expect(button.attributes("id")).toBeUndefined();
    expect(button.attributes("aria-controls")).toBeUndefined();
    expect(button.attributes("aria-expanded")).toBe("true");
    expect(button.classes()).toContain("is-active");
  });
});
