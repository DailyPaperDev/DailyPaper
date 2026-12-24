<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch, type Ref } from "vue";
import AppIcon from "../ui/AppIcon.vue";
import { useI18n } from "vue-i18n";
import { formatBytes } from "../../domain";
import {
  libraryAddedDate,
  libraryAuthorsText,
  libraryDoiText,
  libraryDoiUrl,
  libraryJournalText,
} from "../../domain/library";
import { useResourceGroupPopover } from "../../composables/useResourceGroupPopover";
import { useContentStore } from "../../stores/content";
import { useReadingStore } from "../../stores/reading";
import type {
  LibraryAttachment,
  LibraryCollection,
  LibraryPaperItem,
  LibraryTag,
} from "../../types/api";
import AppSelect from "../ui/AppSelect.vue";
import IconButton from "../ui/IconButton.vue";

const { t } = useI18n();

const props = withDefaults(defineProps<{
  paper: LibraryPaperItem;
  collections: LibraryCollection[];
  deletingIds?: Set<string>;
  addingPdf?: boolean;
}>(), {
  deletingIds: () => new Set<string>(),
  addingPdf: false,
});

const emit = defineEmits<{
  (event: "close"): void;
  (event: "open-attachment", paper: LibraryPaperItem, attachment: LibraryAttachment): void;
  (event: "delete-attachment", paper: LibraryPaperItem, attachment: LibraryAttachment): void;
  (event: "add-pdf", paper: LibraryPaperItem): void;
  (event: "create-collection", paper: LibraryPaperItem, name: string): void;
  (event: "add-collection", paper: LibraryPaperItem, collectionId: string): void;
  (event: "remove-collection", paper: LibraryPaperItem, collectionId: string): void;
  (event: "add-tags", paper: LibraryPaperItem, names: string[]): void;
  (event: "remove-tag", paper: LibraryPaperItem, tag: LibraryTag): void;
}>();

const content = useContentStore();
const reading = useReadingStore();
const tagDraft = ref("");
const newCollectionOpen = ref(false);
const newCollectionName = ref("");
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
const addedDate = computed(() => libraryAddedDate(props.paper));
const metaRows = computed(() => {
  const rows: { key: string; label: string; value: string }[] = [];
  if (journal.value) rows.push({ key: "journal", label: t("library.metaJournal"), value: journal.value });
  if (showDetailedInfo.value) {
    const volumeIssue = [volume.value, issue.value].filter(Boolean).join(" · ");
    if (volumeIssue) rows.push({ key: "volume", label: t("library.metaVolumeIssue"), value: volumeIssue });
    if (pages.value) rows.push({ key: "pages", label: t("library.metaPages"), value: pages.value });
  }
  if (props.paper.published) rows.push({ key: "published", label: t("library.metaPublished"), value: props.paper.published });
  if (showDetailedInfo.value && addedDate.value) {
    rows.push({ key: "added", label: t("library.metaAdded"), value: addedDate.value });
  }
  return rows;
});
const attachments = computed(() => props.paper.attachments || []);
const userTags = computed(() => props.paper.userTags || []);
const collectionIds = computed(() => props.paper.collectionIds || []);
const assignedCollections = computed(() => props.collections.filter((collection) => (
  collectionIds.value.includes(collection.id)
)));
const collectionOptions = computed(() => {
  const options = [{ value: "", label: t("library.addToCollection") }];
  for (const collection of props.collections) {
    if (collectionIds.value.includes(collection.id)) continue;
    options.push({ value: collection.id, label: collection.name });
  }
  return options;
});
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

function onCollectionSelect(value: string): void {
  if (!value) return;
  emit("add-collection", props.paper, value);
}

function toggleNewCollection(): void {
  newCollectionOpen.value = !newCollectionOpen.value;
  newCollectionName.value = "";
}

function submitNewCollection(): void {
  const name = newCollectionName.value.trim();
  if (!name) return;
  newCollectionOpen.value = false;
  newCollectionName.value = "";
  emit("create-collection", props.paper, name);
}

function submitTags(): void {
  const names = tagDraft.value
    .split(/[,，;；、\n]+/)
    .map((name) => name.trim())
    .filter(Boolean);
  tagDraft.value = "";
  if (!names.length) return;
  emit("add-tags", props.paper, names);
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
watch(() => [props.paper.title, authorsText.value, hasLinks.value], () => {
  titleExpanded.value = false;
  authorsExpanded.value = false;
  linksExpanded.value = false;
  void nextTick(measureOverflows);
});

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
        >{{ paper.title }}</h3>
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
              class="library-clamp-5"
              :class="{ 'is-expanded': authorsExpanded }"
            >{{ authorsText }}</span>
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
      </section>

      <section class="library-details-section">
        <div class="library-details-section-head">
          <h4>{{ t("library.sectionCollections") }}</h4>
          <button
            type="button"
            class="text-btn library-details-add-collection"
            :aria-expanded="newCollectionOpen ? 'true' : 'false'"
            @click="toggleNewCollection"
          >
            <AppIcon :name="newCollectionOpen ? 'x' : 'plus'" />
            {{ t("library.newCollection") }}
          </button>
        </div>
        <form
          v-if="newCollectionOpen"
          class="library-inline-form"
          @submit.prevent="submitNewCollection"
        >
          <input
            v-model="newCollectionName"
            type="text"
            maxlength="80"
            autocomplete="off"
            :placeholder="t('library.collectionNamePlaceholder')"
            :aria-label="t('library.collectionNamePlaceholder')"
            @keydown.escape.prevent="toggleNewCollection"
          >
          <IconButton
            type="submit"
            icon="check"
            :disabled="!newCollectionName.trim()"
            :label="t('common.confirm')"
          />
          <IconButton
            icon="x"
            :label="t('common.cancel')"
            @click="toggleNewCollection"
          />
        </form>
        <div v-if="assignedCollections.length || collectionOptions.length > 1" class="library-chip-list">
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
          <AppSelect
            v-if="collectionOptions.length > 1"
            class="library-collection-select"
            :model-value="''"
            :options="collectionOptions"
            :aria-label="t('library.addToCollection')"
            @update:model-value="onCollectionSelect"
          />
        </div>
        <p v-else-if="!newCollectionOpen" class="library-details-empty">{{ t("library.noCollections") }}</p>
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
          <input
            v-model="tagDraft"
            type="text"
            class="library-tag-input"
            autocomplete="off"
            spellcheck="false"
            maxlength="256"
            :placeholder="t('library.tagPlaceholder')"
            :aria-label="t('library.tagInputAria', { title: paper.title })"
            @keydown.enter.prevent="submitTags"
          >
        </div>
      </section>
    </div>
  </aside>
</template>
