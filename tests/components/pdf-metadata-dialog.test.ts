import { describe, expect, it } from "vitest";
import PdfMetadataDialog from "../../src/components/paper/PdfMetadataDialog.vue";
import type { PdfMetadataResponse } from "../../src/types/api";
import { mountWithI18n } from "./helpers";
import { translate as t } from "../../src/i18n";

const METADATA: PdfMetadataResponse = {
  ok: true,
  paperId: "p1",
  fileName: "paper.pdf",
  fileSize: 1536,
  pageCount: 7,
  title: "  Deep Learning  ",
  author: "Alice",
  subject: "Subject",
  keywords: "k1, k2",
  creator: "",
  producer: null,
  creationDate: "2024-01-02",
  modificationDate: null,
};

function mountDialog(props: Record<string, unknown> = {}) {
  return mountWithI18n(PdfMetadataDialog, {
    props: { active: true, loading: false, error: "", metadata: null, ...props },
  });
}

describe("PdfMetadataDialog", () => {
  it("renders dialog structure, close button and backdrop emits", async () => {
    const wrapper = mountDialog();
    const section = wrapper.find("section.pdf-metadata-dialog");
    expect(section.exists()).toBe(true);
    expect(section.attributes("id")).toBe("pdf-metadata-panel");
    expect(section.attributes("role")).toBe("dialog");
    expect(section.attributes("aria-modal")).toBe("true");
    expect(section.attributes("aria-label")).toBe(t("pdfViewer.metadata.panelTitle"));
    expect(section.find(".pdf-metadata-head strong").text()).toBe(t("pdfViewer.metadata.panelTitle"));

    const close = section.find("button.pdf-metadata-close");
    expect(close.attributes("id")).toBe("pdf-metadata-close");
    expect(close.attributes("aria-label")).toBe(t("common.close"));
    expect(close.attributes("data-tooltip")).toBe(t("common.close"));
    expect(close.find(".icon-svg").exists()).toBe(true);
    await close.trigger("click");
    expect(wrapper.emitted("close")).toHaveLength(1);

    await wrapper.find(".pdf-metadata-backdrop").trigger("click");
    expect(wrapper.emitted("close")).toHaveLength(2);
  });

  it("omits DOM ids when inactive and renders empty body without metadata", () => {
    const wrapper = mountDialog({ active: false, metadata: null });
    expect(wrapper.find("section.pdf-metadata-dialog").attributes("id")).toBeUndefined();
    expect(wrapper.find("button.pdf-metadata-close").attributes("id")).toBeUndefined();
    expect(wrapper.find(".pdf-metadata-body").text()).toBe("");
    expect(wrapper.find(".pdf-overlay-hint").exists()).toBe(false);
  });

  it("renders loading state with precedence over error and metadata", () => {
    const wrapper = mountDialog({ loading: true, error: "失败了", metadata: METADATA });
    const hint = wrapper.find(".pdf-overlay-hint");
    expect(hint.attributes("role")).toBe("status");
    expect(hint.text()).toBe(t("pdfViewer.metadata.loading"));
    expect(wrapper.find(".pdf-overlay-hint.is-error").exists()).toBe(false);
    expect(wrapper.find(".pdf-metadata-list").exists()).toBe(false);
  });

  it("renders error state with retry emit", async () => {
    const wrapper = mountDialog({ loading: false, error: "解析失败", metadata: METADATA });
    const hint = wrapper.find(".pdf-overlay-hint.is-error");
    expect(hint.exists()).toBe(true);
    expect(hint.attributes("role")).toBe("alert");
    expect(hint.text()).toContain("解析失败");
    const retry = hint.find("button.text-btn");
    expect(retry.text()).toBe(t("common.retry"));
    await retry.trigger("click");
    expect(wrapper.emitted("retry")).toHaveLength(1);
    expect(wrapper.find(".pdf-metadata-list").exists()).toBe(false);
  });

  it("renders document metadata rows in expected order and skips empty fields", () => {
    const wrapper = mountDialog({ metadata: METADATA });
    expect(wrapper.find(".pdf-metadata-empty").exists()).toBe(false);
    const rows = wrapper.findAll(".pdf-metadata-row");
    expect(rows.map((row) => row.attributes("data-metadata-key"))).toEqual([
      "title",
      "author",
      "subject",
      "keywords",
      "creationDate",
      "pageCount",
      "fileSize",
      "fileName",
    ]);
    const first = rows[0];
    expect(first.find("dt").text()).toBe(t("pdfViewer.metadata.title"));
    expect(first.find("dd").text()).toBe("Deep Learning");
    expect(rows[5].find("dt").text()).toBe(t("pdfViewer.metadata.pageCount"));
    expect(rows[5].find("dd").text()).toBe("7");
    expect(rows[6].find("dt").text()).toBe(t("pdfViewer.metadata.fileSize"));
    expect(rows[6].find("dd").text()).toBe("1.5 KB");
    expect(rows[7].find("dt").text()).toBe(t("pdfViewer.metadata.fileName"));
    expect(rows[7].find("dd").text()).toBe("paper.pdf");
  });

  it("shows empty hint when no document fields exist but still lists file info", () => {
    const wrapper = mountDialog({
      metadata: {
        ok: true,
        paperId: "p2",
        fileName: "",
        fileSize: 0,
        pageCount: 2,
        title: null,
        author: "  ",
        subject: null,
        keywords: null,
        creator: null,
        producer: null,
        creationDate: null,
        modificationDate: null,
      },
    });
    expect(wrapper.find(".pdf-metadata-empty").text()).toBe(t("pdfViewer.metadata.empty"));
    const rows = wrapper.findAll(".pdf-metadata-row");
    expect(rows.map((row) => row.attributes("data-metadata-key"))).toEqual(["pageCount", "fileSize"]);
    expect(rows[1].find("dd").text()).toBe("0 B");
  });
});
