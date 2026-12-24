import "./setup-mocks";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { enableAutoUnmount } from "@vue/test-utils";
import FavoritesPage from "../../src/pages/FavoritesPage.vue";
import { translate as t } from "../../src/i18n";
import { useUiStore } from "../../src/stores/ui";
import {
  favoriteRecord,
  favoritesResponseFixture,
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

function favoritesWithTwo(): ReturnType<typeof favoritesResponseFixture> {
  const first = samplePaper({ id: "fav-1", title: "Favorite Paper One" });
  const second = samplePaper({ id: "fav-2", title: "Favorite Paper Two" });
  return favoritesResponseFixture({
    items: [first, second],
    favorites: [
      favoriteRecord("fav-1", "remember this"),
      favoriteRecord("fav-2", "second note"),
    ],
    total: 5,
    totalPages: 2,
    totalFavorites: 5,
    hiddenCount: 1,
  });
}

beforeEach(() => {
  resetPageTestState();
  setInvokeHandlers({
    get_favorites_page: () => favoritesWithTwo(),
    export_favorites_markdown: () => "# Favorites",
    save_favorite_note: (args: Record<string, unknown>) => ({
      ok: true,
      paperId: args.paperId,
      favoriteRecord: { paperId: args.paperId, note: args.note },
    }),
  });
});

describe("FavoritesPage", () => {
  it("renders the favorites header, list, favorite tools and pagination", async () => {
    const { wrapper } = await mountPage(FavoritesPage, {
      route: { name: "favorites" },
      settleRounds: 6,
    });

    expect(wrapper.find("#favorites-view.tab-view").exists()).toBe(true);
    expect(wrapper.find("#favorites-view").attributes("aria-label")).toBe(t("favorites.aria"));
    expect(wrapper.find(".view-head .section-title").text()).toBe(t("favorites.title"));
    const exportButton = wrapper.find("#export-favorites-button");
    expect(exportButton.exists()).toBe(true);
    expect(exportButton.attributes("hidden")).toBeUndefined();
    expect(exportButton.text()).toBe(t("favorites.exportMarkdown"));

    const pagination = wrapper.find("#favorites-pagination");
    expect(pagination.exists()).toBe(true);
    expect(pagination.find("#favorites-page-size").exists()).toBe(true);
    expect(pagination.find(".pagination-info").text()).toBe(
      t("pager.info", { page: 1, totalPages: 2, total: 5 }),
    );

    const list = wrapper.find("#favorites-list.paper-list");
    expect(list.exists()).toBe(true);
    expect(list.attributes("aria-live")).toBe("polite");
    const cards = list.findAll(".paper-entry");
    expect(cards.map((card) => card.attributes("data-paper-id"))).toEqual(["fav-1", "fav-2"]);

    // FavoriteTools renders note textarea and save action for each favorite.
    const firstTools = cards[0].find(".favorite-tools");
    expect(firstTools.exists()).toBe(true);
    const note = cards[0].find('textarea.favorite-note[data-note-for="fav-1"]');
    expect(note.exists()).toBe(true);
    expect((note.element as HTMLTextAreaElement).value).toBe("remember this");
    expect(cards[0].find('[data-action="save-note"]').exists()).toBe(true);
    expect(cards[0].find('[data-action="copy-ai-prompt"]').exists()).toBe(true);
    expect(wrapper.find("#favorites-empty").exists()).toBe(false);

    const calls = invocationsOf("get_favorites_page");
    expect(calls.at(-1)?.args).toMatchObject({ page: 1, pageSize: 10, showHidden: false });
  });

  it("hydrates page and page size from the URL and writes canonical query", async () => {
    setInvokeHandler("get_favorites_page", (args: Record<string, unknown>) => favoritesResponseFixture({
      page: Number(args.page ?? 1),
      pageSize: Number(args.pageSize ?? 10),
      total: 25,
      totalPages: 3,
      items: [samplePaper({ id: `fav-p${args.page}`, title: `Page ${args.page}` })],
      favorites: [favoriteRecord(`fav-p${args.page}`, "")],
      totalFavorites: 25,
      hiddenCount: 0,
    }));

    const { wrapper, pinia, router } = await mountPage(FavoritesPage, {
      route: { name: "favorites", query: { page: "2", pageSize: "20" } },
      settleRounds: 6,
    });

    const calls = invocationsOf("get_favorites_page");
    expect(calls.at(-1)?.args).toMatchObject({ page: 2, pageSize: 20 });
    expect(useUiStore(pinia).pageSize).toBe(20);
    expect(wrapper.find("#favorites-pagination .pagination-info").text()).toBe(
      t("pager.info", { page: 2, totalPages: 3, total: 25 }),
    );
    expect(router.currentRoute.value.query).toMatchObject({ page: "2", pageSize: "20" });
  });

  it("renders the empty state when there are no favorites", async () => {
    setInvokeHandler("get_favorites_page", () => favoritesResponseFixture({
      items: [],
      favorites: [],
      total: 0,
      totalPages: 1,
      totalFavorites: 0,
      hiddenCount: 0,
    }));

    const { wrapper } = await mountPage(FavoritesPage, {
      route: { name: "favorites" },
      settleRounds: 6,
    });

    const empty = wrapper.find("#favorites-empty .empty-state");
    expect(empty.exists()).toBe(true);
    expect(empty.find(".empty-title").text()).toBe(t("favorites.empty"));
    expect(wrapper.find("#favorites-list").exists()).toBe(false);
    expect(wrapper.find("#favorites-pagination").exists()).toBe(false);
    expect(wrapper.find("#export-favorites-button").attributes("hidden")).toBeDefined();
  });

  it("shows the hidden-all empty state and reloads when toggling hidden papers", async () => {
    setInvokeHandler("get_favorites_page", (args: Record<string, unknown>) => {
      if (args.showHidden) {
        const paper = samplePaper({ id: "restored-1", title: "Restored Favorite" });
        return favoritesResponseFixture({
          items: [paper],
          favorites: [favoriteRecord(paper.id, "")],
          total: 1,
          totalPages: 1,
          totalFavorites: 1,
          hiddenCount: 0,
        });
      }
      return favoritesResponseFixture({
        items: [],
        favorites: [],
        total: 0,
        totalPages: 1,
        totalFavorites: 1,
        hiddenCount: 1,
      });
    });

    const { wrapper, pinia } = await mountPage(FavoritesPage, {
      route: { name: "favorites" },
      settleRounds: 6,
    });

    const empty = wrapper.find("#favorites-empty .empty-state");
    expect(empty.exists()).toBe(true);
    expect(empty.find(".empty-title").text()).toBe(t("favorites.hiddenAll"));
    const showHidden = empty.find('[data-action="show-hidden"]');
    expect(showHidden.exists()).toBe(true);
    expect(showHidden.text()).toContain("1");

    await showHidden.trigger("click");
    await settle(6);

    expect(useUiStore(pinia).showHidden).toBe(true);
    expect(invocationsOf("get_favorites_page").at(-1)?.args).toMatchObject({ showHidden: true });
    expect(wrapper.find("#favorites-list .paper-entry[data-paper-id='restored-1']").exists()).toBe(true);
  });

  it("navigates pagination, saves notes and exports markdown", async () => {
    const createObjectURL = vi.fn(() => "blob:favorites");
    const revokeObjectURL = vi.fn();
    Object.defineProperty(URL, "createObjectURL", { value: createObjectURL, configurable: true });
    Object.defineProperty(URL, "revokeObjectURL", { value: revokeObjectURL, configurable: true });

    setInvokeHandler("get_favorites_page", (args: Record<string, unknown>) => {
      const page = Number(args.page ?? 1);
      const paper = samplePaper({ id: `fav-page-${page}`, title: `Page ${page} Favorite` });
      return favoritesResponseFixture({
        page,
        total: 25,
        totalPages: 3,
        items: [paper],
        favorites: [favoriteRecord(paper.id, "page note")],
        totalFavorites: 25,
        hiddenCount: 0,
      });
    });

    const { wrapper, router, pinia } = await mountPage(FavoritesPage, {
      route: { name: "favorites" },
      settleRounds: 6,
    });

    await wrapper.find('#favorites-pagination [data-action="next-page"]').trigger("click");
    await settle(6);
    expect(invocationsOf("get_favorites_page").at(-1)?.args).toMatchObject({ page: 2 });
    expect(router.currentRoute.value.query.page).toBe("2");
    expect(wrapper.find("#favorites-pagination .pagination-info").text()).toBe(
      t("pager.info", { page: 2, totalPages: 3, total: 25 }),
    );

    const textarea = wrapper.find('textarea.favorite-note[data-note-for="fav-page-2"]');
    await textarea.setValue("updated favorite note");
    await wrapper.find('.paper-entry[data-paper-id="fav-page-2"] [data-action="save-note"]').trigger("click");
    await settle(4);

    const noteCall = invocationsOf("save_favorite_note").at(-1);
    expect(noteCall?.args).toMatchObject({ paperId: "fav-page-2", note: "updated favorite note" });
    expect(useUiStore(pinia).toast).toMatchObject({
      message: t("favorites.noteSaved"),
      visible: true,
      isError: false,
    });

    await wrapper.find("#export-favorites-button").trigger("click");
    await settle(4);
    expect(invocationsOf("export_favorites_markdown")).toHaveLength(1);
    expect(createObjectURL).toHaveBeenCalledTimes(1);
    const downloadLink = document.querySelector<HTMLAnchorElement>("a[download^='DailyPaper-favorites-']");
    // The temporary anchor is removed synchronously after click.
    expect(downloadLink).toBeNull();
    expect(useUiStore(pinia).toast.message).toContain("5");
    expect(revokeObjectURL).toBeDefined();
  });

  it("surfaces load errors in an alert region", async () => {
    setInvokeHandler("get_favorites_page", () => {
      throw new Error("favorites unavailable");
    });
    const { wrapper } = await mountPage(FavoritesPage, {
      route: { name: "favorites" },
      settleRounds: 6,
    });
    const alert = wrapper.find('.settings-status.settings-error[role="alert"]');
    expect(alert.exists()).toBe(true);
    expect(alert.text()).toContain("favorites unavailable");
    expect(wrapper.find("#favorites-list").exists()).toBe(false);
  });
});
