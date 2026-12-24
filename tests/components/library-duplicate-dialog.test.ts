import { describe, expect, it } from "vitest";
import { nextTick } from "vue";
import LibraryDuplicateDialog from "../../src/components/library/LibraryDuplicateDialog.vue";
import type {
  LibraryAttachment,
  LibraryDuplicateCandidate,
  LibraryPaperItem,
  LibraryPaperMetadata,
} from "../../src/types/api";
import { keydown, mountWithI18n, pointerdown } from "./helpers";
import { translate as t } from "../../src/i18n";

function attachment(partial: Partial<LibraryAttachment> = {}): LibraryAttachment {
  return {
    id: "att1",
    kind: "pdf",
    displayName: "first.pdf",
    sizeBytes: 1536,
    pageCount: 5,
    ...partial,
  };
}

function candidate(
  id: string,
  paper: Partial<LibraryPaperItem>,
  reasons: string[] = ["doi"],
): LibraryDuplicateCandidate {
  return {
    paper: {
      id,
      title: `Paper ${id}`,
      published: "2024-02-03T00:00:00Z",
      journal: "Nature",
      doi: "10.1000/test",
      method: "",
      contribution: "",
      dataCode: "",
      links: [],
      tags: [],
      authors: ["Alice", "Bob", "Carol", "Dave", "Eve"],
      attachments: [],
      userTags: [],
      collectionIds: [],
      ...paper,
    },
    matchReasons: reasons,
  };
}

const METADATA: LibraryPaperMetadata = {
  doi: "https://doi.org/10.1000/TEST",
  title: "Incoming Paper",
  authors: ["Author"],
  journal: "Incoming Journal",
  published: "2024-01-01",
  keywords: [],
};

const ATT1 = attachment();
const ATT2 = attachment({ id: "att2", displayName: "second.pdf", sizeBytes: 2048, pageCount: null });

const CANDIDATE_A = candidate("lp1", {
  title: "Existing One",
  attachments: [ATT1, ATT2],
  doi: "10.1000/test",
}, ["doi", "title", "similarTitle"]);

const CANDIDATE_B = candidate("lp2", {
  title: "Other Paper",
  journal: "Science",
  doi: "10.1000/other",
  authors: ["Zed"],
  published: "2023-05-06T12:00:00Z",
}, ["title"]);

const CANDIDATE_LOCAL = candidate("lp3", {
  title: "Local Paper",
  journal: "Library",
  doi: "local:abc",
  authors: [],
  published: "",
}, ["unknownReason"]);

async function settle(): Promise<void> {
  await nextTick();
  await nextTick();
  await nextTick();
}

function q<T extends Element>(selector: string): T {
  const el = document.body.querySelector<T>(selector);
  if (!el) throw new Error(`missing element: ${selector}`);
  return el;
}

function qa<T extends Element>(selector: string): T[] {
  return [...document.body.querySelectorAll<T>(selector)];
}

function mountDialog(props: Record<string, unknown> = {}) {
  return mountWithI18n(LibraryDuplicateDialog, {
    props: {
      open: true,
      metadata: METADATA,
      candidates: [CANDIDATE_A, CANDIDATE_B],
      ...props,
    },
  });
}

function chooseRadio(selector: string): void {
  const radio = q<HTMLInputElement>(selector);
  radio.checked = true;
  radio.dispatchEvent(new Event("change", { bubbles: true }));
}

describe("LibraryDuplicateDialog", () => {
  it("renders candidates, metadata, matches, attachments and default replace selection", async () => {
    mountDialog();
    await settle();

    const dialog = q<HTMLElement>(".duplicate-dialog");
    expect(dialog.getAttribute("role")).toBe("dialog");
    expect(dialog.getAttribute("aria-labelledby")).toBe("duplicate-dialog-title");
    const heading = q<HTMLElement>("#duplicate-dialog-title");
    expect(heading.textContent).toBe(t("library.duplicateTitle"));
    expect(dialog.querySelector(".duplicate-head-icon")).not.toBeNull();
    expect(dialog.querySelector(".duplicate-intro")?.textContent).toBe(t("library.duplicateIntro"));

    const source = q<HTMLElement>(".duplicate-source");
    expect(source.querySelector(".duplicate-source-label")?.textContent).toBe(
      t("library.duplicateSourceLabel"),
    );
    expect(source.querySelector(".duplicate-source-title")?.textContent).toBe("Incoming Paper");
    expect(source.querySelector(".duplicate-source-doi")?.textContent).toBe("DOI https://doi.org/10.1000/TEST");

    const group = q<HTMLElement>(".duplicate-candidates");
    expect(group.getAttribute("role")).toBe("radiogroup");
    expect(group.getAttribute("aria-label")).toBe(t("library.duplicateCandidatesLabel"));
    const cards = qa<HTMLElement>(".duplicate-candidate");
    expect(cards).toHaveLength(2);
    expect(cards[0].classList.contains("is-selected")).toBe(true);
    expect(cards[1].classList.contains("is-selected")).toBe(false);

    const radios = qa<HTMLInputElement>("input[name='duplicate-candidate']");
    expect(radios.map((r) => r.value)).toEqual(["lp1", "lp2"]);
    expect(radios[0].checked).toBe(true);
    expect(radios[1].checked).toBe(false);

    expect(cards[0].querySelector(".duplicate-candidate-title")?.textContent).toBe("Existing One");
    expect(cards[0].querySelector(".duplicate-jump-btn")?.textContent).toContain(
      t("library.duplicateOpenDetails"),
    );
    const metaA = cards[0].querySelector(".duplicate-candidate-meta")?.textContent;
    expect(metaA).toContain("Alice, Bob, Carol, Dave");
    expect(metaA).not.toContain("Eve");
    expect(metaA).toContain("Nature");
    expect(metaA).toContain("2024-02-03");
    expect(metaA).toContain("DOI 10.1000/test");
    const badgesA = [...cards[0].querySelectorAll(".duplicate-match-badge")].map((el) => el.textContent);
    expect(badgesA).toEqual([
      t("library.duplicateMatchDoi"),
      t("library.duplicateMatchTitle"),
      t("library.duplicateMatchSimilarTitle"),
    ]);
    expect(cards[0].querySelector(".duplicate-existing-label")?.textContent).toBe(
      t("library.duplicateExistingPdfs", { count: 2 }),
    );
    const chips = [...cards[0].querySelectorAll(".duplicate-pdf-chip")];
    expect(chips).toHaveLength(2);
    expect(chips[0].querySelector(".duplicate-pdf-name")?.textContent).toBe("first.pdf");
    expect(chips[0].querySelector(".duplicate-pdf-meta")?.textContent).toBe(
      t("library.duplicatePageInfo", { pages: 5, size: "1.5 KB" }),
    );
    expect(chips[1].querySelector(".duplicate-pdf-meta")?.textContent).toBe(
      t("library.duplicateNoPages", { size: "2 KB" }),
    );
    expect(cards[1].querySelector(".duplicate-no-pdfs")?.textContent).toBe(t("library.noAttachments"));

    const actions = q<HTMLElement>(".duplicate-actions");
    expect(actions.querySelector("h3")?.textContent).toBe(t("library.duplicateChooseAction"));
    const actionRadios = [...actions.querySelectorAll<HTMLInputElement>("input[name='duplicate-action']")];
    expect(actionRadios.map((r) => r.value)).toEqual(["replace", "add", "new"]);
    expect(actionRadios[0].checked).toBe(true);
    expect(actionRadios[2].disabled).toBe(true);
    expect(actionRadios[2].closest(".duplicate-action-option")?.classList.contains("is-disabled")).toBe(true);
    const hints = [...actions.querySelectorAll(".duplicate-action-hint")].map((el) => el.textContent);
    expect(hints[2]).toBe(t("library.duplicateActionNewBlocked"));

    const replaceRadios = qa<HTMLInputElement>("input[name='duplicate-replace-attachment']");
    expect(replaceRadios.map((r) => r.value)).toEqual(["att1", "att2"]);
    expect(replaceRadios[0].checked).toBe(true);

    const confirm = q<HTMLButtonElement>(".duplicate-confirm-btn");
    expect(confirm.disabled).toBe(false);
    expect(confirm.textContent?.trim()).toBe(t("library.duplicateConfirmReplace"));
  });

  it("confirms replace with a chosen attachment", async () => {
    const wrapper = mountDialog();
    await settle();
    chooseRadio("input[name='duplicate-replace-attachment'][value='att2']");
    await settle();
    const replaceLabel = q<HTMLElement>("input[name='duplicate-replace-attachment'][value='att2']")
      .closest(".duplicate-replace-option");
    expect(replaceLabel?.classList.contains("is-selected")).toBe(true);

    q<HTMLButtonElement>(".duplicate-confirm-btn").click();
    await nextTick();
    expect(wrapper.emitted("confirm")).toEqual([[{
      action: "replaceAttachment",
      paperId: "lp1",
      attachmentId: "att2",
    }]]);
  });

  it("confirms addToPaper and hides replace list", async () => {
    const wrapper = mountDialog();
    await settle();
    chooseRadio("input[name='duplicate-action'][value='add']");
    await settle();
    expect(qa("input[name='duplicate-replace-attachment']")).toHaveLength(0);
    const addOption = q<HTMLElement>("input[name='duplicate-action'][value='add']")
      .closest(".duplicate-action-option");
    expect(addOption?.classList.contains("is-selected")).toBe(true);
    const confirm = q<HTMLButtonElement>(".duplicate-confirm-btn");
    expect(confirm.textContent?.trim()).toBe(t("library.duplicateConfirm"));
    confirm.click();
    await nextTick();
    expect(wrapper.emitted("confirm")).toEqual([[{
      action: "addToPaper",
      paperId: "lp1",
      attachmentId: null,
    }]]);
  });

  it("selects another candidate, resets action, jumps and confirms new paper", async () => {
    const wrapper = mountDialog();
    await settle();
    chooseRadio("input[name='duplicate-candidate'][value='lp2']");
    await settle();
    const cards = qa<HTMLElement>(".duplicate-candidate");
    expect(cards[0].classList.contains("is-selected")).toBe(false);
    expect(cards[1].classList.contains("is-selected")).toBe(true);
    expect(qa("input[name='duplicate-replace-attachment']")).toHaveLength(0);
    expect(q<HTMLInputElement>("input[name='duplicate-action'][value='add']").checked).toBe(true);
    expect(q<HTMLInputElement>("input[name='duplicate-action'][value='new']").disabled).toBe(false);
    const hintNew = [...document.body.querySelectorAll(".duplicate-action-hint")].at(-1)?.textContent;
    expect(hintNew).toBe(t("library.duplicateActionNewHint"));

    cards[1].querySelector<HTMLButtonElement>(".duplicate-jump-btn")!.click();
    expect(wrapper.emitted("jump")).toEqual([[CANDIDATE_B.paper]]);

    chooseRadio("input[name='duplicate-action'][value='new']");
    await settle();
    expect(q<HTMLButtonElement>(".duplicate-confirm-btn").disabled).toBe(false);
    q<HTMLButtonElement>(".duplicate-confirm-btn").click();
    await nextTick();
    expect(wrapper.emitted("confirm")).toEqual([[{
      action: "new",
      paperId: null,
      attachmentId: null,
    }]]);
  });

  it("renders candidate without attachments using add by default", async () => {
    const wrapper = mountDialog({ candidates: [CANDIDATE_B] });
    await settle();
    expect(qa("input[name='duplicate-action']").map((r) => (r as HTMLInputElement).value)).toEqual([
      "add",
      "new",
    ]);
    expect(q<HTMLInputElement>("input[name='duplicate-action'][value='add']").checked).toBe(true);
    expect(q(".duplicate-confirm-btn").textContent?.trim()).toBe(t("library.duplicateConfirm"));
    q<HTMLButtonElement>(".duplicate-confirm-btn").click();
    await nextTick();
    expect(wrapper.emitted("confirm")).toEqual([[{
      action: "addToPaper",
      paperId: "lp2",
      attachmentId: null,
    }]]);
  });

  it("renders local DOI and fallback match labels without source metadata", async () => {
    mountDialog({ metadata: null, candidates: [CANDIDATE_LOCAL] });
    await settle();
    expect(document.body.querySelector(".duplicate-source")).toBeNull();
    const card = q<HTMLElement>(".duplicate-candidate");
    expect(card.querySelector(".duplicate-candidate-meta")).toBeNull();
    expect(card.querySelector(".duplicate-match-badge")?.textContent).toBe(
      t("library.duplicateMatchSimilarTitle"),
    );
    const newRadio = q<HTMLInputElement>("input[name='duplicate-action'][value='new']");
    expect(newRadio.disabled).toBe(false);
  });

  it("handles empty candidates with disabled confirm and no action section", async () => {
    const wrapper = mountDialog({ candidates: [] });
    await settle();
    expect(qa(".duplicate-candidate")).toHaveLength(0);
    expect(document.body.querySelector(".duplicate-actions")).toBeNull();
    const confirm = q<HTMLButtonElement>(".duplicate-confirm-btn");
    expect(confirm.disabled).toBe(true);
    confirm.click();
    await nextTick();
    expect(wrapper.emitted("confirm")).toBeUndefined();
  });

  it("emits close from cancel, close button, Escape and overlay", async () => {
    const wrapper = mountDialog();
    await settle();
    q<HTMLButtonElement>(".duplicate-cancel-btn").click();
    q<HTMLButtonElement>(".app-modal-close").click();
    keydown(q<HTMLElement>(".duplicate-dialog"), "Escape");
    pointerdown(q<HTMLElement>(".app-modal-overlay"));
    await nextTick();
    expect(wrapper.emitted("close")).toHaveLength(4);
  });

  it("disables all interactions and blocks close when busy", async () => {
    const wrapper = mountDialog({ busy: true });
    await settle();
    const dialog = q<HTMLElement>(".duplicate-dialog");
    expect(dialog.getAttribute("aria-busy")).toBe("true");
    expect(q<HTMLButtonElement>(".app-modal-close").disabled).toBe(true);
    expect(q<HTMLButtonElement>(".duplicate-cancel-btn").disabled).toBe(true);
    const confirm = q<HTMLButtonElement>(".duplicate-confirm-btn");
    expect(confirm.disabled).toBe(true);
    expect(confirm.textContent).toContain(t("library.duplicateBusy"));
    expect(confirm.querySelector(".icon-svg")?.classList.contains("is-spinning")).toBe(true);
    expect(q<HTMLInputElement>("input[name='duplicate-candidate']").disabled).toBe(true);
    expect(q<HTMLButtonElement>(".duplicate-jump-btn").disabled).toBe(true);
    qa<HTMLInputElement>("input[name='duplicate-action']").forEach((radio) => {
      expect(radio.disabled).toBe(true);
    });

    q<HTMLButtonElement>(".duplicate-cancel-btn").click();
    q<HTMLButtonElement>(".app-modal-close").click();
    keydown(dialog, "Escape");
    pointerdown(q<HTMLElement>(".app-modal-overlay"));
    await nextTick();
    expect(wrapper.emitted("close")).toBeUndefined();
    expect(wrapper.emitted("confirm")).toBeUndefined();
  });
});
