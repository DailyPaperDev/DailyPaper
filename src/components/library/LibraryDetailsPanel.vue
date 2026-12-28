<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch, type Ref } from "vue";
import AppIcon from "../ui/AppIcon.vue";
import { useI18n } from "vue-i18n";
import { copyTextToClipboard, formatBytes } from "../../domain";
import {
  dedupeLibraryPdfSources,
  libraryAddedDate,
  libraryAuthorsText,
  libraryAvailableTags,
  libraryDoiText,
  libraryDoiUrl,
  libraryJournalText,
} from "../../domain/library";
import { useResourceGroupPopover } from "../../composables/useResourceGroupPopover";
import { useContentStore } from "../../stores/content";
import { useReadingStore } from "../../stores/reading";
import { useUiStore } from "../../stores/ui";
import type {
  LibraryAttachment,
  LibraryAuthorLink,
  LibraryCollection,
  LibraryPaperItem,
  LibraryPdfSource,
  LibraryReference,
  LibraryTag,
} from "../../types/api";
import AppSelect from "../ui/AppSelect.vue";
import IconButton from "../ui/IconButton.vue";

const { t } = useI18n();

const props = withDefaults(defineProps<{
  paper: LibraryPaperItem;
  collections: LibraryCollection[];
  availableTags?: LibraryTag[];
  deletingIds?: Set<string>;
  addingPdf?: boolean;
  pdfSources?: LibraryPdfSource[];
  pdfSourcesLoading?: boolean;
  pdfSourcesError?: string;
  downloadingPdf?: boolean;
}>(), {
  availableTags: () => [],
  deletingIds: () => new Set<string>(),
  addingPdf: false,
  pdfSources: () => [],
  pdfSourcesLoading: false,
  pdfSourcesError: "",
  downloadingPdf: false,
});

const emit = defineEmits<{
  (event: "close"): void;
  (event: "open-attachment", paper: LibraryPaperItem, attachment: LibraryAttachment): void;
  (event: "delete-attachment", paper: LibraryPaperItem, attachment: LibraryAttachment): void;
  (event: "add-pdf", paper: LibraryPaperItem): void;
  (event: "download-pdf-source", paper: LibraryPaperItem, source: LibraryPdfSource): void;
  (event: "refresh-pdf-sources", paper: LibraryPaperItem): void;
  (event: "create-collection", paper: LibraryPaperItem, name: string): void;
  (event: "add-collection", paper: LibraryPaperItem, collectionId: string): void;
  (event: "remove-collection", paper: LibraryPaperItem, collectionId: string): void;
  (event: "add-tags", paper: LibraryPaperItem, names: string[]): void;
  (event: "remove-tag", paper: LibraryPaperItem, tag: LibraryTag): void;
}>();

const content = useContentStore();
const reading = useReadingStore();
const ui = useUiStore();
const tagDraft = ref("");
const collectionComposerOpen = ref(false);
const collectionNameDraft = ref("");
const tagComposerOpen = ref(false);
const collectionNameInputRef = ref<HTMLInputElement | null>(null);
const tagInputRef = ref<HTMLInputElement | null>(null);
const showDetailedInfo = ref(false);

const titleRef = ref<HTMLElement | null>(null);
const authorsRef = ref<HTMLElement | null>(null);
const abstractRef = ref<HTMLElement | null>(null);
const linksRef = ref<HTMLElement | null>(null);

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

const authorsText = computed(() => libraryAuthorsText(props.paper));
const journal = computed(() => libraryJournalText(props.paper));
const volume = computed(() => (props.paper.volume || "").trim());
const issue = computed(() => (props.paper.issue || "").trim());
const pages = computed(() => (props.paper.pages || "").trim());
const displayDoi = computed(() => libraryDoiText(props.paper));
const doiUrl = computed(() => libraryDoiUrl(displayDoi.value));
const abstractText = computed(() => (props.paper.abstract || "").trim());
const translationEnabled = computed(() => content.aiFeatures.translation);
const showChinese = computed(() => (
  translationEnabled.value
  && reading.showChinese(props.paper.id)
  && Boolean(props.paper.abstractZh)
));
const shownAbstract = computed(() => (
  showChinese.value ? (props.paper.abstractZh || "").trim() : abstractText.value
));
const translating = computed(() => reading.translatingIds.has(props.paper.id));
const showChineseTitle = computed(() => (
  translationEnabled.value
  && reading.showChineseTitle(props.paper.id)
  && Boolean(props.paper.titleZh)
));
const shownTitle = computed(() => showChineseTitle.value ? (props.paper.titleZh || "") : props.paper.title);
const translatingTitle = computed(() => reading.translatingTitleIds.has(props.paper.id));
const addedDate = computed(() => libraryAddedDate(props.paper));
const issn = computed(() => (props.paper.issn || "").trim());
const publisher = computed(() => (props.paper.publisher || "").trim());
const articleType = computed(() => (props.paper.articleType || "").trim());
const language = computed(() => (props.paper.language || "").trim());
const publishedOnline = computed(() => (props.paper.publishedOnline || "").trim());
const publishedPrint = computed(() => (props.paper.publishedPrint || "").trim());
const authorLinks = computed<LibraryAuthorLink[]>(() => (
  (props.paper.authorLinks || [])
    .map((link) => ({ name: (link.name || "").trim(), url: (link.url || "").trim() }))
    .filter((link) => link.name && link.url)
));
const authorItems = computed(() => {
  const links = new Map(authorLinks.value.map((link) => [link.name.toLowerCase(), link.url]));
  return (props.paper.authors || [])
    .map((raw) => String(raw || "").trim())
    .filter(Boolean)
    .map((name) => ({ name, url: links.get(name.toLowerCase()) || "" }));
});
const references = computed<LibraryReference[]>(() => (
  (props.paper.references || [])
    .map((reference) => ({
      ...reference,
      title: referenceTitle(reference),
      journal: (reference.journal || "").trim(),
      url: (reference.url || "").trim(),
    }))
    .filter((reference) => Boolean(reference.title))
));
const referencesExpanded = ref(false);
const visibleReferences = computed(() => (
  referencesExpanded.value ? references.value : references.value.slice(0, 3)
));
const metaKeywords = computed(() => (
  (props.paper.tags || [])
    .map((tag) => tag.trim())
    .filter(Boolean)
));
function articleTypeText(value: string): string {
  switch (value.toLowerCase()) {
    case "journal-article":
      return t("library.articleTypeJournalArticle");
    case "article":
      return t("library.articleTypeArticle");
    case "posted-content":
    case "preprint":
      return t("library.articleTypePreprint");
    case "proceedings-article":
      return t("library.articleTypeProceedings");
    case "book-chapter":
      return t("library.articleTypeBookChapter");
    default:
      return value;
  }
}
function deriveReferenceTitle(reference: LibraryReference): string {
  const text = (reference.unstructured || "").trim();
  if (!text) return "";
  const journal = (reference.journal || "").trim();
  const year = (reference.year || "").trim();
  let end = text.length;
  if (journal) {
    let index = text.lastIndexOf(journal);
    if (index < 0) index = text.toLowerCase().lastIndexOf(journal.toLowerCase());
    if (index >= 0) end = index;
  } else if (year) {
    const marker = `(${year})`;
    const index = text.toLowerCase().lastIndexOf(marker.toLowerCase());
    if (index >= 0) end = index;
  }
  const body = text.slice(0, end).trim().replace(/[.,;:]+$/, "").trim();
  if (!body) return "";
  const etAlMarker = " et al. ";
  const etAl = body.toLowerCase().lastIndexOf(etAlMarker);
  let title: string;
  if (etAl >= 0) {
    title = body.slice(etAl + etAlMarker.length);
  } else {
    let boundary = -1;
    for (let index = 0; index < body.length - 1; index += 1) {
      if (body[index] !== "." || body[index + 1] !== " ") continue;
      const before = body.slice(0, index).trimEnd();
      const last = before.slice(-1);
      const previous = before.length >= 2 ? before.slice(-2, -1) : "";
      if (!/[A-Z]/.test(last) || (previous && /[\p{L}\p{N}]/u.test(previous))) continue;
      if (/^[A-Z0-9]/.test(body.slice(index + 2))) boundary = index + 2;
    }
    if (boundary >= 0) {
      title = body.slice(boundary);
    } else {
      const firstBreak = body.indexOf(". ");
      title = firstBreak >= 0 ? body.slice(firstBreak + 2) : body;
    }
  }
  return title.trim().replace(/[.,;:]+$/, "").trim().slice(0, 500);
}
function referenceTitle(reference: LibraryReference): string {
  return (reference.title || "").trim() || deriveReferenceTitle(reference);
}
const metaRows = computed(() => {
  const rows: { key: string; label: string; value: string }[] = [];
  if (journal.value) rows.push({ key: "journal", label: t("library.metaJournal"), value: journal.value });
  if (props.paper.published) rows.push({ key: "published", label: t("library.metaPublished"), value: props.paper.published });
  if (showDetailedInfo.value) {
    if (volume.value) rows.push({ key: "volume", label: t("library.metaVolume"), value: volume.value });
    if (issue.value) rows.push({ key: "issue", label: t("library.metaIssue"), value: issue.value });
    if (pages.value) rows.push({ key: "pages", label: t("library.metaPages"), value: pages.value });
    if (issn.value) rows.push({ key: "issn", label: t("library.metaIssn"), value: issn.value });
    if (publisher.value) rows.push({ key: "publisher", label: t("library.metaPublisher"), value: publisher.value });
    if (articleType.value) {
      rows.push({
        key: "articleType",
        label: t("library.metaArticleType"),
        value: articleTypeText(articleType.value),
      });
    }
    if (language.value) rows.push({ key: "language", label: t("library.metaLanguage"), value: language.value });
    if (publishedOnline.value && publishedOnline.value !== props.paper.published) {
      rows.push({
        key: "publishedOnline",
        label: t("library.metaPublishedOnline"),
        value: publishedOnline.value,
      });
    }
    if (publishedPrint.value && publishedPrint.value !== props.paper.published) {
      rows.push({
        key: "publishedPrint",
        label: t("library.metaPublishedPrint"),
        value: publishedPrint.value,
      });
    }
    if (metaKeywords.value.length) {
      rows.push({
        key: "keywords",
        label: t("library.metaKeywords"),
        value: metaKeywords.value.join(" · "),
      });
    }
    if (addedDate.value) {
      rows.push({ key: "added", label: t("library.metaAdded"), value: addedDate.value });
    }
  }
  return rows;
});
const attachments = computed(() => props.paper.attachments || []);
const uniquePdfSources = computed(() => dedupeLibraryPdfSources(props.pdfSources));
const selectedPdfSourceUrl = ref("");
const selectedPdfSource = computed<LibraryPdfSource | null>(() => (
  uniquePdfSources.value.find((source) => source.url === selectedPdfSourceUrl.value)
  || uniquePdfSources.value[0]
  || null
));
const userTags = computed(() => props.paper.userTags || []);
const availableTagSuggestions = computed(() => libraryAvailableTags(props.availableTags, userTags.value));
const collectionIds = computed(() => props.paper.collectionIds || []);
const assignedCollections = computed(() => props.collections.filter((collection) => (
  collectionIds.value.includes(collection.id)
)));
const collectionOptions = computed(() => props.collections
  .filter((collection) => !collectionIds.value.includes(collection.id))
  .map((collection) => ({ value: collection.id, label: collection.name })));
const tagOptions = computed(() => availableTagSuggestions.value.map((tag) => ({
  value: tag.id,
  label: `#${tag.name}`,
})));
const hasLinks = computed(() => resourceGroups.value.length > 0 || Boolean(props.paper.supplementaryUrl));

function attachmentMeta(attachment: LibraryAttachment): string {
  const kind = attachment.kind === "downloaded"
    ? t("library.attachmentDownloaded")
    : t("library.attachmentUploaded");
  const parts = [kind];
  if (attachment.pageCount !== null && attachment.pageCount !== undefined) {
    parts.push(t("library.attachmentPages", { count: attachment.pageCount }));
  }
  if (attachment.sizeBytes > 0) parts.push(formatBytes(attachment.sizeBytes));
  return parts.join(" · ");
}

function pdfSourceHost(url: string): string {
  try {
    return new URL(url).hostname.replace(/^www\./, "");
  } catch {
    return url.replace(/^https?:\/\//, "").split(/[/?#]/)[0] || url;
  }
}

function pdfSourceKindLabel(kind: string, isPreprint: boolean): string {
  if (isPreprint || kind === "preprint") return t("library.pdfSourcePreprint");
  switch (kind) {
    case "publisher":
      return t("library.pdfSourcePublisher");
    case "oa":
      return t("library.pdfSourceOa");
    case "cached":
      return t("library.pdfSourceCached");
    case "landing":
      return t("library.pdfSourceLanding");
    default:
      return t("library.pdfSourceOther");
  }
}

function submitSelectedPdfSource(): void {
  if (!selectedPdfSource.value || props.downloadingPdf || props.pdfSourcesLoading) return;
  emit("download-pdf-source", props.paper, selectedPdfSource.value);
}

async function copyPdfSourceUrl(source: LibraryPdfSource): Promise<void> {
  const copied = await copyTextToClipboard(source.url);
  ui.showToast(
    copied ? t("library.pdfSourceCopied") : t("library.pdfSourceCopyFailed"),
    !copied,
  );
}

function closeCollectionComposer(): void {
  collectionComposerOpen.value = false;
  collectionNameDraft.value = "";
}

function toggleCollectionComposer(): void {
  if (collectionComposerOpen.value) {
    closeCollectionComposer();
    return;
  }
  collectionComposerOpen.value = true;
  collectionNameDraft.value = "";
  void nextTick(() => collectionNameInputRef.value?.focus());
}

function onCollectionSelect(value: string): void {
  if (!value) return;
  closeCollectionComposer();
  emit("add-collection", props.paper, value);
}

function submitNewCollection(): void {
  const name = collectionNameDraft.value.trim();
  if (!name) return;
  closeCollectionComposer();
  emit("create-collection", props.paper, name);
}

function closeTagComposer(): void {
  tagComposerOpen.value = false;
  tagDraft.value = "";
}

function toggleTagComposer(): void {
  if (tagComposerOpen.value) {
    closeTagComposer();
    return;
  }
  tagComposerOpen.value = true;
  tagDraft.value = "";
  void nextTick(() => tagInputRef.value?.focus());
}

function submitTags(): void {
  const names = tagDraft.value
    .split(/[,，;；、\n]+/)
    .map((name) => name.trim())
    .filter(Boolean);
  if (!names.length) return;
  closeTagComposer();
  emit("add-tags", props.paper, names);
}

function onTagSelect(tagId: string): void {
  const tag = availableTagSuggestions.value.find((item) => item.id === tagId);
  if (!tag) return;
  closeTagComposer();
  emit("add-tags", props.paper, [tag.name]);
}

function expandable(element: Ref<HTMLElement | null>) {
  const expanded = ref(false);
  const overflow = ref(false);
  function measure(): void {
    // 展开时内容不再被截断，无法据此判断截断溢出；保留折叠按钮直到用户收起后重新测量。
    if (expanded.value) return;
    overflow.value = !!element.value
      && element.value.scrollHeight > element.value.clientHeight + 1;
  }
  function toggle(): void {
    expanded.value = !expanded.value;
    void nextTick(measure);
  }
  return { expanded, overflow, measure, toggle };
}

const { expanded: titleExpanded, overflow: titleOverflow, measure: measureTitle, toggle: toggleTitleExpanded } = expandable(titleRef);
const { expanded: authorsExpanded, overflow: authorsOverflow, measure: measureAuthors, toggle: toggleAuthorsExpanded } = expandable(authorsRef);
const { expanded: abstractExpanded, overflow: abstractOverflow, measure: measureAbstract, toggle: toggleAbstractExpanded } = expandable(abstractRef);
const { expanded: linksExpanded, overflow: linksOverflow, measure: measureLinks, toggle: toggleLinksExpanded } = expandable(linksRef);

function measureOverflows(): void {
  for (const measure of [measureTitle, measureAuthors, measureAbstract, measureLinks]) measure();
}

watch(shownAbstract, () => {
  abstractExpanded.value = false;
  void nextTick(measureOverflows);
});
watch(() => [shownTitle.value, authorsText.value, hasLinks.value], () => {
  titleExpanded.value = false;
  authorsExpanded.value = false;
  linksExpanded.value = false;
  void nextTick(measureOverflows);
});
watch(() => props.paper.id, () => {
  referencesExpanded.value = false;
  closeCollectionComposer();
  closeTagComposer();
  selectedPdfSourceUrl.value = uniquePdfSources.value[0]?.url || "";
});
watch(uniquePdfSources, (sources) => {
  if (!sources.length) {
    selectedPdfSourceUrl.value = "";
    return;
  }
  if (!sources.some((source) => source.url === selectedPdfSourceUrl.value)) {
    selectedPdfSourceUrl.value = sources[0].url;
  }
}, { immediate: true });

onMounted(() => {
  void nextTick(measureOverflows);
  window.addEventListener("resize", measureOverflows);
});
onBeforeUnmount(() => {
  window.removeEventListener("resize", measureOverflows);
});
</script>

<template>
  <aside class="library-details" :aria-label="t('library.detailsAria')">
    <header class="library-details-head">
      <span class="library-details-heading">{{ t("library.details") }}</span>
      <div class="library-details-head-actions">
        <IconButton
          icon="info"
          class="library-details-info-btn"
          :active="showDetailedInfo"
          :tooltip="t('library.detailedInfo')"
          :label="t('library.detailedInfo')"
          :aria-pressed="showDetailedInfo ? 'true' : 'false'"
          @click="showDetailedInfo = !showDetailedInfo"
        />
        <IconButton
          icon="x"
          class="library-details-close"
          :tooltip="t('library.closeDetails')"
          :label="t('library.closeDetails')"
          @click="emit('close')"
        />
      </div>
    </header>

    <div class="library-details-scroll">
      <div class="library-details-title-block">
        <h3
          ref="titleRef"
          class="library-details-title library-clamp-5"
          :class="{ 'is-expanded': titleExpanded }"
        >{{ shownTitle }}</h3>
        <IconButton
          v-if="translationEnabled"
          class="icon-color-language library-details-title-language"
          :active="showChineseTitle"
          data-action="toggle-title-language"
          :disabled="translatingTitle"
          :tooltip="translatingTitle ? t('paperCard.translatingTitle') : (showChineseTitle ? t('paperCard.showEnglishTitle') : t('paperCard.showChineseTitle'))"
          :label="translatingTitle ? t('paperCard.translatingTitle') : (showChineseTitle ? t('paperCard.showEnglishTitle') : t('paperCard.showChineseTitle'))"
          :aria-pressed="showChineseTitle ? 'true' : 'false'"
          @click="reading.translateTitle(paper.id)"
        >
          <AppIcon :name="translatingTitle ? 'loader-circle' : 'languages'" :spinning="translatingTitle" />
        </IconButton>
        <IconButton
          v-if="titleOverflow"
          icon="chevron-down"
          class="icon-color-action library-details-expand-btn"
          :tooltip="titleExpanded ? t('library.collapseContent') : t('library.expandContent')"
          :label="titleExpanded ? t('library.collapseContent') : t('library.expandContent')"
          :aria-expanded="titleExpanded ? 'true' : 'false'"
          @click="toggleTitleExpanded"
        />
      </div>

      <div class="library-details-meta">
        <div v-if="authorsText" class="library-detail-line">
          <span class="library-detail-label">{{ t("library.metaAuthors") }}</span>
          <div class="library-detail-value">
            <span
              ref="authorsRef"
              class="library-clamp-5 library-details-authors"
              :class="{ 'is-expanded': authorsExpanded }"
            >
              <template v-for="(author, index) in authorItems" :key="`${author.name}-${index}`">
                <a
                  v-if="author.url"
                  class="library-author-link"
                  :href="author.url"
                  target="_blank"
                  rel="noopener noreferrer"
                  :data-tooltip="author.url"
                >{{ author.name }}</a>
                <template v-else>{{ author.name }}</template>
                <template v-if="index < authorItems.length - 1">, </template>
              </template>
            </span>
            <IconButton
              v-if="authorsOverflow"
              icon="chevron-down"
              class="icon-color-action library-details-expand-btn"
              :tooltip="authorsExpanded ? t('library.collapseContent') : t('library.expandContent')"
              :label="authorsExpanded ? t('library.collapseContent') : t('library.expandContent')"
              :aria-expanded="authorsExpanded ? 'true' : 'false'"
              @click="toggleAuthorsExpanded"
            />
          </div>
        </div>
        <div v-for="row in metaRows" :key="row.key" class="library-detail-line">
          <span class="library-detail-label">{{ row.label }}</span>
          <span class="library-detail-value">{{ row.value }}</span>
        </div>
        <div v-if="displayDoi" class="library-detail-line">
          <span class="library-detail-label">{{ t("library.metaDoi") }}</span>
          <span class="library-detail-value">
            <a
              class="library-meta-doi"
              :href="doiUrl"
              target="_blank"
              rel="noopener"
              :data-tooltip="t('library.openDoi')"
            >{{ displayDoi }}</a>
          </span>
        </div>
      </div>

      <section class="library-details-section">
        <div class="library-details-section-head">
          <h4>{{ t("library.abstract") }}</h4>
        </div>
        <p
          v-if="abstractText"
          ref="abstractRef"
          class="library-details-abstract library-clamp-5"
          :class="{ 'is-expanded': abstractExpanded }"
        >{{ shownAbstract }}</p>
        <p v-else class="library-details-empty">{{ t("library.noAbstract") }}</p>
        <div v-if="abstractText && (translationEnabled || abstractOverflow)" class="library-details-abstract-actions">
          <IconButton
            v-if="translationEnabled"
            class="icon-color-language"
            :active="showChinese"
            :disabled="translating"
            :tooltip="translating
              ? t('paperCard.translating')
              : (showChinese ? t('paperCard.showEnglish') : t('paperCard.showChinese'))"
            :label="translating
              ? t('paperCard.translating')
              : (showChinese ? t('paperCard.showEnglish') : t('paperCard.showChinese'))"
            :aria-pressed="showChinese ? 'true' : 'false'"
            @click="reading.translateAbstract(paper.id)"
          >
            <AppIcon
              :name="translating ? 'loader-circle' : 'languages'"
              :spinning="translating"
            />
          </IconButton>
          <IconButton
            v-if="abstractOverflow"
            icon="chevron-down"
            class="icon-color-action"
            :tooltip="abstractExpanded ? t('library.collapseContent') : t('library.expandContent')"
            :label="abstractExpanded ? t('library.collapseContent') : t('library.expandContent')"
            :aria-expanded="abstractExpanded ? 'true' : 'false'"
            @click="toggleAbstractExpanded"
          />
        </div>
      </section>

      <section v-if="hasLinks" class="library-details-section">
        <div class="library-details-section-head">
          <h4>{{ t("library.links") }}</h4>
        </div>
        <div
          ref="linksRef"
          class="library-details-links"
          :class="{ 'is-collapsed': !linksExpanded }"
        >
          <template v-for="group in resourceGroups" :key="group.key">
            <a
              v-if="group.links.length === 1"
              class="icon-btn"
              :class="`icon-color-${group.color}`"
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
            :href="paper.supplementaryUrl"
            target="_blank"
            rel="noopener noreferrer"
            :data-tooltip="t('paperCard.openSupplement')"
            :aria-label="t('paperCard.openSupplement')"
          >
            <span class="icon-badge" aria-hidden="true">{{ t("paperCard.supplementBadge") }}</span>
          </a>
        </div>
        <IconButton
          v-if="linksOverflow"
          icon="chevron-down"
          class="icon-color-action library-details-expand-btn"
          :tooltip="linksExpanded ? t('library.collapseContent') : t('library.expandContent')"
          :label="linksExpanded ? t('library.collapseContent') : t('library.expandContent')"
          :aria-expanded="linksExpanded ? 'true' : 'false'"
          @click="toggleLinksExpanded"
        />
      </section>

      <section
        v-if="references.length"
        class="library-details-section library-references-section"
      >
        <div class="library-details-section-head">
          <h4>{{ t("library.referencesTitle", { count: references.length }) }}</h4>
        </div>
        <ol class="library-reference-list">
          <li
            v-for="(reference, index) in visibleReferences"
            :key="`${reference.key || index}-${reference.doi || reference.url || index}`"
            class="library-reference-item"
          >
            <span class="library-reference-number" aria-hidden="true">{{ index + 1 }}.</span>
            <span class="library-reference-body">
              <a
                v-if="reference.url"
                class="library-reference-title library-reference-link"
                :href="reference.url"
                target="_blank"
                rel="noopener noreferrer"
                :data-tooltip="reference.url"
              >{{ reference.title }}</a>
              <span v-else class="library-reference-title">{{ reference.title }}</span>
              <span v-if="reference.journal" class="library-reference-journal">{{ reference.journal }}</span>
            </span>
          </li>
        </ol>
        <button
          v-if="references.length > 3"
          type="button"
          class="text-btn library-references-toggle"
          :aria-expanded="referencesExpanded ? 'true' : 'false'"
          @click="referencesExpanded = !referencesExpanded"
        >
          <AppIcon name="chevron-down" :class="{ 'is-rotated': referencesExpanded }" />
          <span>
            {{ referencesExpanded
              ? t("library.collapseReferences")
              : t("library.showAllReferences", { count: references.length - 3 }) }}
          </span>
        </button>
      </section>

      <section class="library-details-section">
        <div class="library-details-section-head">
          <h4>{{ t("library.sectionAttachments") }}</h4>
          <button
            type="button"
            class="text-btn library-details-add-pdf"
            :disabled="addingPdf"
            @click="emit('add-pdf', paper)"
          >
            <AppIcon
              :name="addingPdf ? 'loader-circle' : 'plus'"
              :spinning="addingPdf"
            />
            {{ addingPdf ? t("library.addingPdf") : t("library.addPdf") }}
          </button>
        </div>
        <div v-if="attachments.length" class="library-attachment-list">
          <div v-for="attachment in attachments" :key="attachment.id" class="library-attachment-item">
            <button
              type="button"
              class="library-attachment-open"
              :aria-label="t('library.attachmentOpen', { name: attachment.displayName })"
              :data-tooltip="t('library.attachmentOpen', { name: attachment.displayName })"
              @click="emit('open-attachment', paper, attachment)"
            >
              <AppIcon name="file-pdf" class="library-pdf-icon" />
              <span class="library-attachment-body">
                <span class="library-attachment-name">{{ attachment.displayName }}</span>
                <span class="library-attachment-meta">{{ attachmentMeta(attachment) }}</span>
              </span>
            </button>
            <IconButton
              icon="trash-2"
              class="library-attachment-delete"
              :disabled="deletingIds.has(attachment.id)"
              :label="t('library.attachmentDelete', { name: attachment.displayName })"
              :tooltip="t('library.attachmentDelete', { name: attachment.displayName })"
              @click="emit('delete-attachment', paper, attachment)"
            />
          </div>
        </div>
        <p v-else class="library-details-empty">{{ t("library.noAttachments") }}</p>

        <div v-if="showDetailedInfo" class="library-pdf-sources">
          <div class="library-pdf-sources-head">
            <div class="library-pdf-sources-heading">
              <h5>{{ t("library.pdfSourcesTitle") }}</h5>
              <p class="library-pdf-sources-hint">
                {{ attachments.length ? t("library.pdfSourcesAppendHint") : t("library.pdfSourcesHint") }}
              </p>
            </div>
            <button
              type="button"
              class="library-pdf-sources-refresh"
              :disabled="pdfSourcesLoading"
              :aria-label="t('library.pdfSourcesRefresh')"
              :data-tooltip="t('library.pdfSourcesRefresh')"
              @click="emit('refresh-pdf-sources', paper)"
            >
              <AppIcon name="refresh-cw" :spinning="pdfSourcesLoading" />
            </button>
          </div>

          <p
            v-if="pdfSourcesError && !uniquePdfSources.length"
            class="library-pdf-sources-message is-error"
          >
            {{ t("library.pdfSourceLoadFailed", { error: pdfSourcesError }) }}
          </p>
          <p
            v-else-if="pdfSourcesLoading && !uniquePdfSources.length"
            class="library-pdf-sources-message"
          >
            {{ t("library.pdfSourcesLoading") }}
          </p>
          <p v-else-if="!uniquePdfSources.length" class="library-pdf-sources-message">
            {{ t("library.pdfSourcesEmpty") }}
          </p>
          <template v-else>
            <div
              class="library-pdf-source-list"
              role="radiogroup"
              :aria-label="t('library.pdfSourcesTitle')"
            >
              <div
                v-for="(source, index) in uniquePdfSources"
                :key="source.url"
                class="library-pdf-source-item"
                :class="{
                  'is-selected': selectedPdfSource?.url === source.url,
                  'is-preprint': source.isPreprint || source.kind === 'preprint',
                }"
              >
                <label class="library-pdf-source-choice">
                  <input
                    v-model="selectedPdfSourceUrl"
                    type="radio"
                    class="library-pdf-source-radio"
                    :name="`library-pdf-source-${paper.id}`"
                    :value="source.url"
                  >
                  <span class="library-pdf-source-marker" aria-hidden="true"></span>
                  <span class="library-pdf-source-body">
                    <span class="library-pdf-source-line">
                      <span
                        class="library-pdf-source-badge"
                        :class="{
                          'is-publisher': source.kind === 'publisher' && !source.isPreprint,
                          'is-preprint': source.isPreprint || source.kind === 'preprint',
                          'is-oa': source.kind === 'oa' && !source.isPreprint,
                          'is-landing': source.kind === 'landing',
                        }"
                      >{{ pdfSourceKindLabel(source.kind, source.isPreprint) }}</span>
                      <span class="library-pdf-source-label">
                        {{ source.label || pdfSourceHost(source.url) }}
                      </span>
                      <span
                        v-if="index === 0 && uniquePdfSources.length > 1"
                        class="library-pdf-source-preferred"
                      >{{ t("library.pdfSourcePreferred") }}</span>
                    </span>
                    <span
                      v-if="!source.label || source.label.toLowerCase() !== pdfSourceHost(source.url).toLowerCase()"
                      class="library-pdf-source-url"
                      :title="source.url"
                    >{{ pdfSourceHost(source.url) }}</span>
                  </span>
                </label>
                <button
                  type="button"
                  class="library-pdf-source-copy"
                  :aria-label="t('library.pdfSourceCopy')"
                  :data-tooltip="t('library.pdfSourceCopy')"
                  @click.stop="copyPdfSourceUrl(source)"
                >
                  <AppIcon name="copy" />
                </button>
              </div>
            </div>
            <button
              type="button"
              class="library-pdf-source-download"
              :disabled="!selectedPdfSource || downloadingPdf || pdfSourcesLoading"
              @click="submitSelectedPdfSource"
            >
              <AppIcon
                :name="downloadingPdf ? 'loader-circle' : 'download'"
                :spinning="downloadingPdf"
              />
              <span>
                {{ downloadingPdf
                  ? t("library.downloadingSelectedPdf")
                  : t("library.downloadSelectedPdf") }}
              </span>
            </button>
            <p
              v-if="pdfSourcesError"
              class="library-pdf-sources-message is-error"
            >
              {{ t("library.pdfSourceLoadFailed", { error: pdfSourcesError }) }}
            </p>
          </template>
        </div>
      </section>

      <section class="library-details-section">
        <div class="library-details-section-head">
          <h4>{{ t("library.sectionCollections") }}</h4>
        </div>
        <div class="library-chip-list">
          <span v-for="collection in assignedCollections" :key="collection.id" class="library-chip is-collection">
            <span class="library-chip-text">{{ collection.name }}</span>
            <button
              type="button"
              class="library-chip-remove"
              :data-tooltip="t('library.removeFromCollection', { name: collection.name })"
              :aria-label="t('library.removeFromCollection', { name: collection.name })"
              @click="emit('remove-collection', paper, collection.id)"
            >
              <AppIcon name="x" />
            </button>
          </span>
          <button
            type="button"
            class="library-chip-add"
            :class="{ 'is-active': collectionComposerOpen }"
            :aria-label="collectionComposerOpen ? t('common.cancel') : t('library.addCollection')"
            :data-tooltip="collectionComposerOpen ? t('common.cancel') : t('library.addCollection')"
            :aria-expanded="collectionComposerOpen ? 'true' : 'false'"
            :aria-controls="collectionComposerOpen ? 'library-details-collection-composer' : undefined"
            @click="toggleCollectionComposer"
          >
            <AppIcon :name="collectionComposerOpen ? 'x' : 'plus'" />
          </button>
          <form
            v-if="collectionComposerOpen"
            id="library-details-collection-composer"
            class="library-relation-editor"
            @submit.prevent="submitNewCollection"
          >
            <input
              ref="collectionNameInputRef"
              v-model="collectionNameDraft"
              type="text"
              class="library-relation-input"
              maxlength="80"
              autocomplete="off"
              :placeholder="t('library.newCollectionPlaceholder')"
              :aria-label="t('library.newCollectionPlaceholder')"
              @keydown.escape.prevent="toggleCollectionComposer"
            >
            <AppSelect
              v-if="collectionOptions.length"
              class="library-relation-select"
              :model-value="''"
              :options="collectionOptions"
              :placeholder="t('library.selectCollection')"
              :aria-label="t('library.selectCollection')"
              @update:model-value="onCollectionSelect"
            />
          </form>
        </div>
      </section>

      <section class="library-details-section">
        <div class="library-details-section-head">
          <h4>{{ t("library.sectionTags") }}</h4>
        </div>
        <div class="library-chip-list">
          <span v-for="tag in userTags" :key="tag.id" class="library-chip is-tag">
            <span class="library-chip-text">#{{ tag.name }}</span>
            <button
              type="button"
              class="library-chip-remove"
              :data-tooltip="t('library.removeTag', { name: tag.name })"
              :aria-label="t('library.removeTag', { name: tag.name })"
              @click="emit('remove-tag', paper, tag)"
            >
              <AppIcon name="x" />
            </button>
          </span>
          <button
            type="button"
            class="library-chip-add"
            :class="{ 'is-active': tagComposerOpen }"
            :aria-label="tagComposerOpen ? t('common.cancel') : t('library.addTag')"
            :data-tooltip="tagComposerOpen ? t('common.cancel') : t('library.addTag')"
            :aria-expanded="tagComposerOpen ? 'true' : 'false'"
            :aria-controls="tagComposerOpen ? 'library-details-tag-composer' : undefined"
            @click="toggleTagComposer"
          >
            <AppIcon :name="tagComposerOpen ? 'x' : 'plus'" />
          </button>
          <form
            v-if="tagComposerOpen"
            id="library-details-tag-composer"
            class="library-relation-editor"
            @submit.prevent="submitTags"
          >
            <input
              ref="tagInputRef"
              v-model="tagDraft"
              type="text"
              class="library-relation-input"
              autocomplete="off"
              spellcheck="false"
              maxlength="256"
              :placeholder="t('library.tagPlaceholder')"
              :aria-label="t('library.tagInputAria', { title: paper.title })"
              @keydown.escape.prevent="toggleTagComposer"
            >
            <AppSelect
              v-if="tagOptions.length"
              class="library-relation-select"
              :model-value="''"
              :options="tagOptions"
              :placeholder="t('library.selectTag')"
              :aria-label="t('library.selectTag')"
              @update:model-value="onTagSelect"
            />
          </form>
        </div>
      </section>
    </div>
  </aside>
</template>
