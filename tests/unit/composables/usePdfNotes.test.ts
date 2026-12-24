import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { usePdfNotes } from "../../../src/composables/usePdfNotes";
import type { PdfAnnotation } from "../../../src/types/api";
import { deferred } from "../helpers";

function annotation(id: string, note = ""): PdfAnnotation {
  return {
    id,
    paperId: "p1",
    pageIndex: 0,
    kind: "highlight",
    color: "#ffd84d",
    quads: [[0, 0, 10, 0, 10, 5, 0, 5]],
    pages: [],
    quote: "quote",
    note,
    createdAt: "2026-01-01T00:00:00Z",
  };
}

function inputEvent(value: string): Event {
  return { target: { value } } as unknown as Event;
}

function setup(initial: PdfAnnotation[] = [annotation("a1", "old")], paperId: string | null = "p1") {
  let items = initial;
  let target: string | null = paperId;
  const updateAnnotation = vi.fn(async (_paperId: string, annotationId: string, patch: { note: string }) => {
    const next = annotation(annotationId, patch.note);
    items = items.map((item) => (item.id === annotationId ? { ...item, note: patch.note } : item));
    return next;
  });
  const onSaveError = vi.fn();
  const notes = usePdfNotes({
    targetPaperId: () => target,
    annotations: () => items,
    updateAnnotation,
    onSaveError,
  });
  return {
    notes,
    updateAnnotation,
    onSaveError,
    setItems: (next: PdfAnnotation[]) => { items = next; },
    setTarget: (next: string | null) => { target = next; },
  };
}

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  vi.useRealTimers();
});

describe("usePdfNotes drafts", () => {
  it("syncs drafts from annotations without overwriting existing drafts", () => {
    const { notes } = setup([annotation("a1", "hello"), annotation("a2", "")]);
    notes.syncDrafts();
    expect(notes.draftNotes).toEqual({ a1: "hello", a2: "" });

    notes.draftNotes.a1 = "edited";
    notes.syncDrafts();
    expect(notes.draftNotes.a1).toBe("edited");
  });

  it("clears all timers and draft state", async () => {
    const { notes, updateAnnotation } = setup();
    notes.syncDrafts();
    notes.onNoteInput(annotation("a1", "old"), inputEvent("dirty"));
    notes.savedNotice.a1 = "saved";

    notes.clearNoteState();
    expect(notes.draftNotes).toEqual({});
    expect(notes.savedNotice).toEqual({});

    await vi.advanceTimersByTimeAsync(1000);
    expect(updateAnnotation).not.toHaveBeenCalled();
  });

  it("records input drafts immediately and saves after the 650ms debounce", async () => {
    const { notes, updateAnnotation } = setup([annotation("a1", "old")]);
    notes.syncDrafts();
    notes.onNoteInput(annotation("a1", "old"), inputEvent("updated"));

    expect(notes.draftNotes.a1).toBe("updated");
    expect(notes.savedNotice.a1).toBeUndefined();

    await vi.advanceTimersByTimeAsync(649);
    expect(updateAnnotation).not.toHaveBeenCalled();

    await vi.advanceTimersByTimeAsync(1);
    expect(updateAnnotation).toHaveBeenCalledWith("p1", "a1", { note: "updated" });
    expect(notes.savedNotice.a1).toBe("saved");
  });

  it("resets the debounce when typing again before it fires", async () => {
    const { notes, updateAnnotation } = setup();
    notes.syncDrafts();
    const a1 = annotation("a1", "old");
    notes.onNoteInput(a1, inputEvent("first"));
    await vi.advanceTimersByTimeAsync(400);
    notes.onNoteInput(a1, inputEvent("second"));
    await vi.advanceTimersByTimeAsync(649);
    expect(updateAnnotation).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(updateAnnotation).toHaveBeenCalledTimes(1);
    expect(updateAnnotation).toHaveBeenCalledWith("p1", "a1", { note: "second" });
  });

  it("clears the saved notice when editing after a save", async () => {
    const { notes } = setup();
    notes.syncDrafts();
    const a1 = annotation("a1", "old");
    notes.onNoteInput(a1, inputEvent("updated"));
    await vi.advanceTimersByTimeAsync(650);
    expect(notes.savedNotice.a1).toBe("saved");
    notes.onNoteInput(a1, inputEvent("updated again"));
    expect(notes.savedNotice.a1).toBeUndefined();
  });
});

describe("usePdfNotes flush and saves", () => {
  it("skips the IPC call when the draft matches the persisted note", async () => {
    const { notes, updateAnnotation } = setup([annotation("a1", "same")]);
    notes.syncDrafts();
    notes.savedNotice.a1 = "saving";
    notes.flushNote(annotation("a1", "same"));
    await vi.advanceTimersByTimeAsync(50);
    expect(updateAnnotation).not.toHaveBeenCalled();
    expect(notes.savedNotice.a1).toBe("saved");
  });

  it("skips the IPC call when the trimmed draft equals the persisted note", async () => {
    const { notes, updateAnnotation } = setup([annotation("a1", "same")]);
    notes.onNoteInput(annotation("a1", "same"), inputEvent("  same  "));
    notes.flushNote(annotation("a1", "same"));
    await vi.advanceTimersByTimeAsync(700);
    expect(updateAnnotation).not.toHaveBeenCalled();
  });

  it("does not save when no paper target is available or the draft is unknown", async () => {
    const { notes, updateAnnotation, setTarget } = setup();
    notes.syncDrafts();
    setTarget(null);
    notes.onNoteInput(annotation("a1", "old"), inputEvent("new"));
    notes.flushNote(annotation("a1", "old"));
    await vi.advanceTimersByTimeAsync(50);
    expect(updateAnnotation).not.toHaveBeenCalled();

    setTarget("p1");
    notes.flushNote(annotation("ghost", ""));
    await vi.advanceTimersByTimeAsync(50);
    expect(updateAnnotation).not.toHaveBeenCalled();
  });

  it("flushes dirty notes immediately and marks saving state", async () => {
    const { notes, updateAnnotation } = setup();
    notes.syncDrafts();
    const pending = deferred<PdfAnnotation>();
    updateAnnotation.mockReturnValueOnce(pending.promise);
    const a1 = annotation("a1", "old");
    notes.onNoteInput(a1, inputEvent("quick"));

    notes.flushNote(a1);
    expect(notes.savedNotice.a1).toBe("saving");
    expect(updateAnnotation).toHaveBeenCalledWith("p1", "a1", { note: "quick" });

    pending.resolve(annotation("a1", "quick"));
    await vi.advanceTimersByTimeAsync(0);
    expect(notes.savedNotice.a1).toBe("saved");

    // The debounce timer was cleared by flushNote, so no second save happens.
    await vi.advanceTimersByTimeAsync(1000);
    expect(updateAnnotation).toHaveBeenCalledTimes(1);
  });

  it("keeps the latest draft when edits arrive during an in-flight save", async () => {
    const { notes, updateAnnotation } = setup();
    notes.syncDrafts();
    const firstSave = deferred<PdfAnnotation>();
    const secondSave = deferred<PdfAnnotation>();
    updateAnnotation
      .mockReturnValueOnce(firstSave.promise)
      .mockReturnValueOnce(secondSave.promise);
    const a1 = annotation("a1", "old");
    notes.onNoteInput(a1, inputEvent("first"));
    await vi.advanceTimersByTimeAsync(650);
    expect(updateAnnotation).toHaveBeenCalledWith("p1", "a1", { note: "first" });
    expect(notes.savedNotice.a1).toBe("saving");

    notes.onNoteInput(a1, inputEvent("second"));
    notes.flushNote(a1);
    expect(updateAnnotation).toHaveBeenCalledTimes(1);

    firstSave.resolve(annotation("a1", "first"));
    await vi.advanceTimersByTimeAsync(0);
    expect(notes.draftNotes.a1).toBe("second");
    expect(notes.savedNotice.a1).toBe("saving");
    expect(updateAnnotation).toHaveBeenCalledTimes(2);
    expect(updateAnnotation).toHaveBeenLastCalledWith("p1", "a1", { note: "second" });

    secondSave.resolve(annotation("a1", "second"));
    await vi.advanceTimersByTimeAsync(0);
    expect(notes.savedNotice.a1).toBe("saved");
  });

  it("schedules a follow-up save when the draft changes while saving without a pending flush", async () => {
    const { notes, updateAnnotation } = setup();
    notes.syncDrafts();
    const firstSave = deferred<PdfAnnotation>();
    updateAnnotation
      .mockReturnValueOnce(firstSave.promise)
      .mockResolvedValueOnce(annotation("a1", "second"));
    const a1 = annotation("a1", "old");
    notes.onNoteInput(a1, inputEvent("first"));
    await vi.advanceTimersByTimeAsync(650);

    notes.draftNotes.a1 = "second";
    firstSave.resolve(annotation("a1", "first"));
    await vi.advanceTimersByTimeAsync(0);
    expect(notes.savedNotice.a1).toBe("unsaved");
    expect(updateAnnotation).toHaveBeenCalledTimes(1);

    await vi.advanceTimersByTimeAsync(650);
    expect(updateAnnotation).toHaveBeenCalledTimes(2);
    expect(updateAnnotation).toHaveBeenLastCalledWith("p1", "a1", { note: "second" });
    expect(notes.savedNotice.a1).toBe("saved");
  });

  it("reports save errors and allows retrying through flushAllNotes", async () => {
    const { notes, updateAnnotation, onSaveError } = setup();
    notes.syncDrafts();
    updateAnnotation
      .mockRejectedValueOnce(new Error("disk full"))
      .mockResolvedValueOnce(annotation("a1", "retry"));
    const a1 = annotation("a1", "old");
    notes.onNoteInput(a1, inputEvent("retry"));
    await vi.advanceTimersByTimeAsync(650);
    expect(onSaveError).toHaveBeenCalledWith("disk full");
    expect(notes.savedNotice.a1).toBe("error");

    notes.flushAllNotes();
    expect(updateAnnotation).toHaveBeenCalledTimes(2);
    await vi.advanceTimersByTimeAsync(0);
    expect(notes.savedNotice.a1).toBe("saved");
  });

  it("flushes every dirty or debouncing annotation with flushAllNotes", async () => {
    const { notes, updateAnnotation } = setup([annotation("a1", "one"), annotation("a2", "two")]);
    notes.syncDrafts();
    const a1 = annotation("a1", "one");
    const a2 = annotation("a2", "two");
    notes.onNoteInput(a1, inputEvent("one!"));
    notes.onNoteInput(a2, inputEvent("two!"));

    notes.flushAllNotes();
    expect(updateAnnotation).toHaveBeenCalledTimes(2);
    expect(updateAnnotation).toHaveBeenCalledWith("p1", "a1", { note: "one!" });
    expect(updateAnnotation).toHaveBeenCalledWith("p1", "a2", { note: "two!" });

    await vi.advanceTimersByTimeAsync(0);
    expect(notes.savedNotice.a1).toBe("saved");
    expect(notes.savedNotice.a2).toBe("saved");

    await vi.advanceTimersByTimeAsync(1000);
    expect(updateAnnotation).toHaveBeenCalledTimes(2);
  });

  it("waits for in-flight saves to finish in flushAllNotesComplete", async () => {
    const { notes, updateAnnotation } = setup();
    notes.syncDrafts();
    const pending = deferred<PdfAnnotation>();
    updateAnnotation.mockReturnValueOnce(pending.promise);
    const a1 = annotation("a1", "old");
    notes.onNoteInput(a1, inputEvent("saving"));
    await vi.advanceTimersByTimeAsync(650);

    let completed = false;
    const complete = notes.flushAllNotesComplete().then(() => { completed = true; });
    await vi.advanceTimersByTimeAsync(16);
    expect(completed).toBe(false);

    pending.resolve(annotation("a1", "saving"));
    await vi.advanceTimersByTimeAsync(50);
    await complete;
    expect(completed).toBe(true);
    expect(notes.savedNotice.a1).toBe("saved");
  });

  it("clears timers and drafts for removed annotations", async () => {
    const { notes, updateAnnotation } = setup();
    notes.syncDrafts();
    const a1 = annotation("a1", "old");
    notes.onNoteInput(a1, inputEvent("dirty"));
    notes.savedNotice.a1 = "unsaved";
    notes.removeNoteState("a1");
    expect(notes.draftNotes.a1).toBeUndefined();
    expect(notes.savedNotice.a1).toBeUndefined();
    await vi.advanceTimersByTimeAsync(1000);
    expect(updateAnnotation).not.toHaveBeenCalled();
  });

  it("cancels pending debounced saves", async () => {
    const { notes, updateAnnotation } = setup();
    notes.syncDrafts();
    notes.onNoteInput(annotation("a1", "old"), inputEvent("dirty"));
    notes.cancelPendingNote("a1");
    await vi.advanceTimersByTimeAsync(1000);
    expect(updateAnnotation).not.toHaveBeenCalled();
  });

  it("seeds notes for newly created annotations without marking them dirty", async () => {
    const { notes, updateAnnotation } = setup([annotation("created", "seed note")]);
    notes.seedCreatedNote(annotation("created", "seed note"));
    expect(notes.draftNotes.created).toBe("seed note");
    expect(notes.savedNotice.created).toBeUndefined();
    notes.savedNotice.created = "saving";
    notes.flushNote(annotation("created", "seed note"));
    await vi.advanceTimersByTimeAsync(50);
    expect(updateAnnotation).not.toHaveBeenCalled();
    expect(notes.savedNotice.created).toBe("saved");
  });
});
