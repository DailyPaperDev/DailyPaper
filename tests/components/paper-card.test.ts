import { describe, expect, it } from "vitest";
import { createMemoryHistory, createRouter } from "vue-router";
import PaperCard from "../../src/components/paper/PaperCard.vue";
import { useContentStore } from "../../src/stores/content";
import type { BootstrapData, Paper } from "../../src/types/api";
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
    aiFeatures: { translation: true, insights: true, recommendation: true },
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
} = {}) {
  const pinia = createTestPinia();
  const content = useContentStore();
  content.applyBootstrap(bootstrap());
  const paper = options.paper ?? makePaper();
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
  return { wrapper, content, router };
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
