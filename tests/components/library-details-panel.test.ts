import { describe, expect, it, vi } from "vitest";
import { nextTick } from "vue";
import { flushPromises } from "@vue/test-utils";
import LibraryDetailsPanel from "../../src/components/library/LibraryDetailsPanel.vue";
import { translate as t } from "../../src/i18n";
import { useUiStore } from "../../src/stores/ui";
import type { LibraryPdfSource } from "../../src/types/api";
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

async function openDetailedInfo(wrapper: ReturnType<typeof mountWithI18n>): Promise<void> {
  await wrapper.find(".library-details-info-btn").trigger("click");
  await settle();
}

function sectionByTitle(wrapper: ReturnType<typeof mountWithI18n>, title: string) {
  const sections = wrapper.findAll(".library-details-section")
    .filter((section) => section.find("h4").text() === title);
  expect(sections).toHaveLength(1);
  return sections[0];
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

  it("toggles the collection composer from +, adds an existing collection and creates a new one", async () => {
    const pinia = createTestPinia();
    const paper = makePaper({ collectionIds: ["col-1"] });
    const wrapper = mountWithI18n(LibraryDetailsPanel, {
      props: {
        paper,
        collections: [
          { id: "col-1", name: "Reading", paperCount: 1 },
          { id: "col-2", name: "Methods", paperCount: 2 },
        ],
      },
      global: { plugins: [pinia] },
    });
    const section = sectionByTitle(wrapper, t("library.sectionCollections"));

    expect(section.findAll(".library-chip.is-collection").map((chip) => chip.text())).toEqual(["Reading"]);
    const addButton = section.find(".library-chip-add");
    expect(addButton.attributes("aria-label")).toBe(t("library.addCollection"));
    expect(addButton.attributes("aria-expanded")).toBe("false");
    expect(section.find(".library-relation-editor").exists()).toBe(false);

    await addButton.trigger("click");
    await settle();

    expect(section.find(".library-chip-add").attributes("aria-expanded")).toBe("true");
    expect(section.find(".library-relation-editor").exists()).toBe(true);
    expect(section.find(".library-relation-input").attributes("placeholder")).toBe(
      t("library.newCollectionPlaceholder"),
    );
    await section.find(".library-relation-select .app-select__trigger").trigger("click");
    const options = [...document.body.querySelectorAll<HTMLButtonElement>(".app-select-option")];
    expect(options.map((option) => option.textContent?.trim())).toEqual(["Methods"]);
    options[0].click();
    await settle();

    expect(wrapper.emitted("add-collection")).toEqual([[paper, "col-2"]]);
    expect(section.find(".library-relation-editor").exists()).toBe(false);

    await section.find(".library-chip-add").trigger("click");
    await settle();
    await section.find(".library-relation-input").setValue("New Group");
    await section.find(".library-relation-editor").trigger("submit");
    await settle();

    expect(wrapper.emitted("create-collection")).toEqual([[paper, "New Group"]]);
    expect(section.find(".library-relation-editor").exists()).toBe(false);
  });

  it("toggles the tag composer from +, adds existing tags from the dropdown and creates tags from input", async () => {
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
    const section = sectionByTitle(wrapper, t("library.sectionTags"));

    expect(section.findAll(".library-chip.is-tag").map((chip) => chip.text())).toEqual(["#reading"]);
    const addButton = section.find(".library-chip-add");
    expect(addButton.attributes("aria-label")).toBe(t("library.addTag"));
    expect(addButton.attributes("aria-expanded")).toBe("false");
    expect(section.find(".library-relation-editor").exists()).toBe(false);

    await addButton.trigger("click");
    await settle();

    expect(section.find(".library-relation-editor").exists()).toBe(true);
    await section.find(".library-relation-select .app-select__trigger").trigger("click");
    const options = [...document.body.querySelectorAll<HTMLButtonElement>(".app-select-option")];
    expect(options.map((option) => option.textContent?.trim())).toEqual(["#important", "#methods"]);
    options[0].click();
    await settle();

    expect(wrapper.emitted("add-tags")).toEqual([[paper, ["important"]]]);
    expect(section.find(".library-relation-editor").exists()).toBe(false);

    await section.find(".library-chip-add").trigger("click");
    await settle();
    await section.find(".library-relation-input").setValue("new-tag, second-tag");
    await section.find(".library-relation-editor").trigger("submit");
    await settle();

    expect(wrapper.emitted("add-tags")).toEqual([
      [paper, ["important"]],
      [paper, ["new-tag", "second-tag"]],
    ]);
    expect(section.find(".library-relation-editor").exists()).toBe(false);
  });

  it("hides the existing-item dropdowns when there are no unassigned options", async () => {
    const pinia = createTestPinia();
    const paper = makePaper({
      collectionIds: ["col-1"],
      userTags: [{ id: "tag-1", name: "reading", paperCount: 1 }],
    });
    const wrapper = mountWithI18n(LibraryDetailsPanel, {
      props: {
        paper,
        collections: [{ id: "col-1", name: "Reading", paperCount: 1 }],
        availableTags: [{ id: "tag-1", name: "reading", paperCount: 1 }],
      },
      global: { plugins: [pinia] },
    });

    const collectionSection = sectionByTitle(wrapper, t("library.sectionCollections"));
    const tagSection = sectionByTitle(wrapper, t("library.sectionTags"));
    await collectionSection.find(".library-chip-add").trigger("click");
    await tagSection.find(".library-chip-add").trigger("click");
    await settle();

    expect(collectionSection.find(".library-relation-input").exists()).toBe(true);
    expect(collectionSection.find(".library-relation-select").exists()).toBe(false);
    expect(collectionSection.find(".library-details-empty").exists()).toBe(false);
    expect(tagSection.find(".library-relation-input").exists()).toBe(true);
    expect(tagSection.find(".library-relation-select").exists()).toBe(false);
  });

  it("lists ranked PDF sources, defaults to the journal version and emits the chosen source", async () => {
    const pinia = createTestPinia();
    const paper = makePaper({ attachments: [] });
    const sources: LibraryPdfSource[] = [
      {
        url: "https://www.nature.com/articles/s41586-026-0001-1.pdf",
        label: "Nature",
        kind: "publisher",
        isPreprint: false,
        version: "publishedVersion",
      },
      {
        url: "https://www.biorxiv.org/content/10.1101/2026.01.01.1.full.pdf",
        label: "bioRxiv",
        kind: "preprint",
        isPreprint: true,
        version: "submittedVersion",
      },
    ];
    const wrapper = mountWithI18n(LibraryDetailsPanel, {
      props: { paper, collections: [], pdfSources: sources },
      global: { plugins: [pinia] },
    });
    await openDetailedInfo(wrapper);

    expect(wrapper.find(".library-pdf-sources-heading h5").text()).toBe(t("library.pdfSourcesTitle"));
    expect(wrapper.find(".library-pdf-sources-hint").text()).toBe(t("library.pdfSourcesHint"));
    const items = wrapper.findAll(".library-pdf-source-item");
    expect(items).toHaveLength(2);
    expect(items[0].classes()).toContain("is-selected");
    expect(items[0].text()).toContain(t("library.pdfSourcePublisher"));
    expect(items[0].text()).toContain("Nature");
    expect(items[0].text()).toContain("nature.com");
    expect(items[0].text()).toContain(t("library.pdfSourcePreferred"));
    expect(items[1].classes()).toContain("is-preprint");
    expect(items[1].text()).toContain(t("library.pdfSourcePreprint"));
    expect(items[1].text()).toContain("bioRxiv");

    const radios = wrapper.findAll<HTMLInputElement>(".library-pdf-source-radio");
    expect(radios.map((radio) => radio.element.checked)).toEqual([true, false]);
    await radios[1].setValue(true);
    await settle();
    expect(wrapper.findAll(".library-pdf-source-item")[1].classes()).toContain("is-selected");

    const downloadButton = wrapper.find(".library-pdf-source-download");
    expect(downloadButton.text()).toBe(t("library.downloadSelectedPdf"));
    expect(downloadButton.attributes("disabled")).toBeUndefined();
    await downloadButton.trigger("click");
    expect(wrapper.emitted("download-pdf-source")).toEqual([[paper, sources[1]]]);
  });

  it("deduplicates equivalent PDF sources before rendering the selection list", async () => {
    const pinia = createTestPinia();
    const paper = makePaper({ attachments: [] });
    const nature: LibraryPdfSource = {
      url: "https://www.nature.com/articles/s41586-026-0001-1.pdf?utm_source=openalex",
      label: "Nature",
      kind: "publisher",
      isPreprint: false,
    };
    const preprint: LibraryPdfSource = {
      url: "https://www.biorxiv.org/content/10.1101/26.01.01.1.full.pdf",
      label: "bioRxiv",
      kind: "preprint",
      isPreprint: true,
    };
    const wrapper = mountWithI18n(LibraryDetailsPanel, {
      props: {
        paper,
        collections: [],
        pdfSources: [
          nature,
          { ...nature, url: "http://nature.com/articles/s41586-026-0001-1.pdf" },
          { ...nature, url: "https://www.nature.com/articles/s41586-026-0001-1", kind: "landing" },
          preprint,
          { ...preprint, url: "https://www.biorxiv.org/content/10.1101/26.01.01.1v2.full.pdf" },
        ],
      },
      global: { plugins: [pinia] },
    });
    await openDetailedInfo(wrapper);

    const items = wrapper.findAll(".library-pdf-source-item");
    expect(items).toHaveLength(2);
    expect(items[0].classes()).toContain("is-selected");
    expect(items[0].text()).toContain("Nature");
    expect(items[1].text()).toContain("bioRxiv");
    await wrapper.find(".library-pdf-source-download").trigger("click");
    expect(wrapper.emitted("download-pdf-source")).toEqual([[paper, nature]]);
  });

  it("copies candidate PDF source URLs without changing the selected source", async () => {
    const pinia = createTestPinia();
    const paper = makePaper({ attachments: [] });
    const nature: LibraryPdfSource = {
      url: "https://www.nature.com/articles/s41586-026-0001-1.pdf",
      label: "Nature",
      kind: "publisher",
      isPreprint: false,
    };
    const preprint: LibraryPdfSource = {
      url: "https://www.biorxiv.org/content/10.1101/26.01.01.1.full.pdf",
      label: "bioRxiv",
      kind: "preprint",
      isPreprint: true,
    };
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText },
    });
    const wrapper = mountWithI18n(LibraryDetailsPanel, {
      props: { paper, collections: [], pdfSources: [nature, preprint] },
      global: { plugins: [pinia] },
    });
    await openDetailedInfo(wrapper);

    const copyButtons = wrapper.findAll(".library-pdf-source-copy");
    expect(copyButtons).toHaveLength(2);
    expect(copyButtons[0].attributes("aria-label")).toBe(t("library.pdfSourceCopy"));
    expect(copyButtons[0].attributes("data-tooltip")).toBe(t("library.pdfSourceCopy"));

    await copyButtons[1].trigger("click");
    await flushPromises();

    expect(writeText).toHaveBeenCalledWith(preprint.url);
    expect(useUiStore(pinia).toast).toMatchObject({
      isError: false,
      message: t("library.pdfSourceCopied"),
      visible: true,
    });
    const radios = wrapper.findAll<HTMLInputElement>(".library-pdf-source-radio");
    expect(radios.map((radio) => radio.element.checked)).toEqual([true, false]);
  });

  it("handles loading, empty, error and downloading states for PDF sources", async () => {
    const pinia = createTestPinia();
    const paper = makePaper();
    const source: LibraryPdfSource = {
      url: "https://www.nature.com/articles/s41586-026-0001-1.pdf",
      label: "Nature",
      kind: "publisher",
      isPreprint: false,
    };

    const loading = mountWithI18n(LibraryDetailsPanel, {
      props: { paper, collections: [], pdfSourcesLoading: true },
      global: { plugins: [pinia] },
    });
    await openDetailedInfo(loading);
    expect(loading.find(".library-pdf-sources-message").text()).toBe(t("library.pdfSourcesLoading"));
    expect(loading.find(".library-pdf-source-download").exists()).toBe(false);

    const empty = mountWithI18n(LibraryDetailsPanel, {
      props: { paper, collections: [], pdfSources: [] },
      global: { plugins: [pinia] },
    });
    await openDetailedInfo(empty);
    expect(empty.find(".library-pdf-sources-message").text()).toBe(t("library.pdfSourcesEmpty"));

    const failed = mountWithI18n(LibraryDetailsPanel, {
      props: { paper, collections: [], pdfSourcesError: "lookup offline" },
      global: { plugins: [pinia] },
    });
    await openDetailedInfo(failed);
    expect(failed.find(".library-pdf-sources-message").text()).toBe(
      t("library.pdfSourceLoadFailed", { error: "lookup offline" }),
    );
    expect(failed.find(".library-pdf-source-download").exists()).toBe(false);

    const single = mountWithI18n(LibraryDetailsPanel, {
      props: { paper, collections: [], pdfSources: [source], downloadingPdf: true },
      global: { plugins: [pinia] },
    });
    await openDetailedInfo(single);
    expect(single.find(".library-pdf-sources-hint").text()).toBe(t("library.pdfSourcesAppendHint"));
    expect(single.findAll(".library-pdf-source-item")).toHaveLength(1);
    expect(single.find(".library-pdf-source-preferred").exists()).toBe(false);
    const downloadButton = single.find(".library-pdf-source-download");
    expect(downloadButton.text()).toBe(t("library.downloadingSelectedPdf"));
    expect(downloadButton.attributes("disabled")).toBeDefined();
    expect(downloadButton.find(".icon-svg").classes()).toContain("is-spinning");

    await single.find(".library-pdf-sources-refresh").trigger("click");
    expect(single.emitted("refresh-pdf-sources")).toEqual([[paper]]);
  });

  it("shows PDF sources only after detailed information is opened", async () => {
    const pinia = createTestPinia();
    const paper = makePaper({ attachments: [] });
    const source: LibraryPdfSource = {
      url: "https://www.nature.com/articles/s41586-026-0001-1.pdf",
      label: "Nature",
      kind: "publisher",
      isPreprint: false,
    };
    const wrapper = mountWithI18n(LibraryDetailsPanel, {
      props: { paper, collections: [], pdfSources: [source] },
      global: { plugins: [pinia] },
    });

    const infoButton = wrapper.find(".library-details-info-btn");
    expect(infoButton.attributes("aria-pressed")).toBe("false");
    expect(wrapper.find(".library-pdf-sources").exists()).toBe(false);

    await openDetailedInfo(wrapper);
    expect(wrapper.find(".library-details-info-btn").attributes("aria-pressed")).toBe("true");
    expect(wrapper.find(".library-pdf-sources").exists()).toBe(true);
    expect(wrapper.findAll(".library-pdf-source-item")).toHaveLength(1);

    await openDetailedInfo(wrapper);
    expect(wrapper.find(".library-details-info-btn").attributes("aria-pressed")).toBe("false");
    expect(wrapper.find(".library-pdf-sources").exists()).toBe(false);
  });
});
