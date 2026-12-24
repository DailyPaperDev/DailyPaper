<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from "vue";
import AppIcon from "../components/ui/AppIcon.vue";
import { useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import { errorMessage } from "../domain";
import {
  libraryAddedDate,
  libraryAuthorsText,
  libraryDoiText,
  libraryDoiUrl,
  libraryJournalText,
} from "../domain/library";
import { applyQueryPatch, currentRouteTarget, useRouteWriter } from "../composables/useUrlQuery";
import { useLibraryColumns, type LibraryColumnKey } from "../composables/useLibraryColumns";
import { useLibraryImport } from "../composables/useLibraryImport";
import { parseLibraryRouteState, type LibraryRouteState } from "../domain/urlState";
import { useLibraryStore } from "../stores/library";
import { useContentStore } from "../stores/content";
import { DEFAULT_PAGE_SIZE, PAGE_SIZE_OPTIONS, useUiStore } from "../stores/ui";
import type {
  LibraryAttachment,
  LibraryCollection,
  LibraryPaperItem,
  LibraryTag,
} from "../types/api";
import LibraryDetailsPanel from "../components/library/LibraryDetailsPanel.vue";
import LibraryDuplicateDialog from "../components/library/LibraryDuplicateDialog.vue";
import ContextMenu from "../components/ui/ContextMenu.vue";
import IconButton from "../components/ui/IconButton.vue";
import PagerBar from "../components/ui/PagerBar.vue";
import FlowerIcon from "../components/ui/FlowerIcon.vue";
import { useConfirmStore } from "../stores/confirm";

const { t } = useI18n();
const route = useRoute();
const writer = useRouteWriter();
const ui = useUiStore();
const library = useLibraryStore();
const content = useContentStore();
const confirmDialog = useConfirmStore();

const {
  LIBRARY_COLUMNS,
  tableRef,
  tableScrollRef,
  columnsWrapRef,
  columnsButtonRef,
  columnsMenuOpen,
  visibleColumnSet,
  visibleColumnDefs,
  headerColumns,
  effectiveWidths,
  effectiveTableWidth,
  resizingColumn,
  sortState,
  toggleColumnsMenu,
  toggleColumn,
  resetColumns,
  sortIcon,
  ariaSort,
  toggleSort,
  startColumnResize,
  autoFitColumn,
} = useLibraryColumns();

let hydrated = false;
const sidebarRef = ref<HTMLElement | null>(null);
const doiInput = ref("");
const newCollectionOpen = ref(false);
const newCollectionName = ref("");
const creatingCollection = ref(false);
const editingCollectionId = ref<string | null>(null);
const editingCollectionName = ref("");
const savingCollection = ref(false);
const deletingIds = reactive(new Set<string>());
const selectedPaperId = ref<string | null>(null);
const openCollectionMenuId = ref<string | null>(null);
const rowMenu = ref<{ paperId: string; x: number; y: number; mode: "menu" | "tags" } | null>(null);
const rowMenuTagInputRef = ref<HTMLInputElement | null>(null);
const rowMenuTagDraft = ref("");
let lastRowClick: { paperId: string; at: number } | null = null;

const {
  duplicatePrompt,
  duplicateBusy,
  dragActive,
  dropQueue,
  confirmDuplicateDecision,
  cancelDuplicateDecision,
  jumpFromDuplicate,
  addPdfToLibrary,
  addPdfToPaper,
} = useLibraryImport({
  selectPaperId: (paperId) => {
    selectedPaperId.value = paperId;
  },
  locatePaper: (paper) => library.locatePaper(paper),
});

const selectedPaper = computed<LibraryPaperItem | null>(() => (
  library.visibleItems.find((paper) => paper.id === selectedPaperId.value) || null
));
const rowMenuPaper = computed<LibraryPaperItem | null>(() => (
  library.visibleItems.find((paper) => paper.id === rowMenu.value?.paperId) || null
));
const activeFilters = computed(() => {
  const filters: { key: string; label: string; clear: () => void }[] = [];
  if (library.activeCollection) {
    filters.push({
      key: "collection",
      label: library.activeCollection.name,
      clear: () => library.setCollection(null),
    });
  }
  if (library.activeTag) {
    filters.push({
      key: "tag",
      label: `#${library.activeTag.name}`,
      clear: () => library.setTag(null),
    });
  }
  if (library.query.trim()) {
    filters.push({
      key: "query",
      label: `“${library.query}”`,
      clear: () => library.setQuery(""),
    });
  }
  return filters;
});

function sameAsRoute(state: LibraryRouteState): boolean {
  return library.loaded
    && library.query === state.query
    && library.collectionId === state.collectionId
    && library.tagId === state.tagId
    && library.sort === state.sort
    && library.page === state.page;
}

function writeRoute(): void {
  if (!hydrated) return;
  void writer.write((current) => {
    if (current.name !== "library") return null;
    const query = applyQueryPatch(current.query, {
      q: library.query || null,
      collection: library.collectionId || null,
      tag: library.tagId || null,
      sort: library.sort !== "added" ? library.sort : null,
      page: library.page > 1 ? library.page : null,
      pageSize: ui.pageSize !== DEFAULT_PAGE_SIZE ? ui.pageSize : null,
    });
    return currentRouteTarget(current, query);
  });
}

function syncFromRoute(force = false): void {
  if (route.name !== "library") return;
  const state = parseLibraryRouteState(route.query, PAGE_SIZE_OPTIONS);
  const pageSizeChanged = state.pageSize !== null && state.pageSize !== ui.pageSize;
  if (pageSizeChanged) ui.setPageSize(state.pageSize!);
  if (force || pageSizeChanged || !sameAsRoute(state)) library.applyRouteState(state);
  hydrated = true;
  writeRoute();
}

watch(() => route.fullPath, () => {
  if (route.name !== "library" || writer.isWriting()) return;
  syncFromRoute();
});
watch(
  () => [library.query, library.collectionId, library.tagId, library.sort, library.page, ui.pageSize],
  () => writeRoute(),
);
watch(() => library.visibleItems, (items) => {
  if (selectedPaperId.value && !items.some((item) => item.id === selectedPaperId.value)) {
    selectedPaperId.value = null;
  }
  if (rowMenu.value && !items.some((item) => item.id === rowMenu.value?.paperId)) {
    closeRowMenu();
  }
});

function onDocumentPointerDown(event: PointerEvent): void {
  if (!openCollectionMenuId.value) return;
  const element = event.target instanceof Element ? event.target : null;
  if (!element?.closest(".library-sidebar-more-btn, .library-collection-menu")) {
    openCollectionMenuId.value = null;
  }
}

function onDocumentKeydown(event: KeyboardEvent): void {
  if (event.key !== "Escape") return;
  if (openCollectionMenuId.value) openCollectionMenuId.value = null;
  if (rowMenu.value) closeRowMenu();
}

onMounted(() => {
  syncFromRoute(true);
  document.addEventListener("pointerdown", onDocumentPointerDown);
  document.addEventListener("keydown", onDocumentKeydown);
});
onBeforeUnmount(() => {
  closeRowMenu();
  document.removeEventListener("pointerdown", onDocumentPointerDown);
  document.removeEventListener("keydown", onDocumentKeydown);
});

const heading = computed(() => {
  if (library.activeCollection) return library.activeCollection.name;
  if (library.activeTag) return `#${library.activeTag.name}`;
  return t("library.title");
});
const statsLine = computed(() => {
  const parts = [t("library.totalCount", { total: library.allCount })];
  if (library.collectionId || library.tagId || library.query.trim()) {
    parts.push(t("library.resultCount", { shown: library.total, total: library.allCount }));
  }
  return parts.join(" · ");
});
function onSearchInput(event: Event): void {
  library.setQuery((event.target as HTMLInputElement).value);
}

function selectPaper(paper: LibraryPaperItem): void {
  selectedPaperId.value = paper.id;
}

function onRowClick(paper: LibraryPaperItem): void {
  const now = performance.now();
  if (lastRowClick && lastRowClick.paperId === paper.id && now - lastRowClick.at < 380) {
    lastRowClick = null;
    openFirstAttachment(paper);
    return;
  }
  lastRowClick = { paperId: paper.id, at: now };
  selectPaper(paper);
}

function closeRowMenu(): void {
  if (!rowMenu.value) return;
  rowMenu.value = null;
  rowMenuTagDraft.value = "";
}

function openRowMenu(paper: LibraryPaperItem, event: MouseEvent): void {
  selectPaper(paper);
  openCollectionMenuId.value = null;
  rowMenu.value = { paperId: paper.id, x: event.clientX, y: event.clientY, mode: "menu" };
  rowMenuTagDraft.value = "";
}

function switchRowMenuToTags(): void {
  if (!rowMenu.value) return;
  rowMenu.value = { ...rowMenu.value, mode: "tags" };
  rowMenuTagDraft.value = "";
  void nextTick(() => {
    rowMenuTagInputRef.value?.focus();
  });
}

function submitRowMenuTags(): void {
  const paper = rowMenuPaper.value;
  if (!paper) {
    closeRowMenu();
    return;
  }
  const names = rowMenuTagDraft.value
    .split(/[,，;；、\n]+/)
    .map((name) => name.trim())
    .filter(Boolean);
  closeRowMenu();
  if (names.length) void addTags(paper, names);
}

function openRowMenuPdf(): void {
  const paper = rowMenuPaper.value;
  closeRowMenu();
  if (paper) openFirstAttachment(paper);
}

function addRowMenuCollection(paper: LibraryPaperItem, collectionId: string): void {
  closeRowMenu();
  void addCollection(paper, collectionId);
}

function addRowMenuPdf(paper: LibraryPaperItem): void {
  closeRowMenu();
  void addPdfToPaper(paper);
}

function selectAll(): void {
  if (library.collectionId) library.setCollection(null);
  if (library.tagId) library.setTag(null);
}

function selectCollection(collection: LibraryCollection): void {
  if (library.collectionId === collection.id) library.setCollection(null);
  else library.setCollection(collection.id);
}

function selectTag(tag: LibraryTag): void {
  if (library.tagId === tag.id) library.setTag(null);
  else library.setTag(tag.id);
}

function toggleNewCollection(): void {
  newCollectionOpen.value = !newCollectionOpen.value;
  newCollectionName.value = "";
  if (newCollectionOpen.value) {
    void nextTick(() => sidebarRef.value?.querySelector<HTMLInputElement>(".library-new-collection-input")?.focus());
  }
}

async function runAction(action: () => Promise<unknown>, errorKey: string): Promise<boolean> {
  try {
    await action();
    return true;
  } catch (error) {
    ui.showToast(t(errorKey, { error: errorMessage(error) }), true);
    return false;
  }
}

async function fetchAction<T>(action: () => Promise<T>, errorKey: string): Promise<T | null> {
  try {
    return await action();
  } catch (error) {
    ui.showToast(t(errorKey, { error: errorMessage(error) }), true);
    return null;
  }
}

async function submitNewCollection(): Promise<void> {
  const name = newCollectionName.value.trim();
  if (!name || creatingCollection.value) return;
  creatingCollection.value = true;
  const created = await fetchAction(() => library.createCollection(name), "library.collectionSaveFailed");
  creatingCollection.value = false;
  if (!created) return;
  newCollectionOpen.value = false;
  newCollectionName.value = "";
  ui.showToast(t("library.collectionCreated", { name: created.name }));
}

function startRename(collection: LibraryCollection): void {
  openCollectionMenuId.value = null;
  editingCollectionId.value = collection.id;
  editingCollectionName.value = collection.name;
  void nextTick(() => sidebarRef.value?.querySelector<HTMLInputElement>(".library-edit-collection-input")?.focus());
}

function cancelRename(): void {
  editingCollectionId.value = null;
  editingCollectionName.value = "";
}

async function submitRename(): Promise<void> {
  const id = editingCollectionId.value;
  const name = editingCollectionName.value.trim();
  if (!id || !name || savingCollection.value) return;
  savingCollection.value = true;
  const ok = await runAction(() => library.renameCollection(id, name), "library.collectionSaveFailed");
  savingCollection.value = false;
  if (!ok) return;
  cancelRename();
  ui.showToast(t("library.collectionRenamed"));
}

async function removeCollection(collection: LibraryCollection): Promise<void> {
  openCollectionMenuId.value = null;
  const confirmed = await confirmDialog.ask({
    message: t("library.confirmDeleteCollection", { name: collection.name }),
    danger: true,
  });
  if (!confirmed) return;
  if (await runAction(() => library.deleteCollection(collection.id), "library.collectionSaveFailed")) {
    ui.showToast(t("library.collectionDeleted"));
  }
}

async function removeTag(tag: LibraryTag): Promise<void> {
  const confirmed = await confirmDialog.ask({
    message: t("library.confirmDeleteTag", { name: tag.name }),
    danger: true,
  });
  if (!confirmed) return;
  if (await runAction(() => library.deleteTag(tag.id), "library.tagDeleteFailed")) {
    ui.showToast(t("library.tagDeleted"));
  }
}

async function submitDoi(): Promise<void> {
  const doi = doiInput.value.trim();
  if (!doi) {
    ui.showToast(t("library.doiRequired"), true);
    return;
  }
  if (library.addingDoi) return;
  const result = await fetchAction(() => library.addByDoi(doi), "library.doiAddFailed");
  if (!result) return;
  doiInput.value = "";
  if (result.downloadError) {
    ui.showToast(t("library.doiAddedNoPdf", { error: result.downloadError }), true);
  } else if (result.attachment) {
    ui.showToast(t("library.doiAddedDownloaded"));
  } else {
    ui.showToast(t("library.doiAddedExisting"));
  }
}

function openAttachment(paper: LibraryPaperItem, attachment: LibraryAttachment): void {
  ui.setPdfAttachment(paper.id, attachment.id);
  ui.openPdfViewer(paper.id);
}

function openFirstAttachment(paper: LibraryPaperItem): void {
  const attachment = paper.attachments?.[0];
  if (!attachment) return;
  openAttachment(paper, attachment);
}

async function deleteAttachment(paper: LibraryPaperItem, attachment: LibraryAttachment): Promise<void> {
  if (deletingIds.has(attachment.id)) return;
  const confirmed = await confirmDialog.ask({
    message: t("library.attachmentDeleteConfirm", { name: attachment.displayName }),
    danger: true,
  });
  if (!confirmed) return;
  deletingIds.add(attachment.id);
  if (ui.pdfViewerId === paper.id && ui.pdfAttachmentFor(paper.id) === attachment.id) {
    ui.closePdfTab(paper.id);
  }
  const ok = await runAction(() => library.deleteAttachment(attachment.id), "library.attachmentDeleteFailed");
  deletingIds.delete(attachment.id);
  if (ok) ui.showToast(t("library.attachmentDeleted"));
}

async function createCollectionForPaper(paper: LibraryPaperItem, name: string): Promise<void> {
  const created = await fetchAction(() => library.createCollection(name), "library.collectionSaveFailed");
  if (!created) return;
  const latest = content.paperById(paper.id) as LibraryPaperItem | null;
  const current = latest?.collectionIds || paper.collectionIds || [];
  if (!current.includes(created.id)) {
    const ok = await runAction(
      () => library.setPaperCollections(paper.id, [...current, created.id]),
      "library.collectionSaveFailed",
    );
    if (!ok) return;
  }
  ui.showToast(t("library.collectionCreatedAndAdded", { name: created.name }));
}

async function addCollection(paper: LibraryPaperItem, collectionId: string): Promise<void> {
  const current = paper.collectionIds || [];
  if (current.includes(collectionId)) return;
  if (await runAction(
    () => library.setPaperCollections(paper.id, [...current, collectionId]),
    "library.relationSaveFailed",
  )) {
    ui.showToast(t("library.collectionAdded"));
  }
}

async function removeCollectionFromPaper(paper: LibraryPaperItem, collectionId: string): Promise<void> {
  const next = (paper.collectionIds || []).filter((id) => id !== collectionId);
  if (await runAction(() => library.setPaperCollections(paper.id, next), "library.relationSaveFailed")) {
    ui.showToast(t("library.collectionRemoved"));
  }
}

async function addTags(paper: LibraryPaperItem, names: string[]): Promise<void> {
  const currentNames = (paper.userTags || []).map((tag) => tag.name);
  const seen = new Set(currentNames.map((name) => name.toLowerCase()));
  const nextNames = [...currentNames];
  for (const raw of names) {
    const name = raw.trim();
    if (!name || seen.has(name.toLowerCase())) continue;
    seen.add(name.toLowerCase());
    nextNames.push(name);
  }
  if (nextNames.length === currentNames.length) return;
  if (await runAction(() => library.setPaperTags(paper.id, nextNames), "library.tagUpdateFailed")) {
    ui.showToast(t("library.tagAdded"));
  }
}

async function removeTagFromPaper(paper: LibraryPaperItem, tag: LibraryTag): Promise<void> {
  const next = (paper.userTags || []).filter((item) => item.id !== tag.id).map((item) => item.name);
  await runAction(() => library.setPaperTags(paper.id, next), "library.tagUpdateFailed");
}

function cellText(paper: LibraryPaperItem, key: LibraryColumnKey): string {
  if (key === "authors") return libraryAuthorsText(paper);
  if (key === "journal") return libraryJournalText(paper);
  if (key === "published") return paper.published || "";
  if (key === "added") return libraryAddedDate(paper);
  return "";
}

function displayDoi(paper: LibraryPaperItem): string {
  return libraryDoiText(paper);
}

function doiUrl(paper: LibraryPaperItem): string {
  return libraryDoiUrl(displayDoi(paper));
}

function paperRating(paper: LibraryPaperItem): number | null {
  const rating = content.ratingOf(paper.id);
  return rating && rating > 0 ? rating : null;
}
</script>

<template>
  <section class="tab-view library-view" id="library-view" :aria-label="t('library.aria')">
    <div class="library-layout" :class="{ 'has-details': selectedPaper !== null }">
      <aside ref="sidebarRef" class="library-sidebar" :aria-label="t('library.sidebarLabel')">
        <div class="library-sidebar-head">
          <span class="library-sidebar-title">{{ t("library.title") }}</span>
          <span class="library-sidebar-total">{{ library.allCount }}</span>
        </div>
        <button
          type="button"
          class="library-sidebar-item library-all-item"
          :class="{ 'is-active': !library.collectionId && !library.tagId }"
          @click="selectAll"
        >
          <AppIcon name="library" />
          <span class="library-sidebar-item-label">{{ t("library.allPapers") }}</span>
          <span class="library-sidebar-item-count">{{ library.allCount }}</span>
        </button>

        <section class="library-sidebar-section">
          <div class="library-sidebar-section-head">
            <span>{{ t("library.collections") }}</span>
            <IconButton
              icon="plus"
              :tooltip="t('library.newCollection')"
              :label="t('library.newCollection')"
              @click="toggleNewCollection"
            />
          </div>
          <form
            v-if="newCollectionOpen"
            class="library-inline-form library-new-collection-form"
            @submit.prevent="submitNewCollection"
          >
            <input
              v-model="newCollectionName"
              class="library-new-collection-input"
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
              :disabled="creatingCollection || !newCollectionName.trim()"
              :label="t('common.confirm')"
            />
            <IconButton
              icon="x"
              :label="t('common.cancel')"
              @click="toggleNewCollection"
            />
          </form>
          <div v-if="library.collections.length" class="library-sidebar-list">
            <div
              v-for="collection in library.collections"
              :key="collection.id"
              class="library-sidebar-row has-menu"
              :class="{
                'is-active': library.collectionId === collection.id,
                'is-menu-open': openCollectionMenuId === collection.id,
              }"
            >
              <form
                v-if="editingCollectionId === collection.id"
                class="library-inline-form library-rename-collection-form"
                @submit.prevent="submitRename"
              >
                <input
                  v-model="editingCollectionName"
                  class="library-edit-collection-input"
                  type="text"
                  maxlength="80"
                  autocomplete="off"
                  :aria-label="t('library.renameCollection')"
                  @keydown.escape.prevent="cancelRename"
                >
                <IconButton
                  type="submit"
                  icon="check"
                  :disabled="savingCollection || !editingCollectionName.trim()"
                  :label="t('common.confirm')"
                />
                <IconButton
                  icon="x"
                  :label="t('common.cancel')"
                  @click="cancelRename"
                />
              </form>
              <template v-else>
                <button
                  type="button"
                  class="library-sidebar-item"
                  :class="{ 'is-active': library.collectionId === collection.id }"
                  :aria-current="library.collectionId === collection.id ? 'true' : undefined"
                  @click="selectCollection(collection)"
                >
                  <AppIcon name="folder" />
                  <span class="library-sidebar-item-label">{{ collection.name }}</span>
                  <span class="library-sidebar-item-count">{{ collection.paperCount }}</span>
                </button>
                <IconButton
                  icon="more-horizontal"
                  class="library-sidebar-more-btn"
                  :tooltip="t('library.collectionActions')"
                  :label="t('library.collectionActions')"
                  aria-haspopup="menu"
                  :aria-expanded="openCollectionMenuId === collection.id ? 'true' : 'false'"
                  @click.stop="openCollectionMenuId = openCollectionMenuId === collection.id ? null : collection.id"
                />
                <div
                  v-if="openCollectionMenuId === collection.id"
                  class="library-collection-menu"
                  role="menu"
                  :aria-label="t('library.collectionActions')"
                  @click.stop
                >
                  <button
                    type="button"
                    class="library-collection-menu-item"
                    role="menuitem"
                    @click="startRename(collection)"
                  >
                    <AppIcon name="pencil" />
                    <span>{{ t("library.renameCollection") }}</span>
                  </button>
                  <button
                    type="button"
                    class="library-collection-menu-item is-danger"
                    role="menuitem"
                    @click="removeCollection(collection)"
                  >
                    <AppIcon name="trash-2" />
                    <span>{{ t("library.deleteCollection") }}</span>
                  </button>
                </div>
              </template>
            </div>
          </div>
          <p v-else-if="!newCollectionOpen" class="library-sidebar-empty">{{ t("library.noCollections") }}</p>
        </section>

        <section class="library-sidebar-section">
          <div class="library-sidebar-section-head">
            <span>{{ t("library.tags") }}</span>
          </div>
          <div v-if="library.tags.length" class="library-sidebar-list">
            <div
              v-for="tag in library.tags"
              :key="tag.id"
              class="library-sidebar-row library-tag-row"
              :class="{ 'is-active': library.tagId === tag.id }"
            >
              <button
                type="button"
                class="library-sidebar-item"
                :class="{ 'is-active': library.tagId === tag.id }"
                :aria-current="library.tagId === tag.id ? 'true' : undefined"
                @click="selectTag(tag)"
              >
                <span class="library-tag-hash" aria-hidden="true">#</span>
                <span class="library-sidebar-item-label">{{ tag.name }}</span>
                <span class="library-sidebar-item-count">{{ tag.paperCount }}</span>
              </button>
              <div class="library-sidebar-row-actions">
                <IconButton
                  icon="trash-2"
                  :tooltip="t('library.deleteTag')"
                  :label="t('library.deleteTag')"
                  @click="removeTag(tag)"
                />
              </div>
            </div>
          </div>
          <p v-else class="library-sidebar-empty">{{ t("library.noTags") }}</p>
        </section>
      </aside>

      <div class="library-main">
        <header class="library-main-head">
          <div class="library-heading-block">
            <h2 class="section-title" id="library-title">{{ heading }}</h2>
            <p class="library-stats" role="status" aria-live="polite">{{ statsLine }}</p>
          </div>
          <div class="library-head-actions">
            <button
              type="button"
              class="primary-btn"
              id="library-add-pdf-btn"
              :disabled="library.importing"
              @click="addPdfToLibrary"
            >
              <AppIcon
                :name="library.importingFor === 'new' ? 'loader-circle' : 'upload'"
                :spinning="library.importingFor === 'new'"
              />
              {{ library.importingFor === "new" ? t("library.addingPdf") : t("library.addPdf") }}
            </button>
            <form class="library-doi-form" @submit.prevent="submitDoi">
              <label class="sr-only" for="library-doi-input">{{ t("library.doiInputLabel") }}</label>
              <input
                id="library-doi-input"
                v-model="doiInput"
                class="library-doi-input"
                type="text"
                autocomplete="off"
                spellcheck="false"
                maxlength="300"
                :placeholder="t('library.doiPlaceholder')"
                :aria-label="t('library.doiAria')"
                :disabled="library.addingDoi"
              >
              <button
                type="submit"
                class="library-doi-submit"
                :disabled="library.addingDoi || !doiInput.trim()"
              >
                <AppIcon v-if="library.addingDoi" name="loader-circle" spinning />
                {{ library.addingDoi ? t("library.doiAdding") : t("library.doiAdd") }}
              </button>
            </form>
            <IconButton
              class="library-refresh-btn"
              :disabled="library.loading"
              :tooltip="t('library.refresh')"
              :label="t('library.refreshAria')"
              @click="library.refresh()"
            >
              <AppIcon name="refresh-cw" :spinning="library.loading" />
            </IconButton>
          </div>
        </header>

        <div class="library-toolbar">
          <div class="library-search-wrap">
            <AppIcon name="search" class="library-search-icon" />
            <label class="sr-only" for="library-search-input">{{ t("library.searchAria") }}</label>
            <input
              id="library-search-input"
              type="search"
              autocomplete="off"
              spellcheck="false"
              :placeholder="t('library.searchPlaceholder')"
              :aria-label="t('library.searchAria')"
              aria-controls="library-list"
              :value="library.query"
              @input="onSearchInput"
            >
          </div>
          <div ref="columnsWrapRef" class="library-columns">
            <button
              ref="columnsButtonRef"
              type="button"
              class="library-tool-btn"
              :class="{ 'is-active': columnsMenuOpen }"
              aria-haspopup="menu"
              :aria-expanded="columnsMenuOpen"
              :aria-label="t('library.columnsMenuAria')"
              @click="toggleColumnsMenu"
            >
              <AppIcon name="columns" />
              <span>{{ t("library.columns") }}</span>
            </button>
            <div
              v-if="columnsMenuOpen"
              class="library-columns-menu"
              role="menu"
              :aria-label="t('library.columnsMenuAria')"
            >
              <p class="library-columns-menu-title">{{ t("library.columnsMenuTitle") }}</p>
              <label
                v-for="column in LIBRARY_COLUMNS"
                :key="column.key"
                class="library-columns-option"
                role="menuitemcheckbox"
                :aria-checked="visibleColumnSet.has(column.key)"
              >
                <input
                  type="checkbox"
                  :checked="visibleColumnSet.has(column.key)"
                  @change="toggleColumn(column.key)"
                >
                <span>{{ t(column.labelKey) }}</span>
              </label>
              <div class="library-columns-menu-foot">
                <button type="button" class="text-btn" @click="resetColumns">{{ t("library.columnsReset") }}</button>
              </div>
            </div>
          </div>
        </div>

        <div v-if="dropQueue" class="library-drop-progress" role="status" aria-live="polite">
          <AppIcon name="loader-circle" class="is-spinning" />
          <span>{{ t("library.droppingProgress", { current: dropQueue.current, total: dropQueue.total }) }}</span>
        </div>

        <div
          v-if="activeFilters.length"
          class="library-active-filters"
          role="status"
          aria-live="polite"
        >
          <span v-for="filter in activeFilters" :key="filter.key" class="filter-chip-group">
            <strong class="keyword-filter-chip">{{ filter.label }}</strong>
            <button type="button" class="text-btn keyword-filter-clear" @click="filter.clear">{{ t("common.clear") }}</button>
          </span>
          <span class="keyword-filter-count">{{ t("library.resultCount", { shown: library.total, total: library.allCount }) }}</span>
        </div>

        <p v-if="library.error" class="settings-status settings-error" role="alert">
          {{ t("library.loadFailed", { error: library.error }) }}
        </p>

        <div class="library-table-shell">
          <div v-if="library.visibleItems.length" id="library-list" ref="tableScrollRef" class="library-table-scroll">
            <table
              ref="tableRef"
              class="library-table is-fixed-columns"
              :style="{ width: `${effectiveTableWidth}px` }"
              :aria-label="t('library.aria')"
            >
              <colgroup>
                <col
                  v-for="column in headerColumns"
                  :key="column.key"
                  :class="`library-col-${column.key}`"
                  :style="{ width: `${effectiveWidths[column.key]}px` }"
                >
              </colgroup>
              <thead>
                <tr>
                  <th
                    v-for="column in headerColumns"
                    :key="column.key"
                    scope="col"
                    class="library-th"
                    :class="[`library-th-${column.key}`, { 'is-resizing': resizingColumn === column.key }]"
                    :data-column="column.key"
                    :aria-sort="column.sortField ? ariaSort(column.sortField) : undefined"
                  >
                    <button
                      v-if="column.sortField"
                      type="button"
                      class="library-sort-btn"
                      :aria-label="t('library.sortBy', { column: t(column.labelKey) })"
                      @click="toggleSort(column.sortField)"
                    >
                      <span>{{ t(column.labelKey) }}</span>
                      <span
                        class="library-sort-arrow"
                        :class="{ 'is-active': sortState.field === column.sortField }"
                        aria-hidden="true"
                      >
                        <AppIcon :name="sortIcon(column.sortField)" />
                      </span>
                    </button>
                    <span v-else class="library-th-label">{{ t(column.labelKey) }}</span>
                    <span
                      class="library-col-resizer"
                      role="separator"
                      aria-orientation="vertical"
                      :aria-label="t('library.resizeColumn', { column: t(column.labelKey) })"
                      :title="t('library.resizeColumnHint')"
                      @pointerdown="startColumnResize(column.key, $event)"
                      @dblclick="autoFitColumn(column.key, $event)"
                      @click.stop
                    ></span>
                  </th>
                </tr>
              </thead>
              <tbody>
                <tr
                  v-for="paper in library.visibleItems"
                  :key="paper.id"
                  class="library-row"
                  :class="{ 'is-selected': selectedPaperId === paper.id }"
                  :data-paper-id="paper.id"
                  tabindex="0"
                  @click="onRowClick(paper)"
                  @contextmenu.prevent="openRowMenu(paper, $event)"
                  @keydown.enter.prevent="selectPaper(paper)"
                  @keydown.space.prevent="selectPaper(paper)"
                >
                  <td class="library-td library-td-title" data-column="title">
                    <span class="library-row-title">{{ paper.title }}</span>
                  </td>
                  <td
                    v-for="column in visibleColumnDefs"
                    :key="column.key"
                    class="library-td"
                    :class="`library-td-${column.key}`"
                    :data-column="column.key"
                  >
                    <template v-if="column.key === 'doi'">
                      <a
                        v-if="displayDoi(paper)"
                        class="library-row-doi"
                        :href="doiUrl(paper)"
                        target="_blank"
                        rel="noopener"
                        @click.stop
                      >{{ displayDoi(paper) }}</a>
                      <span v-else class="library-cell-empty">—</span>
                    </template>
                    <template v-else-if="column.key === 'tags'">
                      <template v-if="paper.userTags?.length">
                        <span
                          v-for="tag in paper.userTags.slice(0, 2)"
                          :key="tag.id"
                          class="library-row-tag"
                        >#{{ tag.name }}</span>
                        <span v-if="paper.userTags.length > 2" class="library-row-more">+{{ paper.userTags.length - 2 }}</span>
                      </template>
                      <span v-else class="library-cell-empty">—</span>
                    </template>
                    <template v-else-if="column.key === 'attachments'">
                      <button
                        v-if="paper.attachments?.length"
                        type="button"
                        class="library-row-pdf-btn"
                        :aria-label="t('library.openPdfCount', { count: paper.attachments.length })"
                        @click.stop="openFirstAttachment(paper)"
                        @dblclick.stop
                      >
                        <AppIcon name="file-pdf" />
                        <span>{{ paper.attachments.length }}</span>
                      </button>
                      <span v-else class="library-cell-empty">—</span>
                    </template>
                    <template v-else-if="column.key === 'rating'">
                      <span v-if="paperRating(paper)" class="library-row-rating">
                        <FlowerIcon class="rate-flower is-filled library-row-flower" />
                        <span>{{ paperRating(paper) }}</span>
                      </span>
                      <span v-else class="library-cell-empty">—</span>
                    </template>
                    <span v-else>{{ cellText(paper, column.key) || "—" }}</span>
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
          <div v-else-if="library.loaded && !library.loading" class="empty-state library-empty" id="library-empty">
            <template v-if="library.allCount === 0">
              <p class="empty-title">{{ t("library.emptyTitle") }}</p>
              <p class="empty-hint">{{ t("library.emptyHint") }}</p>
            </template>
            <template v-else>
              <p class="empty-title">{{ t("library.emptyFiltered") }}</p>
              <button type="button" class="text-btn" @click="library.resetFilters()">{{ t("library.resetFilters") }}</button>
            </template>
          </div>
          <div v-else-if="library.loading && !library.visibleItems.length" class="library-loading" role="status">
            <AppIcon name="loader-circle" class="is-spinning" />
            {{ t("library.loading") }}
          </div>
        </div>

        <PagerBar
          v-if="library.total > 0"
          id="library-pagination"
          class="library-pagination"
          :aria-label="t('library.paginationAria')"
          :page="library.page"
          :total-pages="library.totalPages"
          :total="library.total"
          :has-prev="library.hasPrev"
          :has-next="library.hasNext"
          show-page-size
          page-size-id="library-page-size"
          @prev="library.setPage(library.page - 1)"
          @next="library.setPage(library.page + 1)"
          @update:page-size="library.setPageSize"
        />
      </div>

      <LibraryDetailsPanel
        v-if="selectedPaper"
        :key="selectedPaper.id"
        :paper="selectedPaper"
        :collections="library.collections"
        :deleting-ids="deletingIds"
        :adding-pdf="library.importingFor === selectedPaper.id"
        @close="selectedPaperId = null"
        @open-attachment="openAttachment"
        @delete-attachment="deleteAttachment"
        @add-pdf="addPdfToPaper"
        @create-collection="createCollectionForPaper"
        @add-collection="addCollection"
        @remove-collection="removeCollectionFromPaper"
        @add-tags="addTags"
        @remove-tag="removeTagFromPaper"
      />
    </div>

    <ContextMenu
      :open="rowMenu !== null && rowMenuPaper !== null"
      :x="rowMenu?.x ?? 0"
      :y="rowMenu?.y ?? 0"
      :width="216"
      :aria-label="t('library.contextMenuAria')"
      @close="closeRowMenu"
    >
      <template v-if="rowMenu && rowMenuPaper">
      <template v-if="rowMenu.mode === 'menu'">
        <button
          v-if="rowMenuPaper.attachments?.length"
          type="button"
          class="library-row-menu-item"
          role="menuitem"
          @click="openRowMenuPdf"
        >
          <AppIcon name="file-pdf" class="library-pdf-icon" />
          <span>{{ t("library.contextOpenPdf") }}</span>
        </button>
        <div v-if="rowMenuPaper.attachments?.length" class="library-row-menu-separator"></div>
        <p class="library-row-menu-label">{{ t("library.contextAddToCollection") }}</p>
        <div v-if="library.collections.length" class="library-row-menu-list">
          <button
            v-for="collection in library.collections"
            :key="collection.id"
            type="button"
            class="library-row-menu-item"
            role="menuitem"
            :class="{ 'is-checked': rowMenuPaper.collectionIds?.includes(collection.id) }"
            @click="addRowMenuCollection(rowMenuPaper, collection.id)"
          >
            <AppIcon name="folder" />
            <span class="library-row-menu-text">{{ collection.name }}</span>
            <AppIcon
              v-if="rowMenuPaper.collectionIds?.includes(collection.id)"
              name="check"
              class="library-row-menu-check"
            />
          </button>
        </div>
        <p v-else class="library-row-menu-empty">{{ t("library.noCollections") }}</p>
        <div class="library-row-menu-separator"></div>
        <button
          type="button"
          class="library-row-menu-item"
          role="menuitem"
          @click="switchRowMenuToTags"
        >
          <AppIcon name="tag" />
          <span>{{ t("library.contextAddTags") }}</span>
        </button>
        <button
          type="button"
          class="library-row-menu-item"
          role="menuitem"
          @click="addRowMenuPdf(rowMenuPaper)"
        >
          <AppIcon name="paperclip" />
          <span>{{ t("library.contextAddPdf") }}</span>
        </button>
      </template>
      <form v-else class="library-row-menu-tag-form" @submit.prevent="submitRowMenuTags">
        <label class="library-row-menu-label" for="library-row-menu-tag-input">
          {{ t("library.contextAddTags") }}
        </label>
        <div class="library-row-menu-tag-row">
          <AppIcon name="tag" />
          <input
            id="library-row-menu-tag-input"
            ref="rowMenuTagInputRef"
            v-model="rowMenuTagDraft"
            type="text"
            maxlength="256"
            autocomplete="off"
            spellcheck="false"
            :placeholder="t('library.contextTagPlaceholder')"
            :aria-label="t('library.contextTagPlaceholder')"
            @keydown.escape.prevent="closeRowMenu"
          >
        </div>
      </form>
      </template>
    </ContextMenu>

    <LibraryDuplicateDialog
      v-if="duplicatePrompt"
      :open="true"
      :metadata="duplicatePrompt.metadata"
      :candidates="duplicatePrompt.candidates"
      :busy="duplicateBusy"
      @close="cancelDuplicateDecision"
      @confirm="confirmDuplicateDecision"
      @jump="jumpFromDuplicate"
    />

    <div v-if="dragActive" class="library-drop-overlay" aria-hidden="true">
      <div class="library-drop-card">
        <AppIcon name="upload" />
        <strong>{{ t("library.dropTitle") }}</strong>
        <span>{{ t("library.dropHint") }}</span>
      </div>
    </div>
  </section>
</template>
