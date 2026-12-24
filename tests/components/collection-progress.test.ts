import { describe, expect, it } from "vitest";
import CollectionProgress from "../../src/components/ui/CollectionProgress.vue";
import { mountWithI18n } from "./helpers";

describe("CollectionProgress", () => {
  it("renders inline progress with meta, progressbar and sources", () => {
    const wrapper = mountWithI18n(CollectionProgress, {
      props: {
        percent: 42,
        message: "正在采集论文",
        ariaLabel: "采集进度",
        sources: [
          { source: "pubmed", status: "running", message: "第 1 页" },
          { source: "biorxiv", status: "failed", message: "网络超时" },
          { source: "europepmc", status: "done", message: "完成" },
          { source: "pending-src", status: "pending", message: "等待中" },
        ],
      },
    });
    const root = wrapper.find(".collection-progress");
    expect(root.exists()).toBe(true);
    expect(root.attributes("role")).toBe("status");
    expect(root.attributes("aria-live")).toBe("polite");
    expect(wrapper.find(".progress-meta span").text()).toBe("正在采集论文");
    expect(wrapper.find(".progress-meta strong").text()).toBe("42%");

    const bar = wrapper.find("[role='progressbar']");
    expect(bar.attributes("aria-label")).toBe("采集进度");
    expect(bar.attributes("aria-valuemin")).toBe("0");
    expect(bar.attributes("aria-valuemax")).toBe("100");
    expect(bar.attributes("aria-valuenow")).toBe("42");
    expect(wrapper.find(".progress-fill").attributes("style")).toContain("width: 42%");

    const items = wrapper.findAll(".progress-sources li");
    expect(items).toHaveLength(4);
    expect(items[0].classes()).toContain("is-running");
    expect(items[0].findAll("span").map((s) => s.text())).toEqual(["pubmed", "第 1 页"]);
    expect(items[1].classes()).toContain("is-failed");
    expect(items[1].findAll("span").map((s) => s.text())).toEqual(["biorxiv", "网络超时"]);
    expect(items[2].classes()).toContain("is-done");
    expect(items[3].classes()).toContain("is-pending");
  });

  it("renders banner variant classes", () => {
    const wrapper = mountWithI18n(CollectionProgress, {
      props: { percent: 100, message: "完成", variant: "banner" },
    });
    const root = wrapper.find(".collection-banner");
    expect(root.exists()).toBe(true);
    expect(root.classes()).toEqual(expect.arrayContaining(["page-width", "collection-banner"]));
    expect(wrapper.find(".collection-progress").exists()).toBe(false);
    expect(wrapper.find(".progress-meta strong").text()).toBe("100%");
    expect(wrapper.find(".progress-sources").exists()).toBe(false);
    expect(wrapper.find("[role='progressbar']").attributes("aria-label")).toBeUndefined();
  });

  it("omits source list when sources is empty", () => {
    const wrapper = mountWithI18n(CollectionProgress, {
      props: { percent: 0, message: "待开始", sources: [] },
    });
    expect(wrapper.find(".progress-sources").exists()).toBe(false);
    expect(wrapper.find(".progress-fill").attributes("style")).toContain("width: 0%");
  });
});
