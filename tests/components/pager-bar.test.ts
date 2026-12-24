import { beforeEach, describe, expect, it } from "vitest";
import { defineComponent, h, nextTick } from "vue";
import PagerBar from "../../src/components/ui/PagerBar.vue";
import { usePageSizeOptions } from "../../src/components/ui/pager";
import { useUiStore } from "../../src/stores/ui";
import { mountWithI18n, mountWithPinia } from "./helpers";
import { translate as t } from "../../src/i18n";

function menuOptions(): HTMLButtonElement[] {
  return [...document.body.querySelectorAll<HTMLButtonElement>(".app-select-option")];
}

describe("PagerBar", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it("renders page info and prev/next buttons", () => {
    const { wrapper } = mountWithPinia(PagerBar, {
      props: {
        id: "fav-pager",
        ariaLabel: "收藏分页",
        page: 2,
        totalPages: 5,
        total: 47,
        hasPrev: true,
        hasNext: true,
      },
    });
    const root = wrapper.find(".pagination-bar");
    expect(root.attributes("id")).toBe("fav-pager");
    expect(root.attributes("aria-label")).toBe("收藏分页");
    expect(wrapper.find(".pagination-info").text()).toBe(
      t("pager.info", { page: 2, totalPages: 5, total: 47 }),
    );
    const prev = wrapper.find("button[data-action='prev-page']");
    const next = wrapper.find("button[data-action='next-page']");
    expect(prev.text()).toBe(t("pager.prev"));
    expect(next.text()).toBe(t("pager.next"));
    expect(prev.classes()).toContain("text-btn");
    expect(prev.attributes("disabled")).toBeUndefined();
    expect(next.attributes("disabled")).toBeUndefined();
    expect(wrapper.find(".pagination-size").exists()).toBe(false);
    expect(wrapper.find(".app-select").exists()).toBe(false);
  });

  it("disables prev/next according to hasPrev/hasNext", () => {
    const { wrapper } = mountWithPinia(PagerBar, {
      props: { id: "p", page: 1, totalPages: 1, total: 0, hasPrev: false, hasNext: false },
    });
    expect(wrapper.find("button[data-action='prev-page']").attributes("disabled")).toBeDefined();
    expect(wrapper.find("button[data-action='next-page']").attributes("disabled")).toBeDefined();
  });

  it("emits prev and next when enabled", async () => {
    const { wrapper } = mountWithPinia(PagerBar, {
      props: { id: "p", page: 2, totalPages: 3, total: 25, hasPrev: true, hasNext: true },
    });
    await wrapper.find("button[data-action='prev-page']").trigger("click");
    await wrapper.find("button[data-action='next-page']").trigger("click");
    expect(wrapper.emitted("prev")).toHaveLength(1);
    expect(wrapper.emitted("next")).toHaveLength(1);
  });

  it("renders page-size select when showPageSize and emits update:pageSize", async () => {
    const { wrapper } = mountWithPinia(PagerBar, {
      props: {
        id: "p",
        page: 1,
        totalPages: 2,
        total: 15,
        hasPrev: false,
        hasNext: true,
        pageSize: 20,
        showPageSize: true,
        pageSizeId: "pool-page-size",
      },
    });
    const label = wrapper.find("label.pagination-size");
    expect(label.attributes("for")).toBe("pool-page-size");
    expect(label.text()).toBe(t("pager.perPage"));
    const select = wrapper.findComponent({ name: "AppSelect" });
    expect(select.exists()).toBe(true);
    const root = wrapper.find(".app-select");
    expect(root.classes()).toEqual(expect.arrayContaining(["app-select", "is-page-size", "is-compact"]));
    const trigger = root.find("button.app-select__trigger");
    expect(trigger.attributes("id")).toBe("pool-page-size");
    expect(trigger.attributes("aria-label")).toBe(t("pager.perPageAria"));
    expect(root.find(".app-select__label").text()).toBe(t("pager.pageSizeOptionShort", { size: 20 }));

    await trigger.trigger("click");
    await nextTick();
    const options = menuOptions();
    expect(options.map((el) => el.textContent?.trim())).toEqual(
      [10, 20, 50].map((size) => t("pager.pageSizeOptionShort", { size })),
    );
    options[2].click();
    await nextTick();
    expect(wrapper.emitted("update:pageSize")).toEqual([[50]]);
  });

  it("uses long page size labels when requested", async () => {
    const { wrapper } = mountWithPinia(PagerBar, {
      props: {
        id: "p",
        page: 1,
        totalPages: 1,
        total: 1,
        hasPrev: false,
        hasNext: false,
        pageSize: 10,
        showPageSize: true,
        pageSizeLabel: "long",
      },
    });
    await wrapper.find("button.app-select__trigger").trigger("click");
    await nextTick();
    expect(menuOptions()[0].textContent?.trim()).toBe(t("pager.pageSizeOption", { size: 10 }));
  });

  it("falls back to the ui store page size and reacts to changes", async () => {
    const { wrapper } = mountWithPinia(PagerBar, {
      props: {
        id: "p",
        page: 1,
        totalPages: 1,
        total: 1,
        hasPrev: false,
        hasNext: false,
        showPageSize: true,
      },
    });
    const ui = useUiStore();
    expect(wrapper.find(".app-select__label").text()).toBe(
      t("pager.pageSizeOptionShort", { size: 10 }),
    );
    ui.pageSize = 50;
    await nextTick();
    expect(wrapper.find(".app-select__label").text()).toBe(
      t("pager.pageSizeOptionShort", { size: 50 }),
    );
    ui.pageSize = 20;
    await nextTick();
    expect(wrapper.find(".app-select__label").text()).toBe(
      t("pager.pageSizeOptionShort", { size: 20 }),
    );
  });
});

describe("usePageSizeOptions", () => {
  it("builds short and long page size option lists", () => {
    const Probe = defineComponent({
      setup() {
        const short = usePageSizeOptions();
        const long = usePageSizeOptions("long");
        return () => h("div", `${short.value.map((o) => `${o.value}:${o.label}`).join("|")}#${long.value.map((o) => `${o.value}:${o.label}`).join("|")}`);
      },
    });
    const wrapper = mountWithI18n(Probe);
    const [shortPart, longPart] = wrapper.text().split("#");
    expect(shortPart).toBe(
      [10, 20, 50].map((size) => `${size}:${t("pager.pageSizeOptionShort", { size })}`).join("|"),
    );
    expect(longPart).toBe(
      [10, 20, 50].map((size) => `${size}:${t("pager.pageSizeOption", { size })}`).join("|"),
    );
  });
});
