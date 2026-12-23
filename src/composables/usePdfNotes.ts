import { reactive } from "vue";
import { errorMessage } from "../domain";
import type { PdfAnnotation } from "../types/api";

export type NoteSaveState = "saving" | "saved" | "unsaved" | "error";

interface PdfNotesOptions {
  targetPaperId: () => string | null;
  annotations: () => PdfAnnotation[];
  updateAnnotation: (
    paperId: string,
    annotationId: string,
    patch: { note: string },
  ) => Promise<PdfAnnotation>;
  onSaveError: (message: string) => void;
}

/** Debounced note drafts, persistence feedback and retry handling per annotation. */
export function usePdfNotes(options: PdfNotesOptions) {
  const draftNotes = reactive<Record<string, string>>({});
  const noteDirty = reactive<Record<string, boolean>>({});
  const savedNotice = reactive<Record<string, NoteSaveState | undefined>>({});
  const noteTimers = new Map<string, number>();
  const notePending = new Map<string, { paperId: string; note: string }>();
  const noteSaving = reactive<Record<string, boolean>>({});

  function syncDrafts(): void {
    for (const item of options.annotations()) {
      if (!(item.id in draftNotes)) draftNotes[item.id] = item.note;
    }
  }

  function clearNoteState(): void {
    for (const timer of noteTimers.values()) window.clearTimeout(timer);
    noteTimers.clear();
    for (const key of Object.keys(draftNotes)) delete draftNotes[key];
    for (const key of Object.keys(noteDirty)) delete noteDirty[key];
    for (const key of Object.keys(savedNotice)) delete savedNotice[key];
    for (const key of Object.keys(noteSaving)) delete noteSaving[key];
  }

  function clearNoteTimer(annotationId: string): void {
    const timer = noteTimers.get(annotationId);
    if (timer !== undefined) {
      window.clearTimeout(timer);
      noteTimers.delete(annotationId);
    }
  }

  function scheduleNoteSave(annotationId: string): void {
    clearNoteTimer(annotationId);
    noteTimers.set(
      annotationId,
      window.setTimeout(() => {
        noteTimers.delete(annotationId);
        void persistNote(annotationId);
      }, 650),
    );
  }

  async function persistNote(
    annotationId: string,
    paperIdOverride?: string,
    noteOverride?: string,
  ): Promise<void> {
    const target = paperIdOverride ?? options.targetPaperId();
    if (!target) return;
    const annotation = options.annotations().find((item) => item.id === annotationId);
    const draft = noteOverride ?? draftNotes[annotationId] ?? annotation?.note;
    if (draft === undefined) return;
    if (noteSaving[annotationId]) {
      notePending.set(annotationId, { paperId: target, note: draft });
      return;
    }
    if (noteOverride === undefined && annotation && draft.trim() === annotation.note) {
      if (annotationId in noteDirty) noteDirty[annotationId] = false;
      if (savedNotice[annotationId] === "saving") savedNotice[annotationId] = "saved";
      return;
    }
    noteSaving[annotationId] = true;
    if (annotationId in draftNotes) savedNotice[annotationId] = "saving";
    try {
      const updated = await options.updateAnnotation(target, annotationId, { note: draft });
      if (annotationId in draftNotes) {
        const currentDraft = draftNotes[annotationId] ?? "";
        if (currentDraft.trim() === updated.note) {
          noteDirty[annotationId] = false;
          savedNotice[annotationId] = "saved";
        } else {
          noteDirty[annotationId] = true;
          savedNotice[annotationId] = "unsaved";
          if (!notePending.has(annotationId)) scheduleNoteSave(annotationId);
        }
      }
    } catch (error) {
      if (annotationId in draftNotes) savedNotice[annotationId] = "error";
      options.onSaveError(errorMessage(error));
    } finally {
      noteSaving[annotationId] = false;
      const pending = notePending.get(annotationId);
      if (pending) {
        notePending.delete(annotationId);
        void persistNote(annotationId, pending.paperId, pending.note);
      }
    }
  }

  function flushNote(annotation: PdfAnnotation): void {
    clearNoteTimer(annotation.id);
    void persistNote(annotation.id);
  }

  function onNoteInput(annotation: PdfAnnotation, event: Event): void {
    const value = (event.target as HTMLTextAreaElement).value;
    draftNotes[annotation.id] = value;
    noteDirty[annotation.id] = true;
    delete savedNotice[annotation.id];
    scheduleNoteSave(annotation.id);
  }

  function flushAllNotes(): void {
    const ids = new Set<string>([
      ...noteTimers.keys(),
      ...Object.keys(noteDirty).filter((id) => noteDirty[id]),
    ]);
    for (const id of ids) {
      clearNoteTimer(id);
      void persistNote(id);
    }
  }

  function waitForNoteIdle(annotationId: string): Promise<void> {
    return new Promise((resolve) => {
      const check = (): void => {
        if (!noteSaving[annotationId] && !notePending.has(annotationId)) {
          resolve();
          return;
        }
        window.setTimeout(check, 15);
      };
      check();
    });
  }

  async function flushAllNotesComplete(): Promise<void> {
    flushAllNotes();
    const ids = new Set<string>([
      ...Object.keys(noteSaving).filter((id) => noteSaving[id]),
      ...Object.keys(noteDirty).filter((id) => noteDirty[id]),
    ]);
    await Promise.all([...ids].map((id) => waitForNoteIdle(id)));
  }

  function cancelPendingNote(annotationId: string): void {
    clearNoteTimer(annotationId);
    notePending.delete(annotationId);
  }

  function removeNoteState(annotationId: string): void {
    clearNoteTimer(annotationId);
    notePending.delete(annotationId);
    delete draftNotes[annotationId];
    delete noteDirty[annotationId];
    delete savedNotice[annotationId];
    delete noteSaving[annotationId];
  }

  function seedCreatedNote(annotation: PdfAnnotation): void {
    draftNotes[annotation.id] = annotation.note;
    noteDirty[annotation.id] = false;
    delete savedNotice[annotation.id];
  }

  return {
    draftNotes,
    savedNotice,
    syncDrafts,
    clearNoteState,
    flushNote,
    onNoteInput,
    flushAllNotes,
    flushAllNotesComplete,
    cancelPendingNote,
    removeNoteState,
    seedCreatedNote,
  };
}
