<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { formatBytes, iconSvg } from "../../domain";
import type {
  LibraryAttachment,
  LibraryCollection,
  LibraryPaperItem,
  LibraryTag,
} from "../../types/api";
import AppSelect from "../ui/AppSelect.vue";
import { useContentStore } from "../../stores/content";
import { useReadingStore } from "../../stores/reading";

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
const abstractExpanded = ref(false);
const newCollectionOpen = ref(false);
const newCollectionName = ref("");

const authorsText = computed(() => (props.paper.authors || [])
  .map((author) => String(author || "").trim())
  .filter(Boolean)
  .join(", "));
const journal = computed(() => {
  const value = (props.paper.journal || "").trim();
  return value && value.toLowerCase() !== "library" ? value : "";
});
const displayDoi = computed(() => {
  const value = (props.paper.doi || "").trim();
  return value && !value.toLowerCase().startsWith("local:") ? value : "";
});
const doiUrl = computed(() => `https://doi.org/${displayDoi.value
  .split("/")
  .map((part) => encodeURIComponent(part))
  .join("/")}`);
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
const abstractLong = computed(() => (
  shownAbstract.value.length > 120 || abstractText.value.length > 120
));
const addedDate = computed(() => (
  props.paper.poolAddedAt || props.paper.collectedDate || ""
).slice(0, 10));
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
</script>

<template>
  <aside class="library-details" :aria-label="t('library.detailsAria')">
    <header class="library-details-head">
      <span class="library-details-heading">{{ t("library.details") }}</span>
      <button
        type="button"
        class="icon-btn library-details-close"
        :data-tooltip="t('library.closeDetails')"
        :aria-label="t('library.closeDetails')"
        @click="emit('close')"
      >
        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('x')"></span>
      </button>
    </header>

    <div class="library-details-scroll">
      <h3 class="library-details-title">{{ paper.title }}</h3>

      <div class="library-details-meta">
        <div v-if="authorsText" class="library-detail-line">
          <span class="library-detail-label">{{ t("library.metaAuthors") }}</span>
          <span class="library-detail-value">{{ authorsText }}</span>
        </div>
        <div v-if="journal" class="library-detail-line">
          <span class="library-detail-label">{{ t("library.metaJournal") }}</span>
          <span class="library-detail-value">{{ journal }}</span>
        </div>
        <div v-if="paper.published" class="library-detail-line">
          <span class="library-detail-label">{{ t("library.metaPublished") }}</span>
          <span class="library-detail-value">{{ paper.published }}</span>
        </div>
        <div v-if="addedDate" class="library-detail-line">
          <span class="library-detail-label">{{ t("library.metaAdded") }}</span>
          <span class="library-detail-value">{{ addedDate }}</span>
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
          <button
            v-if="abstractText && translationEnabled"
            type="button"
            class="text-btn library-details-translate"
            :class="{ 'is-active': showChinese }"
            :disabled="translating"
            :aria-pressed="showChinese ? 'true' : 'false'"
            :data-tooltip="translating
              ? t('paperCard.translating')
              : (showChinese ? t('paperCard.showEnglish') : t('paperCard.showChinese'))"
            @click="reading.translateAbstract(paper.id)"
          >
            <span
              class="icon-svg"
              :class="{ 'is-spinning': translating }"
              aria-hidden="true"
              v-html="iconSvg(translating ? 'loader-circle' : 'languages')"
            ></span>
            <span>{{ translating
              ? t("paperCard.translating")
              : (showChinese ? t("paperCard.showEnglish") : t("paperCard.showChinese")) }}</span>
          </button>
        </div>
        <p
          v-if="abstractText"
          class="library-details-abstract"
          :class="{ 'is-expanded': abstractExpanded }"
        >{{ shownAbstract }}</p>
        <p v-else class="library-details-empty">{{ t("library.noAbstract") }}</p>
        <button
          v-if="abstractText && abstractLong"
          type="button"
          class="text-btn library-details-abstract-toggle"
          :aria-expanded="abstractExpanded ? 'true' : 'false'"
          @click="abstractExpanded = !abstractExpanded"
        >
          <span
            class="icon-svg"
            :class="{ 'is-expanded': abstractExpanded }"
            aria-hidden="true"
            v-html="iconSvg('chevron-down')"
          ></span>
          {{ abstractExpanded ? t("library.abstractHide") : t("library.abstractShow") }}
        </button>
      </section>

      <section class="library-details-section">
        <div class="library-details-section-head">
          <h4>
            <span class="icon-svg" aria-hidden="true" v-html="iconSvg('paperclip')"></span>
            {{ t("library.sectionAttachments") }}
          </h4>
          <button
            type="button"
            class="text-btn library-details-add-pdf"
            :disabled="addingPdf"
            @click="emit('add-pdf', paper)"
          >
            <span
              class="icon-svg"
              :class="{ 'is-spinning': addingPdf }"
              aria-hidden="true"
              v-html="iconSvg(addingPdf ? 'loader-circle' : 'plus')"
            ></span>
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
              <span class="icon-svg library-pdf-icon" aria-hidden="true" v-html="iconSvg('file-pdf')"></span>
              <span class="library-attachment-body">
                <span class="library-attachment-name">{{ attachment.displayName }}</span>
                <span class="library-attachment-meta">{{ attachmentMeta(attachment) }}</span>
              </span>
            </button>
            <button
              type="button"
              class="icon-btn library-attachment-delete"
              :disabled="deletingIds.has(attachment.id)"
              :aria-label="t('library.attachmentDelete', { name: attachment.displayName })"
              :data-tooltip="t('library.attachmentDelete', { name: attachment.displayName })"
              @click="emit('delete-attachment', paper, attachment)"
            >
              <span class="icon-svg" aria-hidden="true" v-html="iconSvg('trash-2')"></span>
            </button>
          </div>
        </div>
        <p v-else class="library-details-empty">{{ t("library.noAttachments") }}</p>
      </section>

      <section class="library-details-section">
        <div class="library-details-section-head">
          <h4>
            <span class="icon-svg" aria-hidden="true" v-html="iconSvg('folder')"></span>
            {{ t("library.sectionCollections") }}
          </h4>
          <button
            type="button"
            class="text-btn library-details-add-collection"
            :aria-expanded="newCollectionOpen ? 'true' : 'false'"
            @click="toggleNewCollection"
          >
            <span class="icon-svg" aria-hidden="true" v-html="iconSvg(newCollectionOpen ? 'x' : 'plus')"></span>
            {{ t("library.newCollection") }}
          </button>
        </div>
        <form
          v-if="newCollectionOpen"
          class="library-details-inline-form"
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
          <button
            type="submit"
            class="icon-btn"
            :disabled="!newCollectionName.trim()"
            :aria-label="t('common.confirm')"
          >
            <span class="icon-svg" aria-hidden="true" v-html="iconSvg('check')"></span>
          </button>
          <button
            type="button"
            class="icon-btn"
            :aria-label="t('common.cancel')"
            @click="toggleNewCollection"
          >
            <span class="icon-svg" aria-hidden="true" v-html="iconSvg('x')"></span>
          </button>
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
              <span class="icon-svg" aria-hidden="true" v-html="iconSvg('x')"></span>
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
          <h4>
            <span class="icon-svg" aria-hidden="true" v-html="iconSvg('tag')"></span>
            {{ t("library.sectionTags") }}
          </h4>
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
              <span class="icon-svg" aria-hidden="true" v-html="iconSvg('x')"></span>
            </button>
          </span>
          <input
            v-model="tagDraft"
            type="text"
            class="library-tag-input"
            autocomplete="off"
            spellcheck="false"
            maxlength="64"
            :placeholder="t('library.tagPlaceholder')"
            :aria-label="t('library.tagInputAria', { title: paper.title })"
            @keydown.enter.prevent="submitTags"
          >
        </div>
      </section>
    </div>
  </aside>
</template>
