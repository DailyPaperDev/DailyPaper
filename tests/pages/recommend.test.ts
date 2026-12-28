import "./setup-mocks";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { enableAutoUnmount } from "@vue/test-utils";
import RecommendPage from "../../src/pages/RecommendPage.vue";
import AppSelect from "../../src/components/ui/AppSelect.vue";
import { translate as t } from "../../src/i18n";
import { useCollectorStore } from "../../src/stores/collector";
import { useUiStore } from "../../src/stores/ui";
import {
  collectorStatusFixture,
  poolResponseFixture,
  recommendationResponseFixture,
  samplePaper,
} from "./fixtures";
import {
  mountPage,
  resetPageTestState,
  settle,
} from "./helpers";
import {
  invocationsOf,
  setInvokeHandler,
  setInvokeHandlers,
} from "./mocks";

enableAutoUnmount(afterEach);

const pagePaper = (id: string, title: string, extra: Record<string, unknown> = {}) =>
  samplePaper({ id, title, shortTitle: title, ...extra });

function setupHandlers(options: {
  recommend?: () => unknown;
  pool?: (args: Record<string, unknown>) => unknown;
  collector?: unknown;
} = {}) {
  setInvokeHandlers({
    get_collector_status: () => options.collector ?? collectorStatusFixture(),
    get_recommendations_page: options.recommend
      ?? (() => recommendationResponseFixture({
        total: 24,
        totalPages: 3,
        sections: [
          { key: "today", title: "", items: [pagePaper("rec-1", "Today Paper One")] },
          { key: "others", title: "", items: [pagePaper("rec-2", "Older Paper Two")] },
        ],
      })),
    get_pool_page: options.pool ?? (() => poolResponseFixture()),
  });
}

beforeEach(() => {
  resetPageTestState();
  setupHandlers();
});

describe("RecommendPage", () => {
  it("renders the recommendation header, tools, grouped paper cards and pagination", async () => {
    const { wrapper, pinia } = await mountPage(RecommendPage, {
      route: { name: "recommend" },
      settleRounds: 6,
    });

    const root = wrapper.find("#recommend-view.tab-view");
    expect(root.exists()).toBe(true);
    expect(root.attributes("aria-label")).toBe(t("recommend.aria"));
    expect(wrapper.find(".view-head.recommend-head").exists()).toBe(true);
    expect(wrapper.find("#recommend-title").text()).toBe(
      t("recommend.titleWithDate", { date: "2026-06-01" }),
    );
    expect(wrapper.find(".recommend-view-switch").attributes("role")).toBe("tablist");
    const viewButtons = wrapper.findAll(".recommend-view-btn");
    expect(viewButtons.map((button) => button.attributes("data-view"))).toEqual(["recommend", "pool"]);
    expect(viewButtons[0].classes()).toContain("is-active");
    expect(viewButtons[0].attributes("aria-selected")).toBe("true");
    expect(viewButtons[1].attributes("aria-selected")).toBe("false");

    expect(wrapper.find(".view-tools.recommend-tools").exists()).toBe(true);
    expect(wrapper.find("#daily-date-select").exists()).toBe(true);
    expect(wrapper.find("#recommend-page-size").exists()).toBe(true);

    const pagination = wrapper.find("#recommend-pagination");
    expect(pagination.exists()).toBe(true);
    expect(pagination.attributes("aria-label")).toBe(t("recommend.paginationAria"));
    expect(pagination.find(".pagination-info").text()).toBe(
      t("pager.info", { page: 1, totalPages: 3, total: 24 }),
    );
    expect(pagination.find('[data-action="prev-page"]').attributes("disabled")).toBeDefined();
    expect(pagination.find('[data-action="next-page"]').attributes("disabled")).toBeUndefined();

    const groups = wrapper.find("#recommend-list.recommend-groups");
    expect(groups.exists()).toBe(true);
    expect(groups.attributes("hidden")).toBeUndefined();
    expect(groups.findAll(".recommend-group .rec-group-title").map((node) => node.text())).toEqual([
      t("recommend.groupToday"),
      t("recommend.groupOthers"),
    ]);
    expect(groups.findAll(".paper-entry").map((node) => node.attributes("data-paper-id"))).toEqual([
      "rec-1",
      "rec-2",
    ]);
    expect(wrapper.find("#recommend-empty").attributes("hidden")).toBeDefined();

    // Mocked IPC received the expected paging query.
    const calls = invocationsOf("get_recommendations_page");
    expect(calls.length).toBeGreaterThan(0);
    expect(calls[0].args).toMatchObject({ page: 1, pageSize: 10, date: null, showHidden: false });
    expect(useUiStore(pinia).currentPage).toBe("recommend");
  });

  it("hydrates date, page and page size from the URL and keeps URL canonical", async () => {
    setInvokeHandler("get_recommendations_page", () => recommendationResponseFixture({
      date: "2026-05-31",
      page: 2,
      pageSize: 20,
      total: 45,
      totalPages: 3,
      record: { date: "2026-05-31", recommendedIds: ["rec-1"], completed: true },
      sections: [{ key: "today", title: "", items: [pagePaper("rec-1", "Page Two Paper")] }],
    }));

    const { wrapper, pinia, router } = await mountPage(RecommendPage, {
      route: {
        name: "recommend",
        query: { date: "2026-05-31", page: "2", pageSize: "20" },
      },
      settleRounds: 6,
    });

    const calls = invocationsOf("get_recommendations_page");
    expect(calls.at(-1)?.args).toMatchObject({
      date: "2026-05-31",
      page: 2,
      pageSize: 20,
    });
    expect(useUiStore(pinia).pageSize).toBe(20);
    expect(wrapper.find("#recommend-title").text()).toBe(
      t("recommend.titleWithDate", { date: "2026-05-31" }),
    );
    expect(wrapper.find("#recommend-pagination .pagination-info").text()).toBe(
      t("pager.info", { page: 2, totalPages: 3, total: 45 }),
    );
    expect(router.currentRoute.value.query).toMatchObject({
      date: "2026-05-31",
      page: "2",
      pageSize: "20",
    });
  });

  it("uses visible counts rather than raw pool counts for date option labels", async () => {
    setInvokeHandler("get_recommendations_page", () => recommendationResponseFixture({
      total: 2,
      totalPages: 1,
      records: [
        { date: "2026-06-01", poolCount: 3, visibleCount: 2 },
        { date: "2026-05-31", poolCount: 4, visibleCount: 1 },
      ],
    }));
    const { wrapper } = await mountPage(RecommendPage, {
      route: { name: "recommend" },
      settleRounds: 6,
    });
    const dateSelect = wrapper
      .findAllComponents(AppSelect)
      .find((component) => component.props("id") === "daily-date-select");
    expect(dateSelect).toBeTruthy();
    expect(dateSelect!.props("options")).toEqual([
      { value: "2026-06-01", label: t("recommend.dateOption", { date: "2026-06-01", count: 2 }) },
      { value: "2026-05-31", label: t("recommend.dateOption", { date: "2026-05-31", count: 1 }) },
    ]);
    expect(wrapper.find("#recommend-pagination .pagination-info").text()).toBe(
      t("pager.info", { page: 1, totalPages: 1, total: 2 }),
    );
  });

  it("switches between recommendation and pool views through the URL query", async () => {
    const { wrapper, router } = await mountPage(RecommendPage, {
      route: { name: "recommend" },
      settleRounds: 6,
    });

    await wrapper.find('[data-view="pool"]').trigger("click");
    await settle(6);

    expect(router.currentRoute.value).toMatchObject({
      name: "recommend",
      query: expect.objectContaining({ view: "pool" }),
    });
    expect(wrapper.find("#recommend-title").text()).toBe(t("pool.title"));
    expect(wrapper.find(".recommend-subtitle").text()).toBe(t("recommend.poolSubtitle"));
    expect(wrapper.find('[data-view="pool"]').classes()).toContain("is-active");
    expect(wrapper.find('[data-view="pool"]').attributes("aria-selected")).toBe("true");
    expect(wrapper.find("#pool-view").exists()).toBe(true);
    expect(wrapper.find(".controls #search-input").exists()).toBe(true);
    expect(wrapper.find("#archive-pagination").exists()).toBe(true);
    expect(wrapper.find("#paper-list .paper-entry[data-paper-id='pool-paper-1']").exists()).toBe(true);
    expect(wrapper.find("#recommend-pagination").exists()).toBe(false);
    expect(invocationsOf("get_pool_page").length).toBeGreaterThan(0);

    await wrapper.find('[data-view="recommend"]').trigger("click");
    await settle(6);

    expect(router.currentRoute.value.query.view).toBeUndefined();
    expect(wrapper.find("#recommend-title").text()).toBe(
      t("recommend.titleWithDate", { date: "2026-06-01" }),
    );
    expect(wrapper.find("#pool-view").exists()).toBe(false);
    expect(wrapper.find("#recommend-pagination").exists()).toBe(true);
  });

  it("starts directly in the pool view when the URL has view=pool", async () => {
    setInvokeHandler("get_pool_page", () => poolResponseFixture({
      date: "2026-06-02",
      query: "cancer",
      items: [pagePaper("pool-2", "Pool Paper Two")],
      total: 1,
    }));
    const { wrapper } = await mountPage(RecommendPage, {
      route: { name: "recommend", query: { view: "pool", poolDate: "2026-06-02", q: "cancer" } },
      settleRounds: 6,
    });

    expect(wrapper.find('[data-view="pool"]').classes()).toContain("is-active");
    expect(wrapper.find("#pool-view").exists()).toBe(true);
    expect(wrapper.find("#paper-list .paper-entry[data-paper-id='pool-2']").exists()).toBe(true);
    const calls = invocationsOf("get_pool_page");
    expect(calls.at(-1)?.args).toMatchObject({ date: "2026-06-02", query: "cancer" });
  });

  it("adds multiple custom pool keywords from the inline plus composer and keeps them in the URL", async () => {
    setInvokeHandler("get_pool_page", (args: Record<string, unknown>) => {
      const keyword = typeof args.keyword === "string" ? args.keyword : "";
      const keywords = Array.isArray(args.keywords)
        ? args.keywords as string[]
        : (keyword ? [keyword] : []);
      return poolResponseFixture({ keyword, keywords, total: 0, items: [] });
    });
    const { wrapper, router } = await mountPage(RecommendPage, {
      route: { name: "recommend", query: { view: "pool" } },
      settleRounds: 6,
    });
    expect(wrapper.find("#pool-keyword-add-input").exists()).toBe(false);
    const addButton = wrapper.find('[data-action="add-keyword"]');
    expect(addButton.exists()).toBe(true);
    await addButton.trigger("click");
    await settle(2);
    const input = wrapper.find("#pool-keyword-add-input");
    expect(input.exists()).toBe(true);
    await input.setValue("  Long  Read ");
    await wrapper.find(".pool-keyword-add").trigger("submit");
    await settle(6);

    expect(wrapper.find("#pool-keyword-add-input").exists()).toBe(false);
    expect(invocationsOf("get_pool_page").at(-1)?.args).toMatchObject({ keyword: "Long Read" });
    expect(wrapper.findAll(".filter-chip-group.is-keyword").map((node) => node.find(".keyword-filter-chip").text()))
      .toEqual(["#Long Read"]);
    expect(router.currentRoute.value.query.keyword).toBe("Long Read");

    await wrapper.find('[data-action="add-keyword"]').trigger("click");
    await settle(2);
    const secondInput = wrapper.find("#pool-keyword-add-input");
    await secondInput.setValue("基因组组装");
    await wrapper.find(".pool-keyword-add").trigger("submit");
    await settle(6);
    expect(invocationsOf("get_pool_page").at(-1)?.args).toMatchObject({
      keyword: "",
      keywords: ["Long Read", "基因组组装"],
    });
    expect(wrapper.findAll(".filter-chip-group.is-keyword").map((node) => node.find(".keyword-filter-chip").text()))
      .toEqual(["#Long Read", "#基因组组装"]);
    expect(router.currentRoute.value.query.keywords).toEqual(["Long Read", "基因组组装"]);
    expect(router.currentRoute.value.query.keyword).toBeUndefined();

    await wrapper.find('[data-action="clear-keyword"][data-keyword="Long Read"]').trigger("click");
    await settle(6);
    expect(invocationsOf("get_pool_page").at(-1)?.args).toMatchObject({ keyword: "基因组组装" });
    expect(router.currentRoute.value.query.keyword).toBe("基因组组装");
    expect(router.currentRoute.value.query.keywords).toBeUndefined();
  });

  it("renders first-run empty state, collector errors and triggers collection", async () => {
    setInvokeHandlers({
      get_collector_status: () => collectorStatusFixture({
        running: false,
        lastReport: {
          sources: [{ source: "pubmed", ok: false, error: "timeout" }],
        },
      }),
      get_recommendations_page: () => recommendationResponseFixture({
        total: 0,
        totalPages: 1,
        sections: [],
        record: null,
        complete: false,
        hasRecommended: false,
        hasGroups: false,
        showEmpty: true,
        emptyKind: "no-papers",
        hiddenRecommended: 0,
        hiddenAll: 0,
      }),
      trigger_collect: () => ({ running: true }),
    });

    const { wrapper } = await mountPage(RecommendPage, {
      route: { name: "recommend" },
      settleRounds: 6,
    });

    const empty = wrapper.find("#recommend-empty.empty-state");
    expect(empty.exists()).toBe(true);
    expect(empty.attributes("hidden")).toBeUndefined();
    expect(empty.find(".empty-title").text()).toBe(t("recommend.noPapers"));
    const collectButton = empty.find("#first-run-collect-button");
    expect(collectButton.exists()).toBe(true);
    expect(collectButton.attributes("disabled")).toBeUndefined();
    const failedSource = empty.find('.settings-status.settings-error[role="status"]');
    expect(failedSource.exists()).toBe(true);
    expect(failedSource.text()).toContain("pubmed");
    expect(failedSource.text()).toContain("timeout");

    await collectButton.trigger("click");
    await settle(6);

    const triggerCall = invocationsOf("trigger_collect").at(-1);
    expect(triggerCall?.args).toMatchObject({ apply: true });
    expect(useCollectorStore().running).toBe(true);
  });

  it("renders no-record empty messaging from recommendation state", async () => {
    setInvokeHandler("get_recommendations_page", () => recommendationResponseFixture({
      total: 0,
      totalPages: 1,
      sections: [],
      record: null,
      complete: false,
      hasRecommended: false,
      hasGroups: false,
      showEmpty: true,
      emptyKind: "no-record",
    }));
    const { wrapper } = await mountPage(RecommendPage, {
      route: { name: "recommend" },
      settleRounds: 6,
    });
    const empty = wrapper.find("#recommend-empty");
    expect(empty.attributes("hidden")).toBeUndefined();
    expect(empty.find(".empty-title").text()).toBe(t("recommend.emptyNoRecord"));
    expect(empty.find("#first-run-collect-button").exists()).toBe(false);
  });

  it("navigates pages through PagerBar and writes the page number to the URL", async () => {
    setInvokeHandler("get_recommendations_page", (args: Record<string, unknown>) => {
      const page = Number(args.page ?? 1);
      return recommendationResponseFixture({
        page,
        total: 25,
        totalPages: 3,
        date: "2026-06-01",
        record: { date: "2026-06-01", recommendedIds: ["rec-1"], completed: true },
        sections: [{
          key: "today",
          title: "",
          items: [pagePaper(`rec-${page}`, `Paper On Page ${page}`)],
        }],
      });
    });

    const { wrapper, router } = await mountPage(RecommendPage, {
      route: { name: "recommend" },
      settleRounds: 6,
    });

    await wrapper.find('#recommend-pagination [data-action="next-page"]').trigger("click");
    await settle(6);

    const calls = invocationsOf("get_recommendations_page");
    expect(calls.at(-1)?.args).toMatchObject({ page: 2 });
    expect(wrapper.find("#recommend-pagination .pagination-info").text()).toBe(
      t("pager.info", { page: 2, totalPages: 3, total: 25 }),
    );
    expect(wrapper.find('#recommend-pagination [data-action="prev-page"]').attributes("disabled")).toBeUndefined();
    expect(router.currentRoute.value.query.page).toBe("2");
  });

  it("shows no empty state while an initial request is still pending", async () => {
    let resolvePending: (value: unknown) => void = () => undefined;
    const pending = new Promise((resolve) => {
      resolvePending = resolve;
    });
    setInvokeHandler("get_recommendations_page", () => pending);

    const { wrapper } = await mountPage(RecommendPage, {
      route: { name: "recommend" },
      settleRounds: 2,
    });

    expect(wrapper.find("#recommend-empty").attributes("hidden")).toBeDefined();
    expect(wrapper.find("#recommend-list").attributes("hidden")).toBeDefined();
    expect(wrapper.find("#recommend-pagination").exists()).toBe(false);

    resolvePending(recommendationResponseFixture({
      sections: [{ key: "today", title: "", items: [pagePaper("late-1", "Late Paper")] }],
    }));
    await settle(6);
    expect(wrapper.find("#recommend-list").attributes("hidden")).toBeUndefined();
    expect(wrapper.find('.paper-entry[data-paper-id="late-1"]').exists()).toBe(true);
  });
});
