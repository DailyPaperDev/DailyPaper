import { computed, watch } from "vue";
import { useRoute } from "vue-router";
import {
  PDF_QUERY_KEYS,
  parseOnboardingCollectionStarted,
  parseOnboardingStep,
  parseOpenFields,
  parsePdfAttachmentId,
  parsePdfPaperId,
  parseZhPaperIds,
  queryFlag,
} from "../domain/urlState";
import { useOnboardingStore } from "../stores/onboarding";
import { useReadingStore } from "../stores/reading";
import { useUiStore } from "../stores/ui";
import { applyQueryPatch, currentRouteTarget, useRouteWriter } from "./useUrlQuery";

const CARD_ROUTES = new Set(["recommend", "favorites", "library"]);

function isCardRoute(name: unknown): boolean {
  return typeof name === "string" && CARD_ROUTES.has(name);
}

/**
 * Keeps cross-page UI state (hidden papers, card expansion/translation,
 * PDF overlay id, onboarding step) synchronized with URL query parameters.
 * Call once from App.vue after stores are initialized.
 */
export function useUrlStateSync(): void {
  const route = useRoute();
  const ui = useUiStore();
  const reading = useReadingStore();
  const onboarding = useOnboardingStore();

  const hiddenWriter = useRouteWriter();
  const readingWriter = useRouteWriter();
  const pdfWriter = useRouteWriter();
  const onboardingWriter = useRouteWriter();

  // --- Hidden papers (global across recommend / favorites / preferences) ---
  function applyHiddenFromRoute(): void {
    if (route.query.hidden !== undefined) ui.showHidden = queryFlag(route.query, "hidden");
  }

  function writeHiddenToRoute(): Promise<void> {
    return hiddenWriter.write((current) => currentRouteTarget(
      current,
      applyQueryPatch(current.query, { hidden: ui.showHidden ? "1" : null }),
    ));
  }

  applyHiddenFromRoute();
  watch(() => route.fullPath, () => {
    applyHiddenFromRoute();
    void writeHiddenToRoute();
  });
  watch(() => ui.showHidden, () => {
    void writeHiddenToRoute();
  });

  // --- Card expanded fields and Chinese translation view ---
  function openTokens(): string[] {
    return [...reading.expandedFields]
      .map((key) => {
        const index = key.lastIndexOf("::");
        return index > 0 && index + 2 < key.length
          ? `${key.slice(0, index)}.${key.slice(index + 2)}`
          : "";
      })
      .filter(Boolean)
      .sort();
  }

  function chineseIds(): string[] {
    return [...new Set(
      [...reading.chineseFields]
        .map((key) => {
          const index = key.lastIndexOf("::");
          return index > 0 ? key.slice(0, index) : "";
        })
        .filter(Boolean),
    )].sort();
  }

  const openSignature = computed(() => openTokens().join(","));
  const zhSignature = computed(() => chineseIds().join(","));
  let readingRouteDirty = false;

  function applyReadingFromRoute(): void {
    if (!isCardRoute(route.name)) {
      reading.setExpandedKeys([]);
      reading.setChineseKeys([]);
      return;
    }
    reading.setExpandedKeys(parseOpenFields(route.query).map(({ paperId, field }) => `${paperId}::${field}`));
    reading.setChineseKeys(parseZhPaperIds(route.query).map((paperId) => `${paperId}::abstract`));
  }

  function writeReadingToRoute(): Promise<void> {
    return readingWriter.write((current) => {
      const query = { ...current.query };
      if (isCardRoute(current.name)) {
        const open = openTokens().join(",");
        const zh = chineseIds().join(",");
        if (open) query.open = open;
        else delete query.open;
        if (zh) query.zh = zh;
        else delete query.zh;
      } else {
        delete query.open;
        delete query.zh;
      }
      return currentRouteTarget(current, query);
    });
  }

  function syncReadingToRoute(): void {
    void writeReadingToRoute().finally(() => {
      if (!readingWriter.isWriting() && readingRouteDirty) {
        readingRouteDirty = false;
        applyReadingFromRoute();
      }
    });
  }

  applyReadingFromRoute();
  void writeReadingToRoute();
  watch(() => route.fullPath, () => {
    if (readingWriter.isWriting() && isCardRoute(route.name)) {
      readingRouteDirty = true;
      return;
    }
    applyReadingFromRoute();
    void writeReadingToRoute();
  });
  watch([openSignature, zhSignature], () => {
    syncReadingToRoute();
  });

  // --- PDF viewer visibility (`pdf=<paperId>`) ---
  function clearInvalidPdfParams(): void {
    if (!PDF_QUERY_KEYS.some((key) => route.query[key] !== undefined)) return;
    void pdfWriter.write((current) => {
      if (parsePdfPaperId(current.query)) return null;
      const query: Record<string, unknown> = { ...current.query };
      removePdfParams(query);
      return currentRouteTarget(current, query as typeof current.query);
    });
  }

  function applyPdfFromRoute(): void {
    const id = parsePdfPaperId(route.query);
    if (id) {
      const attachmentId = parsePdfAttachmentId(route.query);
      if (attachmentId) {
        if (ui.pdfAttachmentFor(id) !== attachmentId) ui.setPdfAttachment(id, attachmentId);
      } else if (ui.pdfViewerId !== id || !ui.pdfViewerVisible) {
        ui.setPdfAttachment(id, null);
      }
      if (ui.pdfViewerId !== id || !ui.pdfViewerVisible) ui.openPdfViewer(id);
    } else {
      if (ui.pdfViewerVisible) ui.closePdfViewer();
      clearInvalidPdfParams();
    }
  }

  function removePdfParams(query: Record<string, unknown>): void {
    for (const key of PDF_QUERY_KEYS) delete query[key];
  }

  watch(
    () => [
      ui.pdfViewerId,
      ui.pdfViewerVisible,
      ui.pdfViewerId ? ui.pdfAttachmentFor(ui.pdfViewerId) : null,
    ] as const,
    ([id, visible, attachmentId]) => {
      void pdfWriter.write((current) => {
        if (
          ui.pdfViewerId !== id
          || ui.pdfViewerVisible !== visible
          || (id ? ui.pdfAttachmentFor(id) : null) !== attachmentId
        ) return null;
        const query: Record<string, unknown> = { ...current.query };
        if (id && visible) {
          if (parsePdfPaperId(current.query) !== id) removePdfParams(query);
          query.pdf = id;
          if (attachmentId) query.pdfAttachment = attachmentId;
          else delete query.pdfAttachment;
        } else {
          removePdfParams(query);
        }
        return currentRouteTarget(current, query as typeof current.query);
      });
    },
  );
  applyPdfFromRoute();
  watch(() => route.fullPath, () => {
    applyPdfFromRoute();
  });

  // --- Onboarding step and replay ---
  let onboardingHydrated = false;
  watch(() => onboarding.loaded, (loaded) => {
    if (!loaded || onboardingHydrated) return;
    onboardingHydrated = true;
    const step = parseOnboardingStep(route.query);
    if (step !== null) {
      onboarding.open(step, parseOnboardingCollectionStarted(route.query));
    }
  }, { immediate: true });

  function writeOnboardingToRoute(): Promise<void> {
    return onboardingWriter.write((current) => {
      if (!onboarding.loaded) return null;
      const query = { ...current.query };
      if (onboarding.active) {
        query.onboarding = String(onboarding.step);
        if (onboarding.step === 4 && onboarding.collectionStarted) query.collect = "1";
        else delete query.collect;
      } else {
        delete query.onboarding;
        delete query.collect;
      }
      return currentRouteTarget(current, query);
    });
  }

  watch(
    () => [onboarding.loaded, onboarding.active, onboarding.step, onboarding.collectionStarted] as const,
    () => {
      void writeOnboardingToRoute();
    },
  );

  let onboardingRouteDirty = false;
  function applyOnboardingFromRoute(): void {
    if (!onboarding.loaded) return;
    const step = parseOnboardingStep(route.query);
    if (step !== null) {
      const started = parseOnboardingCollectionStarted(route.query);
      if (
        !onboarding.active
        || onboarding.step !== step
        || onboarding.collectionStarted !== started
      ) {
        onboarding.open(step, started);
      }
    } else {
      onboarding.closeReplay();
    }
  }

  watch(() => route.fullPath, () => {
    if (onboardingWriter.isWriting()) {
      onboardingRouteDirty = true;
      return;
    }
    applyOnboardingFromRoute();
    void writeOnboardingToRoute().finally(() => {
      if (!onboardingWriter.isWriting() && onboardingRouteDirty) {
        onboardingRouteDirty = false;
        applyOnboardingFromRoute();
      }
    });
  });
}
