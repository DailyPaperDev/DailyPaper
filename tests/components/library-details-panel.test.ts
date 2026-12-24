import { describe, expect, it } from "vitest";
import { nextTick } from "vue";
import LibraryDetailsPanel from "../../src/components/library/LibraryDetailsPanel.vue";
import { translate as t } from "../../src/i18n";
import { sampleLibraryPaper } from "../pages/fixtures";
import { createTestPinia, mountWithI18n } from "./helpers";

function makePaper() {
  return sampleLibraryPaper({
    title: "A very long library paper title ".repeat(12),
    authors: Array.from({ length: 20 }, (_, index) => `Author ${index + 1}`),
    abstract: "A long abstract sentence for collapse coverage. ".repeat(24),
    links: Array.from({ length: 6 }, (_, index) => ({
      label: `Dataset ${index + 1}`,
      url: `https://example.org/resource-${index + 1}`,
    })),
  });
}

function defineHeights(
  element: HTMLElement,
  overflow: () => boolean,
): void {
  Object.defineProperty(element, "scrollHeight", {
    configurable: true,
    get: () => (overflow() ? 300 : 100),
  });
  Object.defineProperty(element, "clientHeight", {
    configurable: true,
    get: () => 100,
  });
}

async function settle(): Promise<void> {
  await nextTick();
  await nextTick();
}

describe("LibraryDetailsPanel expandable sections", () => {
  it("keeps collapse buttons visible after expanding and collapses every section", async () => {
    const pinia = createTestPinia();
    const wrapper = mountWithI18n(LibraryDetailsPanel, {
      props: { paper: makePaper(), collections: [] },
      global: { plugins: [pinia] },
    });

    const title = wrapper.find(".library-details-title").element as HTMLElement;
    const authors = wrapper.find(".library-detail-value .library-clamp-5").element as HTMLElement;
    const abstract = wrapper.find(".library-details-abstract").element as HTMLElement;
    const links = wrapper.find(".library-details-links").element as HTMLElement;
    defineHeights(title, () => !title.classList.contains("is-expanded"));
    defineHeights(authors, () => !authors.classList.contains("is-expanded"));
    defineHeights(abstract, () => !abstract.classList.contains("is-expanded"));
    defineHeights(links, () => links.classList.contains("is-collapsed"));

    window.dispatchEvent(new Event("resize"));
    await settle();

    const cases = [
      {
        name: "title",
        button: () => wrapper.find(".library-details-title-block .library-details-expand-btn"),
        target: title,
        stateClass: "is-expanded",
        expandedHasClass: true,
      },
      {
        name: "authors",
        button: () => wrapper.find(".library-detail-value .library-details-expand-btn"),
        target: authors,
        stateClass: "is-expanded",
        expandedHasClass: true,
      },
      {
        name: "abstract",
        button: () => wrapper.find(".library-details-abstract-actions .icon-btn[aria-expanded]"),
        target: abstract,
        stateClass: "is-expanded",
        expandedHasClass: true,
      },
      {
        name: "links",
        button: () => wrapper.find(".library-details-section .library-details-links + .library-details-expand-btn"),
        target: links,
        stateClass: "is-collapsed",
        expandedHasClass: false,
      },
    ];

    for (const section of cases) {
      const expandButton = section.button();
      expect(expandButton.exists(), `${section.name} expand button`).toBe(true);
      expect(expandButton.attributes("aria-label")).toBe(t("library.expandContent"));
      expect(expandButton.attributes("aria-expanded")).toBe("false");

      await expandButton.trigger("click");
      await settle();

      const collapseButton = section.button();
      expect(collapseButton.exists(), `${section.name} collapse button`).toBe(true);
      expect(collapseButton.attributes("aria-label")).toBe(t("library.collapseContent"));
      expect(collapseButton.attributes("aria-expanded")).toBe("true");
      expect(section.target.classList.contains(section.stateClass)).toBe(section.expandedHasClass);

      await collapseButton.trigger("click");
      await settle();

      const expandAgain = section.button();
      expect(expandAgain.exists(), `${section.name} button after collapse`).toBe(true);
      expect(expandAgain.attributes("aria-label")).toBe(t("library.expandContent"));
      expect(expandAgain.attributes("aria-expanded")).toBe("false");
      expect(section.target.classList.contains(section.stateClass)).toBe(!section.expandedHasClass);
    }
  });

  it("hides the button when content no longer overflows after collapsing", async () => {
    const pinia = createTestPinia();
    const wrapper = mountWithI18n(LibraryDetailsPanel, {
      props: { paper: makePaper(), collections: [] },
      global: { plugins: [pinia] },
    });
    const title = wrapper.find(".library-details-title").element as HTMLElement;
    let overflowing = true;
    defineHeights(title, () => overflowing && !title.classList.contains("is-expanded"));
    window.dispatchEvent(new Event("resize"));
    await settle();

    const button = wrapper.find(".library-details-title-block .library-details-expand-btn");
    expect(button.exists()).toBe(true);
    await button.trigger("click");
    await settle();
    expect(wrapper.find(".library-details-title-block .library-details-expand-btn").exists()).toBe(true);

    await wrapper.find(".library-details-title-block .library-details-expand-btn").trigger("click");
    await settle();
    expect(wrapper.find(".library-details-title-block .library-details-expand-btn").exists()).toBe(true);

    overflowing = false;
    window.dispatchEvent(new Event("resize"));
    await settle();
    expect(wrapper.find(".library-details-title-block .library-details-expand-btn").exists()).toBe(false);
  });
});
