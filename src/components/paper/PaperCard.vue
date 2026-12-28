<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue";
import { useRoute, useRouter, type LocationQueryRaw } from "vue-router";
import {
  RATE_LEVELS,
  computeFit,
  copyTextToClipboard,
  errorMessage,
  highlightText,
  shortTitleOf,
} from "../../domain";
import { formatJournalImpactFactor, journalImpactFactorFor } from "../../domain/journalImpactFactors";
import { useResourceGroupPopover } from "../../composables/useResourceGroupPopover";
import { insightPoints } from "../../domain/insights";
import { normalizePoolKeywords, parsePoolKeywords } from "../../domain/urlState";
import { useContentStore } from "../../stores/content";
import { useFavoritesStore } from "../../stores/favorites";
import { useLibraryStore } from "../../stores/library";
import { usePdfStore } from "../../stores/pdf";
import { useUiStore } from "../../stores/ui";
import { usePreferencesStore } from "../../stores/preferences";
import { useReadingStore } from "../../stores/reading";
import type { LibraryCollection, Paper } from "../../types/api";
import FavoriteTools from "./FavoriteTools.vue";
import FlowerIcon from "../ui/FlowerIcon.vue";
import AppIcon from "../ui/AppIcon.vue";
import IconButton from "../ui/IconButton.vue";
import { useI18n } from "vue-i18n";

const { t, locale } = useI18n();

const props = withDefaults(defineProps<{
  paper: Paper;
  tokens?: string[];
  favoriteTools?: boolean;
}>(), {
  tokens: () => [],
  favoriteTools: false,
});

const router = useRouter();
const route = useRoute();
const content = useContentStore();
const favorites = useFavoritesStore();
const pdf = usePdfStore();
const preferences = usePreferencesStore();
const reading = useReadingStore();
const library = useLibraryStore();
const ui = useUiStore();

const sendingToLibrary = ref(false);
const loadingSendCollections = ref(false);
const sentToLibrary = ref(false);
const sendMenuOpen = ref(false);
const sendMenuStyle = ref<Record<string, string>>({});
const sendButtonRef = ref<HTMLButtonElement | null>(null);
const sendMenuRef = ref<HTMLElement | null>(null);
const sendBusy = computed(() => sendingToLibrary.value || loadingSendCollections.value);
const inLibrary = computed(() => (
  sentToLibrary.value
  || Boolean(props.paper.libraryMember)
  || Boolean(content.paperById(props.paper.id)?.libraryMember)
));
const sendButtonLabel = computed(() => (
  inLibrary.value ? t("paperCard.alreadyInLibrary") : t("paperCard.sendToLibrary")
));

const translationEnabled = computed<boolean>(() => content.aiFeatures.translation);
const insightsEnabled = computed<boolean>(() => content.aiFeatures.insights);
const currentRating = computed<number | null>(() => content.ratingOf(props.paper.id));
const favorite = computed(() => content.favoriteRecord(props.paper.id));
const doiUrl = computed(() => `https://doi.org/${props.paper.doi}`);
const journalImpactFactor = computed(() => journalImpactFactorFor(props.paper.journal));
const journalImpactFactorLabel = computed(() => {
  const entry = journalImpactFactor.value;
  if (!entry) return "";
  return entry.value === null
    ? t("paperCard.impactFactorUnavailable")
    : t("paperCard.impactFactorValue", { value: formatJournalImpactFactor(entry) });
});
const journalImpactFactorTooltip = computed(() => {
  const entry = journalImpactFactor.value;
  if (!entry) return undefined;
  return entry.value === null
    ? t("paperCard.impactFactorUnavailableTooltip")
    : t("paperCard.impactFactorTooltip", { value: formatJournalImpactFactor(entry) });
});
const tags = computed(() => (props.paper.tags || [])
  .map((tag) => String(tag || "").trim())
  .filter(Boolean)
  .slice(0, 4));

const {
  resourceGroups,
  openGroupKey,
  groupPanelStyle,
  groupPanelId,
  groupButtonId,
  closeGroup,
  onGroupPointerEnter,
  onGroupPointerLeave,
  toggleGroup,
  onGroupFocusIn,
  onGroupFocusOut,
  onGroupEscape,
} = useResourceGroupPopover(
  () => props.paper.id,
  () => props.paper.links,
);

function openPoolFilter(key: "keyword" | "journal" | "published", value: string): void {
  const query = value.trim();
  if (!query) return;
  if (key === "keyword" && route.name === "recommend" && route.query.view === "pool") {
    const current = parsePoolKeywords(route.query);
    const next = normalizePoolKeywords([...current, query]);
    if (next.length === current.length) return;
    const nextQuery: LocationQueryRaw = {
      ...route.query,
      page: undefined,
      keyword: undefined,
      keywords: undefined,
    };
    if (next.length === 1) {
      nextQuery.keyword = next[0];
    } else {
      nextQuery.keywords = next;
    }
    void router.push({ name: "recommend", query: nextQuery });
    return;
  }
  void router.push({ name: "recommend", query: { view: "pool", [key]: query } });
}

async function copyTitle(): Promise<void> {
  const copied = await copyTextToClipboard(shownTitle.value);
  ui.showToast(copied ? t("paperCard.titleCopied") : t("paperCard.titleCopyFailed"), !copied);
}

const localPdf = computed(() => pdf.localPdf(props.paper.id));
const remotePdfUrl = computed(() => props.paper.pdfUrl || props.paper.oaUrl || "");
const fit = computed(() => {
  if (!content.ready) return null;
  return computeFit(props.paper, currentRating.value, {
    recommendation: content.recommendation,
    papers: Object.values(content.papersById),
    ratingsLabels: content.ratingsLabels,
  });
});

// Unified card fields: every paper shows 摘要 / 方法 / 贡献 in the same order.
// Missing data uses one consistent placeholder instead of a different card layout.
const abstractText = computed(() => props.paper.abstract || "");
const showChinese = computed(() => (
  translationEnabled.value
  && reading.showChinese(props.paper.id)
  && Boolean(props.paper.abstractZh)
));
const shownAbstract = computed(() => showChinese.value ? (props.paper.abstractZh || "") : abstractText.value);
const showChineseTitle = computed(() => (
  translationEnabled.value
  && reading.showChineseTitle(props.paper.id)
  && Boolean(props.paper.titleZh)
));
const shownTitle = computed(() => showChineseTitle.value ? (props.paper.titleZh || "") : props.paper.title);
const expanded = computed(() => reading.isExpanded(props.paper.id, "abstract"));
const longAbstract = computed(() => reading.isLong(shownAbstract.value) || reading.isLong(abstractText.value));
const translating = computed(() => reading.translatingIds.has(props.paper.id));
const translatingTitle = computed(() => reading.translatingTitleIds.has(props.paper.id));

const insightRows = computed(() => (["method", "contribution"] as const).map((field) => {
  const isMethod = field === "method";
  const suffix = isMethod ? "Method" : "Contribution";
  const text = (isMethod ? props.paper.method : props.paper.contribution) || "";
  const expandedState = reading.isExpanded(props.paper.id, field);
  const long = reading.isLong(text);
  const generating = reading.isGeneratingInsight(props.paper.id, field);
  const generatedAt = isMethod ? props.paper.methodGeneratedAt : props.paper.contributionGeneratedAt;
  return {
    field,
    text,
    expanded: expandedState,
    long,
    generating,
    points: insightPoints(text),
    showActions: long || !text || Boolean(generatedAt),
    label: t(isMethod ? "paperCard.methodShort" : "paperCard.contributionShort"),
    labelClass: isMethod ? "is-method" : "is-contribution",
    labelTooltip: locale.value === "en-US"
      ? t(isMethod ? "paperCard.method" : "paperCard.contribution")
      : undefined,
    expandLabel: t(`paperCard.${expandedState ? "collapse" : "expand"}${suffix}`),
    generateLabel: t(`paperCard.${generating ? "generating" : "generate"}${suffix}`),
  };
}));

const ratingExpanded = ref(false);
const previewRating = ref<number | null>(null);
const rateRoot = ref<HTMLElement | null>(null);
const rateToggleRef = ref<HTMLButtonElement | null>(null);
const hasRating = computed(() => currentRating.value !== null);
const collapsedFlowerCount = computed(() => currentRating.value ?? 1);
const previewFlowerCount = computed(() => previewRating.value ?? currentRating.value ?? 0);
const ratingToggleLabel = computed(() => {
  if (currentRating.value === null) {
    return t("paperCard.ratingToggleUnrated", { title: shortTitleOf(props.paper) });
  }
  return t("paperCard.ratingToggleRated", {
    level: currentRating.value,
    label: t(`rate.${currentRating.value}`),
  });
});

watch(currentRating, () => {
  ratingExpanded.value = false;
  previewRating.value = null;
});

function onRateDocumentPointerDown(event: PointerEvent): void {
  const root = rateRoot.value;
  if (root && event.target instanceof Node && !root.contains(event.target)) {
    void closeRating();
  }
}

watch(ratingExpanded, (open) => {
  if (open) document.addEventListener("pointerdown", onRateDocumentPointerDown, true);
  else document.removeEventListener("pointerdown", onRateDocumentPointerDown, true);
});

function onSendMenuPointerDown(event: PointerEvent): void {
  const target = event.target as Node | null;
  if (sendMenuRef.value?.contains(target) || sendButtonRef.value?.contains(target)) return;
  closeSendMenu();
}

function onSendMenuKeydown(event: KeyboardEvent): void {
  if (event.key !== "Escape") return;
  closeSendMenu();
  sendButtonRef.value?.focus();
}

function positionSendMenu(): void {
  const button = sendButtonRef.value;
  if (!button || !sendMenuOpen.value) return;
  const rect = button.getBoundingClientRect();
  const width = 216;
  const maxHeight = Math.min(280, Math.max(140, window.innerHeight - 24));
  const menuHeight = Math.min(sendMenuRef.value?.offsetHeight ?? 180, maxHeight);
  const left = Math.max(8, Math.min(rect.left, window.innerWidth - width - 8));
  const spaceBelow = window.innerHeight - rect.bottom - 8;
  const openUp = spaceBelow < menuHeight + 10 && rect.top > spaceBelow;
  sendMenuStyle.value = {
    left: `${Math.round(left)}px`,
    width: `${width}px`,
    maxHeight: `${maxHeight}px`,
    [openUp ? "bottom" : "top"]: `${Math.round(openUp ? window.innerHeight - rect.top + 6 : rect.bottom + 6)}px`,
  };
}

function openSendMenu(): void {
  sendMenuOpen.value = true;
  void nextTick(positionSendMenu);
  document.addEventListener("pointerdown", onSendMenuPointerDown, true);
  document.addEventListener("keydown", onSendMenuKeydown);
  window.addEventListener("scroll", closeSendMenu, true);
  window.addEventListener("resize", closeSendMenu);
}

function closeSendMenu(): void {
  if (!sendMenuOpen.value) return;
  sendMenuOpen.value = false;
  sendMenuStyle.value = {};
  document.removeEventListener("pointerdown", onSendMenuPointerDown, true);
  document.removeEventListener("keydown", onSendMenuKeydown);
  window.removeEventListener("scroll", closeSendMenu, true);
  window.removeEventListener("resize", closeSendMenu);
}

async function sendPaperToLibrary(collection: LibraryCollection | null): Promise<void> {
  sendingToLibrary.value = true;
  try {
    const result = await library.sendPaper(props.paper.id, collection?.id ?? null);
    sentToLibrary.value = true;
    content.markLibraryMember(props.paper.id);
    closeSendMenu();
    if (result.attachmentError) {
      ui.showToast(t("paperCard.sentToLibraryPdfFailed", { error: result.attachmentError }), true);
    } else if (collection) {
      ui.showToast(t("paperCard.sentToLibraryWithCollection", { collection: collection.name }));
    } else {
      ui.showToast(t("paperCard.sentToLibrary"));
    }
  } catch (error) {
    ui.showToast(t("paperCard.sendToLibraryFailed", { error: errorMessage(error) }), true);
  } finally {
    sendingToLibrary.value = false;
  }
}

async function onSendClick(): Promise<void> {
  if (sendBusy.value || inLibrary.value) return;
  if (sendMenuOpen.value) {
    closeSendMenu();
    return;
  }
  if (!library.loaded) {
    loadingSendCollections.value = true;
    try {
      await library.ensureCollections();
    } finally {
      loadingSendCollections.value = false;
    }
  }
  if (inLibrary.value) {
    closeSendMenu();
    return;
  }
  const collections = library.collections;
  if (collections.length > 1) {
    openSendMenu();
    return;
  }
  await sendPaperToLibrary(collections.length === 1 ? collections[0] : null);
}

function chooseSendCollection(collection: LibraryCollection): void {
  closeSendMenu();
  void sendPaperToLibrary(collection);
}

watch(() => props.paper.id, () => {
  sentToLibrary.value = false;
  closeSendMenu();
});

onBeforeUnmount(() => {
  document.removeEventListener("pointerdown", onRateDocumentPointerDown, true);
  closeSendMenu();
});

function openRating(): void {
  previewRating.value = null;
  ratingExpanded.value = true;
}

async function closeRating(returnFocus = false): Promise<void> {
  previewRating.value = null;
  ratingExpanded.value = false;
  if (returnFocus) {
    await nextTick();
    rateToggleRef.value?.focus();
  }
}

function onRateKeydown(event: KeyboardEvent): void {
  if (event.key !== "Escape" || !ratingExpanded.value) return;
  event.stopPropagation();
  void closeRating(true);
}

function ratingAriaLabel(level: number): string {
  return t("paperCard.ratingAria", {
    title: shortTitleOf(props.paper),
    level,
    label: t(`rate.${level}`),
  });
}

function ratingTitle(level: number): string {
  const base = t("paperCard.ratingTitle", { level, label: t(`rate.${level}`) });
  if (currentRating.value !== level) return base;
  return t("paperCard.ratingTitleSelected", { base });
}

function onRateHover(level: number, event: PointerEvent): void {
  if (event.pointerType === "mouse") previewRating.value = level;
}

function onRateLeave(event: PointerEvent): void {
  if (event.pointerType === "mouse") previewRating.value = null;
}

async function onRateClick(level: number): Promise<void> {
  if (preferences.saving) return;
  await preferences.submitRating(props.paper.id, level);
  previewRating.value = null;
  ratingExpanded.value = false;
}
</script>

<template>
  <article class="paper-entry" :data-paper-id="paper.id">
    <div class="entry-head">
      <div class="entry-head-main">
        <div
          ref="rateRoot"
          class="entry-rate"
          role="group"
          :aria-label="t('paperCard.rateGroup', { title: shortTitleOf(paper) })"
          @keydown="onRateKeydown"
        >
          <button
            v-if="!ratingExpanded"
            ref="rateToggleRef"
            type="button"
            class="rate-toggle"
            :aria-label="ratingToggleLabel"
            aria-expanded="false"
            :data-tooltip="ratingToggleLabel"
            @click="openRating"
          >
            <FlowerIcon
              v-for="index in collapsedFlowerCount"
              :key="index"
              class="rate-flower"
              :class="{ 'is-filled': hasRating }"
            />
          </button>
          <div v-else class="rate-options">
            <button
              v-for="level in RATE_LEVELS"
              :key="level"
              type="button"
              class="rate-flower-btn"
              :class="{ 'is-filled': level <= previewFlowerCount }"
              :data-paper-id="paper.id"
              :data-rating="level"
              :aria-pressed="currentRating === level ? 'true' : 'false'"
              :aria-label="ratingAriaLabel(level)"
              :data-tooltip="ratingTitle(level)"
              @pointerenter="onRateHover(level, $event)"
              @pointerleave="onRateLeave"
              @focus="previewRating = level"
              @blur="previewRating = null"
              @click="onRateClick(level)"
            >
              <FlowerIcon class="rate-flower" />
            </button>
          </div>
        </div>
        <div class="entry-meta">
          <button
            v-if="paper.journal.trim()"
            type="button"
            class="entry-journal entry-link is-journal"
            data-action="aggregate-journal"
            :data-journal="paper.journal"
            :data-tooltip="t('paperCard.tooltipJournal', { journal: paper.journal })"
            :aria-label="t('paperCard.tooltipJournal', { journal: paper.journal })"
            @click="openPoolFilter('journal', paper.journal)"
          ><span v-html="highlightText(paper.journal, tokens)"></span></button>
          <span v-else class="entry-journal">—</span>
          <span
            v-if="journalImpactFactorLabel"
            class="entry-impact-factor"
            :data-tooltip="journalImpactFactorTooltip"
          >{{ journalImpactFactorLabel }}</span>
          <span class="entry-sep" aria-hidden="true">·</span>
          <button
            v-if="paper.published.trim()"
            type="button"
            class="entry-date entry-link is-date"
            data-action="aggregate-published"
            :data-published="paper.published"
            :data-tooltip="t('paperCard.tooltipDate', { date: paper.published })"
            :aria-label="t('paperCard.tooltipDate', { date: paper.published })"
            @click="openPoolFilter('published', paper.published)"
          >{{ paper.published }}</button>
          <span v-else class="entry-date">—</span>
        </div>
      </div>
      <div v-if="tags.length" class="entry-tags" role="group" :aria-label="t('paperCard.tagsGroup')">
        <template v-for="(tag, index) in tags" :key="`${tag}-${index}`">
          <span v-if="index" class="entry-tag-sep" aria-hidden="true">·</span>
          <button
            type="button"
            class="entry-tag-btn"
            data-action="aggregate-keyword"
            :data-keyword="tag"
            :data-tooltip="t('paperCard.aggregateKeyword', { tag })"
            :aria-label="t('paperCard.aggregateKeyword', { tag })"
            @click="openPoolFilter('keyword', tag)"
          ><span v-html="highlightText(tag, tokens)"></span></button>
        </template>
      </div>
    </div>
    <div class="entry-title-row">
      <h2 class="entry-title">
        <a
          :href="doiUrl"
          target="_blank"
          rel="noopener noreferrer"
          draggable="false"
          :data-tooltip="t('paperCard.doiTooltip', { doi: paper.doi })"
        >
          <span v-html="highlightText(shownTitle, tokens)"></span>
          <AppIcon name="external-link" class="title-external-icon" />
        </a>
      </h2>
      <div class="entry-title-actions">
        <IconButton
          class="icon-color-action entry-title-action"
          data-action="copy-title"
          :data-paper-id="paper.id"
          :tooltip="t('paperCard.copyTitle')"
          :label="t('paperCard.copyTitle')"
          @click="copyTitle"
        >
          <AppIcon name="copy" />
        </IconButton>
        <IconButton
          v-if="translationEnabled"
          class="icon-color-language entry-title-action"
          :active="showChineseTitle"
          data-action="toggle-title-language"
          :data-paper-id="paper.id"
          :disabled="translatingTitle"
          :tooltip="translatingTitle ? t('paperCard.translatingTitle') : (showChineseTitle ? t('paperCard.showEnglishTitle') : t('paperCard.showChineseTitle'))"
          :label="translatingTitle ? t('paperCard.translatingTitle') : (showChineseTitle ? t('paperCard.showEnglishTitle') : t('paperCard.showChineseTitle'))"
          :aria-pressed="showChineseTitle ? 'true' : 'false'"
          @click="reading.translateTitle(paper.id)"
        >
          <AppIcon :name="translatingTitle ? 'loader-circle' : 'languages'" :spinning="translatingTitle" />
        </IconButton>
      </div>
    </div>
    <p v-if="fit" class="entry-fit" :class="`is-${fit.tone}`">
      <span class="fit-score">{{ t("paperCard.fitMatch", { match: fit.match }) }}</span>
      <span class="fit-reason">{{ fit.reason }}</span>
    </p>
    <div v-if="fit && fit.dimensions.length" class="fit-dimensions" :aria-label="t('paperCard.fitBasis')">
      <span
        v-for="dimension in fit.dimensions"
        :key="dimension.key"
        class="fit-dimension"
        :class="`is-${dimension.tone}`"
        :title="dimension.note || dimension.label"
      >
        <span class="fit-dim-label">{{ dimension.label }}</span>
        <strong>{{ dimension.percent }}%</strong>
      </span>
    </div>

    <div class="entry-line entry-abstract">
      <span
        class="entry-label is-method"
        :data-tooltip="locale === 'en-US' ? t('paperCard.abstract') : undefined"
      >{{ t("paperCard.abstractShort") }}</span>
      <div class="entry-text">
        <span
          v-if="shownAbstract"
          class="abstract-text"
          :class="{ 'is-expanded': expanded }"
          v-html="highlightText(shownAbstract, tokens)"
        ></span>
        <span v-else class="entry-placeholder">—</span>
        <div v-if="longAbstract || (abstractText && translationEnabled)" class="abstract-actions">
          <IconButton
            v-if="longAbstract"
            class="icon-color-action"
            data-action="toggle-abstract"
            :data-paper-id="paper.id"
            :tooltip="expanded ? t('paperCard.collapseAbstract') : t('paperCard.expandAbstract')"
            :label="expanded ? t('paperCard.collapseAbstract') : t('paperCard.expandAbstract')"
            :aria-expanded="expanded ? 'true' : 'false'"
            @click="reading.toggleAbstract(paper.id)"
          >
            <AppIcon name="chevron-down" :expanded="expanded" />
          </IconButton>
          <IconButton
            v-if="abstractText && translationEnabled"
            class="icon-color-language"
            :active="showChinese"
            data-action="toggle-language"
            :data-paper-id="paper.id"
            :disabled="translating"
            :tooltip="translating ? t('paperCard.translating') : (showChinese ? t('paperCard.showEnglish') : t('paperCard.showChinese'))"
            :label="translating ? t('paperCard.translating') : (showChinese ? t('paperCard.showEnglish') : t('paperCard.showChinese'))"
            :aria-pressed="showChinese ? 'true' : 'false'"
            @click="reading.translateAbstract(paper.id)"
          >
            <AppIcon :name="translating ? 'loader-circle' : 'languages'" :spinning="translating" />
          </IconButton>
        </div>
      </div>
    </div>

    <template v-if="insightsEnabled">
      <div v-for="row in insightRows" :key="row.field" class="entry-line">
        <span
          class="entry-label"
          :class="row.labelClass"
          :data-tooltip="row.labelTooltip"
        >{{ row.label }}</span>
        <div class="entry-text">
          <ul
            v-if="row.points.length"
            class="insight-points"
            :class="{ 'is-expanded': row.expanded }"
          >
            <li v-for="(point, pointIndex) in row.points" :key="pointIndex" v-html="highlightText(point, tokens)"></li>
          </ul>
          <span v-else class="entry-placeholder">—</span>
          <div v-if="row.showActions" class="abstract-actions">
            <IconButton
              v-if="row.long"
              class="icon-color-action"
              data-action="toggle-field"
              :data-field="row.field"
              :data-paper-id="paper.id"
              :tooltip="row.expandLabel"
              :label="row.expandLabel"
              :aria-expanded="row.expanded ? 'true' : 'false'"
              @click="reading.toggleField(paper.id, row.field)"
            >
              <AppIcon name="chevron-down" :expanded="row.expanded" />
            </IconButton>
            <IconButton
              v-if="!row.text"
              class="icon-color-insight"
              data-action="generate-insight"
              :data-field="row.field"
              :data-paper-id="paper.id"
              :disabled="row.generating"
              :tooltip="row.generateLabel"
              :label="row.generateLabel"
              @click="reading.generateInsight(paper.id, row.field)"
            >
              <AppIcon :name="row.generating ? 'loader-circle' : 'sparkles'" :spinning="row.generating" />
            </IconButton>
          </div>
        </div>
      </div>
    </template>

    <div class="entry-actions">
      <button
        ref="sendButtonRef"
        type="button"
        class="paper-send-btn"
        :class="{ 'is-busy': sendBusy, 'is-added': inLibrary }"
        :disabled="sendBusy"
        :aria-disabled="inLibrary ? 'true' : undefined"
        :aria-label="sendButtonLabel"
        :data-tooltip="sendButtonLabel"
        :aria-haspopup="!inLibrary && library.collections.length > 1 ? 'menu' : undefined"
        :aria-expanded="sendMenuOpen ? 'true' : 'false'"
        @click="onSendClick"
      >
        <AppIcon :name="inLibrary ? 'check' : (sendBusy ? 'loader-circle' : 'send')" :spinning="sendBusy && !inLibrary" />
      </button>
      <div class="entry-tools" role="group" :aria-label="t('paperCard.resourcesGroup')">
        <IconButton
          v-if="localPdf"
          icon="file-pdf"
          class="icon-color-pdf"
          data-action="open-local-pdf"
          :data-paper-id="paper.id"
          :tooltip="t('paperCard.openLocalPdf')"
          :label="t('paperCard.openLocalPdf')"
          @click="pdf.open(paper.id)"
        />
        <a
          v-else-if="remotePdfUrl"
          class="icon-btn icon-color-pdf"
          data-action="open-remote-pdf"
          :href="remotePdfUrl"
          target="_blank"
          rel="noopener noreferrer"
          :data-tooltip="t('paperCard.openRemotePdf')"
          :aria-label="t('paperCard.openRemotePdf')"
        >
          <AppIcon name="file-pdf" />
        </a>
        <template v-for="group in resourceGroups" :key="group.key">
          <a
            v-if="group.links.length === 1"
            class="icon-btn"
            :class="`icon-color-${group.color}`"
            data-action="open-resource"
            :href="group.links[0].url"
            target="_blank"
            rel="noopener noreferrer"
            :data-tooltip="group.links[0].tooltip"
            :aria-label="group.links[0].tooltip"
          >
            <AppIcon v-if="group.icon" :name="group.icon" />
            <span v-else class="icon-badge" aria-hidden="true">{{ group.badge }}</span>
          </a>
          <div
            v-else
            class="resource-group"
            :class="{ 'is-open': openGroupKey === group.key }"
            @pointerenter="onGroupPointerEnter(group.key, $event)"
            @pointerleave="onGroupPointerLeave(group.key)"
            @focusin="onGroupFocusIn(group.key, $event)"
            @focusout="onGroupFocusOut(group.key, $event)"
            @keydown.esc.stop.prevent="onGroupEscape(group.key)"
          >
            <IconButton
              :id="groupButtonId(group.key)"
              class="resource-group-btn"
              :class="`icon-color-${group.color}`"
              data-action="open-resource-group"
              :data-paper-id="paper.id"
              :data-resource-group="group.key"
              :label="t('paperCard.groupLinksAria', { type: group.typeLabel, count: group.links.length })"
              :aria-expanded="openGroupKey === group.key ? 'true' : 'false'"
              :aria-controls="groupPanelId(group.key)"
              @click="toggleGroup(group.key, $event)"
            >
              <AppIcon v-if="group.icon" :name="group.icon" />
              <span v-else class="icon-badge" aria-hidden="true">{{ group.badge }}</span>
              <span class="resource-count-badge" aria-hidden="true">{{ group.links.length }}</span>
            </IconButton>
            <div
              v-if="openGroupKey === group.key"
              :id="groupPanelId(group.key)"
              class="resource-panel"
              role="group"
              :aria-label="t('paperCard.groupLinksAriaShort', { type: group.typeLabel })"
              :style="groupPanelStyle"
            >
              <p class="resource-panel-title">{{ t("paperCard.groupLinksTitle", { type: group.typeLabel, count: group.links.length }) }}</p>
              <a
                v-for="link in group.links"
                :key="link.key"
                class="resource-panel-link"
                :href="link.url"
                target="_blank"
                rel="noopener noreferrer"
                :aria-label="t('paperCard.linkNewWindow', { tooltip: link.tooltip })"
                @click="closeGroup(false)"
              >
                <span class="resource-panel-label">{{ link.label }}</span>
                <span v-if="link.pathLabel !== link.label" class="resource-panel-url">{{ link.pathLabel }}</span>
              </a>
            </div>
          </div>
        </template>
        <a
          v-if="paper.supplementaryUrl"
          class="icon-btn icon-color-supplement"
          data-action="open-supplement"
          :href="paper.supplementaryUrl"
          target="_blank"
          rel="noopener noreferrer"
          :data-tooltip="t('paperCard.openSupplement')"
          :aria-label="t('paperCard.openSupplement')"
        >
          <span class="icon-badge" aria-hidden="true">{{ t("paperCard.supplementBadge") }}</span>
        </a>
        <IconButton
          icon="star"
          class="fav-btn"
          :class="{ 'is-favorite': favorite }"
          :data-favorite-id="paper.id"
          :aria-pressed="favorite ? 'true' : 'false'"
          :tooltip="favorite ? t('paperCard.favoriteRemove') : t('paperCard.favoriteAdd')"
          :label="favorite ? t('paperCard.favoriteRemove') : t('paperCard.favoriteAdd')"
          @click="favorites.toggleFavorite(paper.id, !favorite)"
        />
      </div>
    </div>

    <div
      v-if="sendMenuOpen"
      ref="sendMenuRef"
      class="paper-send-menu"
      :style="sendMenuStyle"
      role="menu"
      :aria-label="t('paperCard.sendChooseCollection')"
    >
      <p class="paper-send-menu-title">{{ t("paperCard.sendChooseCollection") }}</p>
      <button
        v-for="collection in library.collections"
        :key="collection.id"
        type="button"
        class="paper-send-menu-item"
        role="menuitem"
        @click="chooseSendCollection(collection)"
      >
        <AppIcon name="folder" />
        <span class="paper-send-menu-name">{{ collection.name }}</span>
        <span class="paper-send-menu-count">{{ collection.paperCount }}</span>
      </button>
    </div>

    <FavoriteTools v-if="favoriteTools && favorite" :paper="paper" />
  </article>
</template>
