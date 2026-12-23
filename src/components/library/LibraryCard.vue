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
  (event: "open-attachment", paper: LibraryPaperItem, attachment: LibraryAttachment): void;
  (event: "delete-attachment", paper: LibraryPaperItem, attachment: LibraryAttachment): void;
  (event: "add-pdf", paper: LibraryPaperItem): void;
  (event: "add-collection", paper: LibraryPaperItem, collectionId: string): void;
  (event: "remove-collection", paper: LibraryPaperItem, collectionId: string): void;
  (event: "add-tags", paper: LibraryPaperItem, names: string[]): void;
  (event: "remove-tag", paper: LibraryPaperItem, tag: LibraryTag): void;
}>();

const tagDraft = ref("");
const abstractExpanded = ref(false);

const authors = computed(() => (props.paper.authors || [])
  .map((author) => String(author || "").trim())
  .filter(Boolean));
const authorsText = computed(() => authors.value.join(", "));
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
const abstractLong = computed(() => abstractText.value.length > 220 || abstractText.value.includes("\n"));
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

function submitTags(): void {
  const names = tagDraft.value
    .split(/[,，;；\n]+/)
    .map((name) => name.trim())
    .filter(Boolean);
  tagDraft.value = "";
  if (!names.length) return;
  emit("add-tags", props.paper, names);
}
</script>

<template>
  <article class="library-card" :data-paper-id="paper.id">
    <header class="library-card-head">
      <div class="library-card-heading">
        <h3 class="library-card-title">{{ paper.title }}</h3>
        <p v-if="authorsText || journal || paper.published || displayDoi" class="library-card-meta">
          <span v-if="authorsText" class="library-meta-authors">{{ authorsText }}</span>
          <span v-if="journal" class="library-meta-journal">{{ journal }}</span>
          <span v-if="paper.published" class="library-meta-date">{{ paper.published }}</span>
          <a
            v-if="displayDoi"
            class="library-meta-doi"
            :href="doiUrl"
            target="_blank"
            rel="noopener"
            :data-tooltip="t('library.openDoi')"
          >{{ displayDoi }}</a>
        </p>
      </div>
      <span
        v-if="attachments.length"
        class="library-attachment-count"
        :data-tooltip="t('library.attachmentCount', { count: attachments.length })"
        :aria-label="t('library.attachmentCount', { count: attachments.length })"
      >
        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('paperclip')"></span>
        {{ attachments.length }}
      </span>
    </header>

    <div v-if="abstractText" class="library-card-abstract" :class="{ 'is-expanded': abstractExpanded }">
      <p>{{ abstractText }}</p>
      <button
        v-if="abstractLong"
        type="button"
        class="text-btn library-abstract-toggle"
        :aria-expanded="abstractExpanded"
        @click="abstractExpanded = !abstractExpanded"
      >{{ abstractExpanded ? t("library.abstractHide") : t("library.abstractShow") }}</button>
    </div>

    <div
      v-if="assignedCollections.length || collectionOptions.length > 1"
      class="library-card-row library-card-collections"
    >
      <span class="library-row-label">
        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('folder')"></span>
        {{ t("library.sectionCollections") }}
      </span>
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
    </div>

    <div class="library-card-row library-card-tags">
      <span class="library-row-label">
        <span class="icon-svg" aria-hidden="true" v-html="iconSvg('tag')"></span>
        {{ t("library.sectionTags") }}
      </span>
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
    </div>

    <div class="library-card-row library-card-attachments">
      <div class="library-row-head">
        <span class="library-row-label">
          <span class="icon-svg" aria-hidden="true" v-html="iconSvg('paperclip')"></span>
          {{ t("library.sectionAttachments") }}
        </span>
        <button
          type="button"
          class="text-btn library-card-add-pdf-btn"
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
            <span class="library-attachment-name">{{ attachment.displayName }}</span>
            <span class="library-attachment-meta">{{ attachmentMeta(attachment) }}</span>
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
      <p v-else class="library-no-attachments">{{ t("library.noAttachments") }}</p>
    </div>
  </article>
</template>
