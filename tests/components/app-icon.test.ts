import { describe, expect, it, vi } from "vitest";
import AppIcon from "../../src/components/ui/AppIcon.vue";
import IconButton from "../../src/components/ui/IconButton.vue";
import FlowerIcon from "../../src/components/ui/FlowerIcon.vue";
import { mountWithI18n } from "./helpers";

describe("AppIcon", () => {
  it("renders inline svg markup and is decorative by default", () => {
    const wrapper = mountWithI18n(AppIcon, { props: { name: "x" } });
    const root = wrapper.find("span.icon-svg");
    expect(root.exists()).toBe(true);
    expect(root.attributes("aria-hidden")).toBe("true");
    expect(root.attributes("role")).toBeUndefined();
    expect(root.attributes("aria-label")).toBeUndefined();
    expect(root.classes()).not.toContain("is-spinning");
    expect(root.classes()).not.toContain("is-expanded");
    expect(root.find("svg").exists()).toBe(true);
  });

  it("exposes role img and aria-label when not decorative", () => {
    const wrapper = mountWithI18n(AppIcon, {
      props: { name: "info", decorative: false, label: "信息" },
    });
    const root = wrapper.find("span.icon-svg");
    expect(root.attributes("aria-hidden")).toBeUndefined();
    expect(root.attributes("role")).toBe("img");
    expect(root.attributes("aria-label")).toBe("信息");
  });

  it("renders different svg markup per icon name", () => {
    const x = mountWithI18n(AppIcon, { props: { name: "x" } }).find("span.icon-svg").html();
    const info = mountWithI18n(AppIcon, { props: { name: "info" } }).find("span.icon-svg").html();
    expect(x).not.toBe(info);
  });

  it("applies spinning and expanded classes", () => {
    const wrapper = mountWithI18n(AppIcon, {
      props: { name: "loader-circle", spinning: true, expanded: true },
    });
    expect(wrapper.find("span.icon-svg").classes()).toEqual(
      expect.arrayContaining(["icon-svg", "is-spinning", "is-expanded"]),
    );
  });
});

describe("IconButton", () => {
  it("renders a button with icon, label, tooltip and active/disabled states", () => {
    const wrapper = mountWithI18n(IconButton, {
      props: { icon: "x", label: "关闭", tooltip: "关闭面板", active: true },
    });
    const button = wrapper.find("button");
    expect(button.attributes("type")).toBe("button");
    expect(button.classes()).toEqual(expect.arrayContaining(["icon-btn", "is-active"]));
    expect(button.attributes("aria-label")).toBe("关闭");
    expect(button.attributes("data-tooltip")).toBe("关闭面板");
    expect(button.find("span.icon-svg").exists()).toBe(true);
    expect(button.attributes("disabled")).toBeUndefined();
  });

  it("forwards attrs, merges class and emits click", async () => {
    const onClick = vi.fn();
    const wrapper = mountWithI18n(IconButton, {
      props: { icon: "check", label: "保存", active: true, disabled: true },
      attrs: {
        onClick,
        id: "save-btn",
        "data-action": "save",
        class: "icon-color-save extra",
        "aria-pressed": "true",
      },
    });
    const button = wrapper.find("button");
    expect(button.attributes("id")).toBe("save-btn");
    expect(button.attributes("data-action")).toBe("save");
    expect(button.attributes("aria-pressed")).toBe("true");
    expect(button.attributes("disabled")).toBeDefined();
    expect(button.classes()).toEqual(
      expect.arrayContaining(["icon-btn", "is-active", "icon-color-save", "extra"]),
    );
  });

  it("calls attrs click handler when enabled", async () => {
    const onClick = vi.fn();
    const wrapper = mountWithI18n(IconButton, {
      props: { icon: "copy", label: "复制" },
      attrs: { onClick },
    });
    await wrapper.find("button").trigger("click");
    expect(onClick).toHaveBeenCalledTimes(1);
  });

  it("renders default slot instead of icon when provided", () => {
    const wrapper = mountWithI18n(IconButton, {
      props: { icon: "x", label: "自定义" },
      slots: { default: "<span class=\"custom\">C</span>" },
    });
    expect(wrapper.find(".custom").text()).toBe("C");
    expect(wrapper.find(".icon-svg").exists()).toBe(false);
  });

  it("renders empty button without icon prop", () => {
    const wrapper = mountWithI18n(IconButton);
    expect(wrapper.find("button").exists()).toBe(true);
    expect(wrapper.find(".icon-svg").exists()).toBe(false);
  });
});

describe("FlowerIcon", () => {
  it("renders five petals and a center with decorative svg attributes", () => {
    const wrapper = mountWithI18n(FlowerIcon);
    const svg = wrapper.find("svg");
    expect(svg.classes()).toContain("flower-icon");
    expect(svg.attributes("viewBox")).toBe("0 0 24 24");
    expect(svg.attributes("aria-hidden")).toBe("true");
    expect(svg.attributes("focusable")).toBe("false");
    expect(wrapper.findAll("ellipse.flower-petal")).toHaveLength(5);
    expect(wrapper.findAll("circle.flower-center")).toHaveLength(1);
  });
});
