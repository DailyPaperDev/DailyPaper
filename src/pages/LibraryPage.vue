<script setup lang="ts">
import { computed, nextTick, onMounted, reactive, ref, watch } from "vue";
import { useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import { errorMessage, iconSvg } from "../domain";
import { applyQueryPatch, currentRouteTarget, useRouteWriter } from "../composables/useUrlQuery";
import { parseLibraryRouteState, type LibraryRouteState } from "../domain/urlState";
import { pickPdfFile } from "../services/system";
import { useLibraryStore } from "../stores/library";
import { DEFAULT_PAGE_SIZE, PAGE_SIZE_OPTIONS, useUiStore } from "../stores/ui";
import type {
  LibraryAttachment,
  LibraryCollection,
  LibraryPaperItem,
  LibrarySort,
  LibraryTag,
} from "../types/api";
import LibraryCard from "../components/library/LibraryCard.vue";
import AppSelect from "../components/ui/AppSelect.vue";

const { t } = useI18n();
const route = useRoute();
const writer = useRouteWriter();
const ui = useUiStore();
const library = useLibraryStore();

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
onMounted(() => syncFromRoute(true));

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
const sortOptions = computed(() => [
  { value: "added", label: t("library.sortAdded") },
  { value: "published", label: t("library.sortPublished") },
  { value: "title", label: t("library.sortTitle") },
  { value: "rating", label: t("library.sortRating") },
]);
const pageSizeOptions = computed(() => PAGE_SIZE_OPTIONS.map((size) => ({
  value: size,
  label: t("pager.pageSizeOptionShort", { size }),
})));

function onSearchInput(event: Event): void {
  library.setQuery((event.target as HTMLInputElement).value);
}

function onSortChange(value: string): void {
  library.setSort(value as LibrarySort);
}

function onPageSizeChange(value: string): void {
  library.setPageSize(Number(value));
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

function resetAll(): void {
  library.resetFilters();
}

function toggleNewCollection(): void {
  newCollectionOpen.value = !newCollectionOpen.value;
  newCollectionName.value = "";
  if (newCollectionOpen.value) {
    void nextTick(() => sidebarRef.value?.querySelector<HTMLInputElement>(".library-new-collection-input")?.focus());
  }
}

async function submitNewCollection(): Promise<void> {
  const name = newCollectionName.value.trim();
  if (!name || creatingCollection.value) return;
  creatingCollection.value = true;
  try {
    const created = await library.createCollection(name);
    newCollectionOpen.value = false;
    newCollectionName.value = "";
    ui.showToast(t("library.collectionCreated", { name: created.name }));
  } catch (error) {
    ui.showToast(t("library.collectionSaveFailed", { error: errorMessage(error) }), true);
  } finally {
    creatingCollection.value = false;
  }
}

function startRename(collection: LibraryCollection): void {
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
  try {
    await library.renameCollection(id, name);
    cancelRename();
    ui.showToast(t("library.collectionRenamed"));
  } catch (error) {
    ui.showToast(t("library.collectionSaveFailed", { error: errorMessage(error) }), true);
  } finally {
    savingCollection.value = false;
  }
}

async function removeCollection(collection: LibraryCollection): Promise<void> {
  if (!window.confirm(t("library.confirmDeleteCollection", { name: collection.name }))) return;
  try {
    await library.deleteCollection(collection.id);
    ui.showToast(t("library.collectionDeleted"));
  } catch (error) {
    ui.showToast(t("library.collectionSaveFailed", { error: errorMessage(error) }), true);
  }
}

async function removeTag(tag: LibraryTag): Promise<void> {
  if (!window.confirm(t("library.confirmDeleteTag", { name: tag.name }))) return;
  try {
    await library.deleteTag(tag.id);
    ui.showToast(t("library.tagDeleted"));
  } catch (error) {
    ui.showToast(t("library.tagDeleteFailed", { error: errorMessage(error) }), true);
  }
}

async function addPdfToLibrary(): Promise<void> {
  if (library.importing) return;
  try {
    const path = await pickPdfFile(t("library.addPdfTitle"));
    if (!path) return;
    const result = await library.importPdf(path);
    ui.showToast(t(result.metadataMatched
      ? "library.pdfImportedMatched"
      : "library.pdfImportedExtracted"));
  } catch (error) {
    ui.showToast(t("library.pdfImportFailed", { error: errorMessage(error) }), true);
  }
}

async function addPdfToPaper(paper: LibraryPaperItem): Promise<void> {
  if (library.importing) return;
  try {
    const path = await pickPdfFile(t("library.addPdfToPaperTitle", { title: paper.title }));
    if (!path) return;
    await library.importPdf(path, paper.id);
    ui.showToast(t("library.pdfAddedToPaper", { title: paper.title }));
  } catch (error) {
    ui.showToast(t("library.pdfImportFailed", { error: errorMessage(error) }), true);
  }
}

async function submitDoi(): Promise<void> {
  const doi = doiInput.value.trim();
  if (!doi) {
    ui.showToast(t("library.doiRequired"), true);
    return;
  }
  if (library.addingDoi) return;
  try {
    const result = await library.addByDoi(doi);
    doiInput.value = "";
    if (result.downloadError) {
      ui.showToast(t("library.doiAddedNoPdf", { error: result.downloadError }), true);
    } else if (result.attachment) {
      ui.showToast(t("library.doiAddedDownloaded"));
    } else {
      ui.showToast(t("library.doiAddedExisting"));
    }
  } catch (error) {
    ui.showToast(t("library.doiAddFailed", { error: errorMessage(error) }), true);
  }
}

function openAttachment(paper: LibraryPaperItem, attachment: LibraryAttachment): void {
  ui.setPdfAttachment(paper.id, attachment.id);
  ui.openPdfViewer(paper.id);
}

async function deleteAttachment(paper: LibraryPaperItem, attachment: LibraryAttachment): Promise<void> {
  if (deletingIds.has(attachment.id)) return;
  if (!window.confirm(t("library.attachmentDeleteConfirm", { name: attachment.displayName }))) return;
  deletingIds.add(attachment.id);
  try {
    if (ui.pdfViewerId === paper.id && ui.pdfAttachmentFor(paper.id) === attachment.id) {
      ui.closePdfTab(paper.id);
    }
    await library.deleteAttachment(attachment.id);
    ui.showToast(t("library.attachmentDeleted"));
  } catch (error) {
    ui.showToast(t("library.attachmentDeleteFailed", { error: errorMessage(error) }), true);
  } finally {
    deletingIds.delete(attachment.id);
  }
}

async function addCollection(paper: LibraryPaperItem, collectionId: string): Promise<void> {
  const current = paper.collectionIds || [];
  if (current.includes(collectionId)) return;
  try {
    await library.setPaperCollections(paper.id, [...current, collectionId]);
    ui.showToast(t("library.collectionAdded"));
  } catch (error) {
    ui.showToast(t("library.relationSaveFailed", { error: errorMessage(error) }), true);
  }
}

async function removeCollectionFromPaper(paper: LibraryPaperItem, collectionId: string): Promise<void> {
  const next = (paper.collectionIds || []).filter((id) => id !== collectionId);
  try {
    await library.setPaperCollections(paper.id, next);
    ui.showToast(t("library.collectionRemoved"));
  } catch (error) {
    ui.showToast(t("library.relationSaveFailed", { error: errorMessage(error) }), true);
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
  try {
    await library.setPaperTags(paper.id, nextNames);
    ui.showToast(t("library.tagAdded"));
  } catch (error) {
    ui.showToast(t("library.tagUpdateFailed", { error: errorMessage(error) }), true);
  }
}

async function removeTagFromPaper(paper: LibraryPaperItem, tag: LibraryTag): Promise<void> {
  const next = (paper.userTags || [])
    .filter((item) => item.id !== tag.id)
    .map((item) => item.name);
  try {
    await library.setPaperTags(paper.id, next);
  } catch (error) {
    ui.showToast(t("library.tagUpdateFailed", { error: errorMessage(error) }), true);
  }
}
</script>

<template>
  <section class="tab-view library-view" id="library-view" :aria-label="t('library.aria')">
    <div class="library-layout">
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
          <span class="icon-svg" aria-hidden="true" v-html="iconSvg('library')"></span>
          <span class="library-sidebar-item-label">{{ t("library.allPapers") }}</span>
          <span class="library-sidebar-item-count">{{ library.allCount }}</span>
        </button>

        <section class="library-sidebar-section">
          <div class="library-sidebar-section-head">
            <span>{{ t("library.collections") }}</span>
            <button
              type="button"
              class="icon-btn library-sidebar-icon-btn"
              :data-tooltip="t('library.newCollection')"
              :aria-label="t('library.newCollection')"
              @click="toggleNewCollection"
            >
              <span class="icon-svg" aria-hidden="true" v-html="iconSvg('plus')"></span>
            </button>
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
            <button
              type="submit"
              class="icon-btn"
              :disabled="creatingCollection || !newCollectionName.trim()"
              :aria-label="t('common.retry')"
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
          <div v-if="library.collections.length" class="library-sidebar-list">
            <div
              v-for="collection in library.collections"
              :key="collection.id"
              class="library-sidebar-row"
              :class="{ 'is-active': library.collectionId === collection.id }"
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
                <button
                  type="submit"
                  class="icon-btn"
                  :disabled="savingCollection || !editingCollectionName.trim()"
                  :aria-label="t('common.retry')"
                >
                  <span class="icon-svg" aria-hidden="true" v-html="iconSvg('check')"></span>
                </button>
                <button
                  type="button"
                  class="icon-btn"
                  :aria-label="t('common.cancel')"
                  @click="cancelRename"
                >
                  <span class="icon-svg" aria-hidden="true" v-html="iconSvg('x')"></span>
                </button>
              </form>
              <template v-else>
                <button
                  type="button"
                  class="library-sidebar-item"
                  :class="{ 'is-active': library.collectionId === collection.id }"
                  :aria-current="library.collectionId === collection.id ? 'true' : undefined"
                  @click="selectCollection(collection)"
                >
                  <span class="icon-svg" aria-hidden="true" v-html="iconSvg('folder')"></span>
                  <span class="library-sidebar-item-label">{{ collection.name }}</span>
                  <span class="library-sidebar-item-count">{{ collection.paperCount }}</span>
                </button>
                <div class="library-sidebar-row-actions">
                  <button
                    type="button"
                    class="icon-btn"
                    :data-tooltip="t('library.renameCollection')"
                    :aria-label="t('library.renameCollection')"
                    @click="startRename(collection)"
                  >
                    <span class="icon-svg" aria-hidden="true" v-html="iconSvg('pencil')"></span>
                  </button>
                  <button
                    type="button"
                    class="icon-btn"
                    :data-tooltip="t('library.deleteCollection')"
                    :aria-label="t('library.deleteCollection')"
                    @click="removeCollection(collection)"
                  >
                    <span class="icon-svg" aria-hidden="true" v-html="iconSvg('trash-2')"></span>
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
                <button
                  type="button"
                  class="icon-btn"
                  :data-tooltip="t('library.deleteTag')"
                  :aria-label="t('library.deleteTag')"
                  @click="removeTag(tag)"
                >
                  <span class="icon-svg" aria-hidden="true" v-html="iconSvg('trash-2')"></span>
                </button>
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
              class="primary-btn library-import-pdf-btn"
              id="library-add-pdf-btn"
              :disabled="library.importing"
              @click="addPdfToLibrary"
            >
              <span
                class="icon-svg"
                :class="{ 'is-spinning': library.importingFor === 'new' }"
                aria-hidden="true"
                v-html="iconSvg(library.importingFor === 'new' ? 'loader-circle' : 'upload')"
              ></span>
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
                <span
                  v-if="library.addingDoi"
                  class="icon-svg is-spinning"
                  aria-hidden="true"
                  v-html="iconSvg('loader-circle')"
                ></span>
                {{ library.addingDoi ? t("library.doiAdding") : t("library.doiAdd") }}
              </button>
            </form>
            <button
              type="button"
              class="icon-btn library-refresh-btn"
              :disabled="library.loading"
              :data-tooltip="t('library.refresh')"
              :aria-label="t('library.refreshAria')"
              @click="library.refresh()"
            >
              <span
                class="icon-svg"
                :class="{ 'is-spinning': library.loading }"
                aria-hidden="true"
                v-html="iconSvg('refresh-cw')"
              ></span>
            </button>
          </div>
        </header>

        <div class="library-toolbar">
          <div class="library-search-wrap">
            <span class="icon-svg library-search-icon" aria-hidden="true" v-html="iconSvg('search')"></span>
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
          <label class="sr-only" for="library-sort-select">{{ t("library.sortLabel") }}</label>
          <AppSelect
            id="library-sort-select"
            class="library-sort-select"
            :model-value="library.sort"
            :options="sortOptions"
            :aria-label="t('library.sortAria')"
            @update:model-value="onSortChange"
          />
        </div>

        <div
          v-if="library.activeCollection || library.activeTag || library.query.trim()"
          class="library-active-filters"
          role="status"
          aria-live="polite"
        >
          <span v-if="library.activeCollection" class="filter-chip-group">
            <strong class="keyword-filter-chip">{{ library.activeCollection.name }}</strong>
            <button type="button" class="text-btn keyword-filter-clear" @click="library.setCollection(null)">{{ t("common.clear") }}</button>
          </span>
          <span v-if="library.activeTag" class="filter-chip-group">
            <strong class="keyword-filter-chip">#{{ library.activeTag.name }}</strong>
            <button type="button" class="text-btn keyword-filter-clear" @click="library.setTag(null)">{{ t("common.clear") }}</button>
          </span>
          <span v-if="library.query.trim()" class="filter-chip-group">
            <strong class="keyword-filter-chip">“{{ library.query }}”</strong>
            <button type="button" class="text-btn keyword-filter-clear" @click="library.setQuery('')">{{ t("common.clear") }}</button>
          </span>
          <span class="keyword-filter-count">{{ t("library.resultCount", { shown: library.total, total: library.allCount }) }}</span>
        </div>

        <p v-if="library.error" class="settings-status settings-error" role="alert">
          {{ t("library.loadFailed", { error: library.error }) }}
        </p>

        <div v-if="library.total > 0" class="pagination-bar" id="library-pagination" :aria-label="t('library.paginationAria')">
          <label class="pagination-size" for="library-page-size">{{ t("pager.perPage") }}</label>
          <AppSelect
            id="library-page-size"
            class="is-page-size is-compact"
            :model-value="ui.pageSize"
            :options="pageSizeOptions"
            :aria-label="t('pager.perPageAria')"
            @update:model-value="onPageSizeChange"
          />
          <span class="pagination-info">{{ t("pager.info", { page: library.page, totalPages: library.totalPages, total: library.total }) }}</span>
          <button
            type="button"
            class="text-btn"
            data-action="prev-page"
            :disabled="!library.hasPrev"
            @click="library.setPage(library.page - 1)"
          >{{ t("pager.prev") }}</button>
          <button
            type="button"
            class="text-btn"
            data-action="next-page"
            :disabled="!library.hasNext"
            @click="library.setPage(library.page + 1)"
          >{{ t("pager.next") }}</button>
        </div>

        <section v-if="library.visibleItems.length" class="library-list" id="library-list" aria-live="polite">
          <LibraryCard
            v-for="paper in library.visibleItems"
            :key="paper.id"
            :paper="paper"
            :collections="library.collections"
            :deleting-ids="deletingIds"
            :adding-pdf="library.importingFor === paper.id"
            @open-attachment="openAttachment"
            @delete-attachment="deleteAttachment"
            @add-pdf="addPdfToPaper"
            @add-collection="addCollection"
            @remove-collection="removeCollectionFromPaper"
            @add-tags="addTags"
            @remove-tag="removeTagFromPaper"
          />
        </section>
        <div v-else-if="library.loaded && !library.loading" class="empty-state library-empty" id="library-empty">
          <template v-if="library.allCount === 0">
            <p class="empty-title">{{ t("library.emptyTitle") }}</p>
            <p class="empty-hint">{{ t("library.emptyHint") }}</p>
          </template>
          <template v-else>
            <p class="empty-title">{{ t("library.emptyFiltered") }}</p>
            <button type="button" class="text-btn" @click="resetAll">{{ t("library.resetFilters") }}</button>
          </template>
        </div>
        <div v-else-if="library.loading && !library.visibleItems.length" class="library-loading" role="status">
          <span class="icon-svg is-spinning" aria-hidden="true" v-html="iconSvg('loader-circle')"></span>
          {{ t("library.loading") }}
        </div>
      </div>
    </div>
  </section>
</template>
