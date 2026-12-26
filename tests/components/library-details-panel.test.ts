import { describe, expect, it } from "vitest";
import { nextTick } from "vue";
import LibraryDetailsPanel from "../../src/components/library/LibraryDetailsPanel.vue";
import { translate as t } from "../../src/i18n";
import { sampleLibraryPaper } from "../pages/fixtures";
import { createTestPinia, mountWithI18n } from "./helpers";

function makePaper(overrides: Parameters<typeof sampleLibraryPaper>[0] = {}) {
  return sampleLibraryPaper({
    title: "A very long library paper title ".repeat(12),
    authors: Array.from({ length: 20 }, (_, index) => `Author ${index + 1}`),
    abstract: "A long abstract sentence for collapse coverage. ".repeat(24),
    links: Array.from({ length: 6 }, (_, index) => ({
      label: `Dataset ${index + 1}`,
      url: `https://example.org/resource-${index + 1}`,
    })),
    ...overrides,
  });
}

function detailLines(wrapper: ReturnType<typeof mountWithI18n>): Record<string, string> {
  return Object.fromEntries(
    wrapper.findAll(".library-details-meta .library-detail-line").map((line) => [
      line.find(".library-detail-label").text(),
      line.find(".library-detail-value").text(),
    ]),
  );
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

  it("shows references by default as title and journal links, and full metadata after toggling details", async () => {
    const pinia = createTestPinia();
    const paper = makePaper({
      journal: "Nature",
      published: "2026-12-16",
      doi: "10.1038/s41586-026-11434-2",
      volume: "640",
      issue: "2",
      pages: "101-112",
      issn: "0028-0836, 1476-4687",
      publisher: "Springer Science and Business Media LLC",
      articleType: "journal-article",
      language: "en",
      publishedOnline: "2026-12-15",
      publishedPrint: "2027-01-01",
      tags: ["spatial transcriptome", "brain ageing"],
      collectedDate: "2026-12-20",
      authors: ["Jiakun Tian", "Anish R. Roy", "Other Author"],
      authorLinks: [
        { name: "Jiakun Tian", url: "https://orcid.org/0000-0002-1238-780X" },
        { name: "Anish R. Roy", url: "https://orcid.org/0000-0001-6768-5882" },
      ],
      references: [
        {
          key: "11434_CR1",
          doi: "10.1126/science.aaf2403",
          title: "Visualization and analysis of gene expression in tissue sections by spatial transcriptomics",
          unstructured: "Ståhl, P. L. et al. Visualization and analysis of gene expression in tissue sections by spatial transcriptomics. Science 353, 78–82 (2016).",
          author: "PL Ståhl",
          journal: "Science",
          year: "2016",
          volume: "353",
          issue: "",
          pages: "78",
          url: "https://doi.org/10.1126/science.aaf2403",
        },
        {
          key: "",
          doi: "",
          title: "",
          unstructured: "",
          author: "",
          journal: "",
          year: "",
          volume: "",
          issue: "",
          pages: "",
          url: "https://openalex.org/W1501571963",
        },
        {
          key: "11434_CR3",
          doi: "",
          title: "",
          unstructured: "Doe, J. et al. Third reference title from citation. Third Journal 12, 1–2 (2024).",
          author: "",
          journal: "Third Journal",
          year: "2024",
          volume: "",
          issue: "",
          pages: "",
          url: "",
        },
        {
          key: "11434_CR4",
          doi: "10.1000/fourth",
          title: "Fourth reference behind expand",
          unstructured: "Fourth reference behind expand. Fourth Journal 12, 1–2 (2024).",
          author: "",
          journal: "Fourth Journal",
          year: "2024",
          volume: "",
          issue: "",
          pages: "",
          url: "https://doi.org/10.1000/fourth",
        },
        {
          key: "11434_CR5",
          doi: "10.1000/fifth",
          title: "Fifth reference behind expand",
          unstructured: "Fifth reference behind expand. Fifth Journal 13, 3–4 (2025).",
          author: "",
          journal: "Fifth Journal",
          year: "2025",
          volume: "",
          issue: "",
          pages: "",
          url: "https://doi.org/10.1000/fifth",
        },
      ],
    });
    const wrapper = mountWithI18n(LibraryDetailsPanel, {
      props: { paper, collections: [] },
      global: { plugins: [pinia] },
    });

    expect(detailLines(wrapper)).toMatchObject({
      [t("library.metaJournal")]: "Nature",
      [t("library.metaPublished")]: "2026-12-16",
      [t("library.metaDoi")]: "10.1038/s41586-026-11434-2",
    });
    for (const key of [
      "metaVolume",
      "metaIssue",
      "metaPages",
      "metaIssn",
      "metaPublisher",
      "metaArticleType",
      "metaLanguage",
      "metaPublishedOnline",
      "metaPublishedPrint",
      "metaKeywords",
      "metaAdded",
    ]) {
      expect(detailLines(wrapper)).not.toHaveProperty(t(`library.${key}`));
    }
    expect(wrapper.findAll(".library-details-authors .library-author-link")).toHaveLength(2);

    const references = () => wrapper.findAll(".library-references-section .library-reference-item");
    expect(wrapper.find(".library-references-section").exists()).toBe(true);
    expect(references()).toHaveLength(3);
    expect(wrapper.find(".library-references-section h4").text()).toBe(
      t("library.referencesTitle", { count: 4 }),
    );
    expect(references()[0].find(".library-reference-title").text()).toBe(
      "Visualization and analysis of gene expression in tissue sections by spatial transcriptomics",
    );
    expect(references()[0].find(".library-reference-title").attributes("href")).toBe(
      "https://doi.org/10.1126/science.aaf2403",
    );
    expect(references()[0].find(".library-reference-journal").text()).toBe("Science");
    expect(references()[0].text()).not.toContain("Ståhl, P. L. et al.");
    expect(references()[0].findAll("a")).toHaveLength(1);
    expect(references()[1].find(".library-reference-title").text()).toBe(
      "Third reference title from citation",
    );
    expect(references()[1].find(".library-reference-title").element.tagName).toBe("SPAN");
    expect(references()[1].findAll("a")).toHaveLength(0);
    expect(references()[1].find(".library-reference-journal").text()).toBe("Third Journal");
    expect(references()[2].find(".library-reference-title").text()).toBe(
      "Fourth reference behind expand",
    );
    expect(references()[2].find(".library-reference-title").attributes("href")).toBe(
      "https://doi.org/10.1000/fourth",
    );
    expect(references()[2].find(".library-reference-journal").text()).toBe("Fourth Journal");
    expect(wrapper.find(".library-references-section").text()).not.toContain("openalex.org");
    expect(wrapper.find(".library-references-section").text()).not.toContain("10.1126/science.aaf2403");
    expect(references().map((item) => item.find(".library-reference-number").text())).toEqual([
      "1.",
      "2.",
      "3.",
    ]);

    const referenceToggle = wrapper.find(".library-references-toggle");
    expect(referenceToggle.text()).toBe(t("library.showAllReferences", { count: 1 }));
    expect(referenceToggle.attributes("aria-expanded")).toBe("false");
    await referenceToggle.trigger("click");
    await settle();
    expect(references()).toHaveLength(4);
    expect(references()[3].find(".library-reference-title").text()).toBe(
      "Fifth reference behind expand",
    );
    expect(references()[3].find(".library-reference-title").attributes("href")).toBe(
      "https://doi.org/10.1000/fifth",
    );
    expect(references()[3].find(".library-reference-journal").text()).toBe("Fifth Journal");
    expect(references().map((item) => item.find(".library-reference-number").text())).toEqual([
      "1.",
      "2.",
      "3.",
      "4.",
    ]);
    expect(wrapper.find(".library-references-toggle").text()).toBe(t("library.collapseReferences"));
    expect(wrapper.find(".library-references-toggle").attributes("aria-expanded")).toBe("true");

    await wrapper.find(".library-references-toggle").trigger("click");
    await settle();
    expect(references()).toHaveLength(3);

    await wrapper.find(".library-details-info-btn").trigger("click");
    await settle();

    expect(detailLines(wrapper)).toMatchObject({
      [t("library.metaJournal")]: "Nature",
      [t("library.metaPublished")]: "2026-12-16",
      [t("library.metaVolume")]: "640",
      [t("library.metaIssue")]: "2",
      [t("library.metaPages")]: "101-112",
      [t("library.metaIssn")]: "0028-0836, 1476-4687",
      [t("library.metaPublisher")]: "Springer Science and Business Media LLC",
      [t("library.metaArticleType")]: t("library.articleTypeJournalArticle"),
      [t("library.metaLanguage")]: "en",
      [t("library.metaPublishedOnline")]: "2026-12-15",
      [t("library.metaPublishedPrint")]: "2027-01-01",
      [t("library.metaKeywords")]: "spatial transcriptome · brain ageing",
      [t("library.metaAdded")]: "2026-12-20",
      [t("library.metaDoi")]: "10.1038/s41586-026-11434-2",
    });

    const links = wrapper.findAll(".library-details-authors .library-author-link");
    expect(links).toHaveLength(2);
    expect(links[0].text()).toBe("Jiakun Tian");
    expect(links[0].attributes("href")).toBe("https://orcid.org/0000-0002-1238-780X");
    expect(links[1].text()).toBe("Anish R. Roy");
    expect(links[1].attributes("href")).toBe("https://orcid.org/0000-0001-6768-5882");
    expect(wrapper.find(".library-details-authors").text()).toBe(
      "Jiakun Tian, Anish R. Roy, Other Author",
    );
    expect(references()).toHaveLength(3);
  });

  it("hides empty article detail fields and toggles back off", async () => {
    const pinia = createTestPinia();
    const wrapper = mountWithI18n(LibraryDetailsPanel, {
      props: { paper: makePaper({ tags: [] }), collections: [] },
      global: { plugins: [pinia] },
    });
    const infoButton = wrapper.find(".library-details-info-btn");
    expect(infoButton.attributes("aria-pressed")).toBe("false");
    await infoButton.trigger("click");
    await settle();
    expect(infoButton.attributes("aria-pressed")).toBe("true");
    expect(detailLines(wrapper)).not.toHaveProperty(t("library.metaVolume"));
    expect(detailLines(wrapper)).not.toHaveProperty(t("library.metaIssue"));
    expect(detailLines(wrapper)).not.toHaveProperty(t("library.metaPages"));
    expect(detailLines(wrapper)).not.toHaveProperty(t("library.metaKeywords"));
    expect(detailLines(wrapper)).not.toHaveProperty(t("library.metaAuthorLinks"));
    expect(wrapper.find(".library-references-section").exists()).toBe(false);
    await infoButton.trigger("click");
    await settle();
    expect(infoButton.attributes("aria-pressed")).toBe("false");
  });

  it("shows existing Library tags that are not yet assigned and emits add-tags on click", async () => {
    const pinia = createTestPinia();
    const paper = makePaper({
      userTags: [{ id: "tag-1", name: "reading", paperCount: 1 }],
    });
    const wrapper = mountWithI18n(LibraryDetailsPanel, {
      props: {
        paper,
        collections: [],
        availableTags: [
          { id: "tag-1", name: "reading", paperCount: 1 },
          { id: "tag-2", name: "important", paperCount: 2 },
          { id: "tag-3", name: "methods", paperCount: 1 },
        ],
      },
      global: { plugins: [pinia] },
    });

    expect(wrapper.find(".library-tag-suggestions").text()).toContain(t("library.existingTags"));
    const suggestions = wrapper.findAll(".library-tag-suggestion");
    expect(suggestions.map((item) => item.text())).toEqual(["#important", "#methods"]);
    expect(suggestions[0].attributes("aria-label")).toBe(
      t("library.addExistingTag", { name: "important" }),
    );

    await suggestions[0].trigger("click");
    expect(wrapper.emitted("add-tags")).toEqual([[paper, ["important"]]]);
  });
});
