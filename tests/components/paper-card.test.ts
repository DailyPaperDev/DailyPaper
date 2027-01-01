import { describe, expect, it, vi } from "vitest";
import { flushPromises } from "@vue/test-utils";
import { createMemoryHistory, createRouter } from "vue-router";
import PaperCard from "../../src/components/paper/PaperCard.vue";
import { useContentStore } from "../../src/stores/content";
import { useLibraryStore } from "../../src/stores/library";
import type { BootstrapData, LibraryCollection, Paper } from "../../src/types/api";
import { translate as t } from "../../src/i18n";
import { createTestPinia, mountWithI18n } from "./helpers";

function makePaper(overrides: Partial<Paper> = {}): Paper {
  return {
    id: "p1",
    title: "Testable Paper Card",
    shortTitle: "Testable Paper Card",
    published: "2024-01-01",
    journal: "Nature",
    doi: "10.1000/test",
    method: "Method text",
    contribution: "Contribution text",
    dataCode: "",
    links: [],
    tags: [],
    abstract: "Abstract text",
    ...overrides,
  };
}

function bootstrap(): BootstrapData {
  return {
    aiConfigured: true,
    aiFeatures: {
      translation: true,
      insights: true,
      recommendation: true,
      agentFollowUps: true,
      agentMemory: true,
      agentAutoCompact: true,
    },
    summary: { paperCount: 1, favoriteCount: 0 },
    signature: "sig",
  } as BootstrapData;
}

function createRouterStub() {
  return createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: "/", redirect: { name: "recommend" } },
      { path: "/recommend", name: "recommend", component: { template: "<div />" } },
      { path: "/settings", name: "settings", component: { template: "<div />" } },
    ],
  });
}

function mountCard(options: {
  rating?: number | null;
  paper?: Paper;
  favoriteTools?: boolean;
  collections?: LibraryCollection[];
} = {}) {
  const pinia = createTestPinia();
  const content = useContentStore();
  const library = useLibraryStore();
  content.applyBootstrap(bootstrap());
  const paper = options.paper ?? makePaper();
  library.loaded = true;
  library.collections = options.collections ?? [];
  if (options.rating !== undefined && options.rating !== null) {
    content.setRating(paper.id, options.rating);
  }
  if (options.favoriteTools) {
    content.applyFavoriteMutation({
      ok: true,
      paperId: paper.id,
      favoriteRecord: { paperId: paper.id, note: "remember this" },
    });
  }
  const router = createRouterStub();
  const wrapper = mountWithI18n(PaperCard, {
    props: { paper, favoriteTools: options.favoriteTools ?? false },
    global: { plugins: [pinia, router] },
  });
  return { wrapper, content, library, router };
}

describe("PaperCard rating display", () => {
  it("renders a single empty flower when unrated", () => {
    const { wrapper } = mountCard();
    const toggle = wrapper.find(".rate-toggle");
    expect(toggle.exists()).toBe(true);
    expect(toggle.findAll(".rate-flower")).toHaveLength(1);
    expect(toggle.find(".rate-flower").classes()).not.toContain("is-filled");
    expect(toggle.attributes("aria-label")).toBe(
      t("paperCard.ratingToggleUnrated", { title: "Testable Paper Card" }),
    );
  });

  it("renders N whole filled flowers for a rating of N", () => {
    const { wrapper } = mountCard({ rating: 3 });
    const toggle = wrapper.find(".rate-toggle");
    const flowers = toggle.findAll(".rate-flower");
    expect(flowers).toHaveLength(3);
    expect(flowers.every((flower) => flower.classes().includes("is-filled"))).toBe(true);
    expect(toggle.attributes("aria-label")).toBe(
      t("paperCard.ratingToggleRated", { level: 3, label: t("rate.3") }),
    );
  });

  it("renders all five flowers for the maximum rating", () => {
    const { wrapper } = mountCard({ rating: 5 });
    const flowers = wrapper.find(".rate-toggle").findAll(".rate-flower.is-filled");
    expect(flowers).toHaveLength(5);
  });

  it("keeps five whole-flower selection buttons in the expanded picker", async () => {
    const { wrapper } = mountCard({ rating: 3 });
    await wrapper.find(".rate-toggle").trigger("click");
    const options = wrapper.findAll(".rate-flower-btn");
    expect(options).toHaveLength(5);
    expect(options.map((button) => button.attributes("data-rating"))).toEqual(["1", "2", "3", "4", "5"]);
    expect(options[2].classes()).toContain("is-filled");
    expect(options[3].classes()).not.toContain("is-filled");
    expect(options[2].attributes("aria-pressed")).toBe("true");
  });
});

describe("PaperCard journal impact factor display", () => {
  it("shows the 2026 IF next to a tracked journal", () => {
    const { wrapper } = mountCard();
    const badge = wrapper.find(".entry-impact-factor");
    expect(badge.exists()).toBe(true);
    expect(badge.text()).toBe("IF 56.1");
    expect(badge.attributes("data-tooltip")).toContain("2026");
    expect(badge.attributes("data-tooltip")).toContain("2025 JIF");
  });

  it("does not show an IF for preprints or unknown journals", () => {
    for (const journal of ["bioRxiv", "Unknown Journal"]) {
      const { wrapper } = mountCard({ paper: makePaper({ journal }) });
      expect(wrapper.find(".entry-impact-factor").exists()).toBe(false);
    }
  });
});

describe("PaperCard title actions", () => {
  it("renders a copy button and copies the displayed title", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(window.navigator, "clipboard", {
      configurable: true,
      value: { writeText },
    });
    const { wrapper } = mountCard({ paper: makePaper({ title: "A copyable title" }) });
    const copy = wrapper.find("button[data-action='copy-title']");
    expect(copy.exists()).toBe(true);
    await copy.trigger("click");
    await flushPromises();
    expect(writeText).toHaveBeenCalledWith("A copyable title");
  });

  it("keeps the DOI link non-draggable and toggles a cached Chinese title", async () => {
    const paper = makePaper({ title: "Original English title", titleZh: "中文标题" });
    const { wrapper, content } = mountCard({ paper });
    content.rememberPaper(paper);
    const link = wrapper.find(".entry-title a");
    expect(link.attributes("draggable")).toBe("false");
    expect(link.attributes("href")).toBe("https://doi.org/10.1000/test");
    expect(link.text()).toContain("Original English title");
    const toggle = wrapper.find("button[data-action='toggle-title-language']");
    expect(toggle.exists()).toBe(true);
    await toggle.trigger("click");
    await flushPromises();
    expect(wrapper.find(".entry-title a").text()).toContain("中文标题");
    expect(wrapper.find(".entry-title a").attributes("href")).toBe("https://doi.org/10.1000/test");
  });
});

describe("PaperCard pool keyword aggregation", () => {
  it("appends a clicked aggregate keyword when already filtering the pool", async () => {
    const { wrapper, router } = mountCard({
      paper: makePaper({ tags: ["基因组组装"] }),
    });
    await router.push({
      name: "recommend",
      query: { view: "pool", keyword: "genome", journal: "Nature", page: "2" },
    });
    await flushPromises();
    const tag = wrapper.find('[data-action="aggregate-keyword"][data-keyword="基因组组装"]');
    expect(tag.exists()).toBe(true);
    await tag.trigger("click");
    await flushPromises();
    expect(router.currentRoute.value.query).toMatchObject({
      view: "pool",
      keywords: ["genome", "基因组组装"],
      journal: "Nature",
    });
    expect(router.currentRoute.value.query.keyword).toBeUndefined();
    expect(router.currentRoute.value.query.page).toBeUndefined();
  });
});

describe("PaperCard send-to-library button", () => {
  it("is an icon-only button that keeps its label and menu semantics", () => {
    const { wrapper } = mountCard();
    const button = wrapper.find(".paper-send-btn");
    expect(button.exists()).toBe(true);
    expect(button.text()).toBe("");
    expect(button.find("span.icon-svg").exists()).toBe(true);
    expect(button.attributes("aria-label")).toBe(t("paperCard.sendToLibrary"));
    expect(button.attributes("data-tooltip")).toBe(t("paperCard.sendToLibrary"));
    expect(button.attributes("aria-expanded")).toBe("false");
    expect(button.attributes("aria-haspopup")).toBeUndefined();
  });

  it("shows an already-added state without native disabled so hover tooltip still works", async () => {
    const { wrapper, library } = mountCard({
      paper: makePaper({ libraryMember: true }),
      collections: [
        { id: "c1", name: "Reading", icon: "folder", paperCount: 1 },
        { id: "c2", name: "Methods", icon: "folder", paperCount: 1 },
      ],
    });
    const send = vi.spyOn(library, "sendPaper");
    const button = wrapper.find(".paper-send-btn");

    expect(button.attributes("aria-disabled")).toBe("true");
    expect(button.attributes("disabled")).toBeUndefined();
    expect(button.attributes("aria-label")).toBe(t("paperCard.alreadyInLibrary"));
    expect(button.attributes("data-tooltip")).toBe(t("paperCard.alreadyInLibrary"));
    expect(button.attributes("aria-haspopup")).toBeUndefined();
    expect(button.find("span.icon-svg").exists()).toBe(true);

    await button.trigger("click");
    await flushPromises();

    expect(send).not.toHaveBeenCalled();
    expect(wrapper.find(".paper-send-menu").exists()).toBe(false);
  });

  it("opens a collection menu when multiple collections exist and sends the chosen collection", async () => {
    const { wrapper, library } = mountCard({
      collections: [
        { id: "c1", name: "Reading", icon: "folder", paperCount: 1 },
        { id: "c2", name: "Methods", icon: "folder", paperCount: 2 },
      ],
    });
    const send = vi.spyOn(library, "sendPaper").mockResolvedValue({
      ok: true,
      paperId: "p1",
      collectionId: "c2",
      attachment: null,
      attachmentError: null,
    });
    const button = wrapper.find(".paper-send-btn");

    expect(button.attributes("aria-haspopup")).toBe("menu");
    await button.trigger("click");
    await flushPromises();

    const menu = wrapper.find(".paper-send-menu");
    expect(menu.exists()).toBe(true);
    const items = menu.findAll(".paper-send-menu-item");
    expect(items).toHaveLength(2);
    await items[1].trigger("click");
    await flushPromises();

    expect(send).toHaveBeenCalledWith("p1", "c2");
    expect(wrapper.find(".paper-send-menu").exists()).toBe(false);
    expect(button.attributes("aria-disabled")).toBe("true");
    expect(button.attributes("aria-label")).toBe(t("paperCard.alreadyInLibrary"));
  });

  it("sends directly when only one collection exists and marks the card as added", async () => {
    const { wrapper, library } = mountCard({
      collections: [{ id: "c1", name: "Reading", icon: "folder", paperCount: 1 }],
    });
    const send = vi.spyOn(library, "sendPaper").mockResolvedValue({
      ok: true,
      paperId: "p1",
      collectionId: "c1",
      attachment: null,
      attachmentError: "download failed",
    });
    const button = wrapper.find(".paper-send-btn");

    expect(button.attributes("aria-haspopup")).toBeUndefined();
    await button.trigger("click");
    await flushPromises();

    expect(send).toHaveBeenCalledWith("p1", "c1");
    expect(wrapper.find(".paper-send-menu").exists()).toBe(false);
    expect(button.attributes("aria-disabled")).toBe("true");
    expect(button.attributes("aria-label")).toBe(t("paperCard.alreadyInLibrary"));
  });

  it("sends directly without a collection when no collections exist", async () => {
    const { wrapper, library } = mountCard();
    const send = vi.spyOn(library, "sendPaper").mockResolvedValue({
      ok: true,
      paperId: "p1",
      collectionId: null,
      attachment: null,
      attachmentError: null,
    });

    await wrapper.find(".paper-send-btn").trigger("click");
    await flushPromises();

    expect(send).toHaveBeenCalledWith("p1", null);
    expect(wrapper.find(".paper-send-menu").exists()).toBe(false);
  });
});

describe("PaperCard favorite tools", () => {
  it("does not render note or AI prompt controls in the favorites tools row", () => {
    const { wrapper } = mountCard({ favoriteTools: true });
    expect(wrapper.find(".favorite-tools").exists()).toBe(true);
    expect(wrapper.find("button[data-action='lookup-pdf']").exists()).toBe(true);
    expect(wrapper.find("textarea.favorite-note").exists()).toBe(false);
    expect(wrapper.find("button[data-action='save-note']").exists()).toBe(false);
    expect(wrapper.find("button[data-action='copy-ai-prompt']").exists()).toBe(false);
  });
});
