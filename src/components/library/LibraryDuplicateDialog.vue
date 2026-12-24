<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { formatBytes, iconSvg } from "../../domain";
import type {
  LibraryAttachment,
  LibraryDuplicateCandidate,
  LibraryPaperItem,
  LibraryPaperMetadata,
  LibraryPdfImportAction,
  LibraryPdfImportDecision,
} from "../../types/api";

type DuplicateChoice = "replace" | "add" | "new";

const props = withDefaults(defineProps<{
  open: boolean;
  metadata: LibraryPaperMetadata | null;
  candidates: LibraryDuplicateCandidate[];
  busy?: boolean;
}>(), {
  busy: false,
});

const emit = defineEmits<{
  (event: "close"): void;
  (event: "jump", paper: LibraryPaperItem): void;
  (event: "confirm", decision: LibraryPdfImportDecision): void;
}>();

const { t } = useI18n();
const dialogRef = ref<HTMLElement | null>(null);
const selectedId = ref<string | null>(null);
const choice = ref<DuplicateChoice>("add");
const selectedAttachmentId = ref<string | null>(null);

function normalizeDoi(raw: string | null | undefined): string {
  let text = (raw || "").trim().toLowerCase();
  for (const prefix of [
    "https://doi.org/",
    "http://doi.org/",
    "https://dx.doi.org/",
    "http://dx.doi.org/",
    "doi:",
  ]) {
    if (text.startsWith(prefix)) {
      text = text.slice(prefix.length).trim();
      break;
    }
  }
  return text.replace(/[.;,]+$/g, "");
}

const selectedCandidate = computed<LibraryDuplicateCandidate | null>(() => (
  props.candidates.find((candidate) => candidate.paper.id === selectedId.value) || null
));
const attachments = computed<LibraryAttachment[]>(() => (
  selectedCandidate.value?.paper.attachments || []
));
const incomingDoi = computed(() => normalizeDoi(props.metadata?.doi));
const selectedDoi = computed(() => {
  const value = normalizeDoi(selectedCandidate.value?.paper.doi);
  return value.startsWith("local:") ? "" : value;
});
const sameDoi = computed(() => Boolean(
  incomingDoi.value && selectedDoi.value && incomingDoi.value === selectedDoi.value,
));
const canCreateNew = computed(() => !sameDoi.value);
const canConfirm = computed(() => {
  if (props.busy || !selectedCandidate.value) return false;
  if (choice.value === "replace") return Boolean(
    selectedAttachmentId.value
    && attachments.value.some((attachment) => attachment.id === selectedAttachmentId.value),
  );
  if (choice.value === "new") return canCreateNew.value;
  return true;
});
const confirmLabel = computed(() => (
  props.busy
    ? t("library.duplicateBusy")
    : choice.value === "replace"
      ? t("library.duplicateConfirmReplace")
      : t("library.duplicateConfirm")
));

function resetChoiceForCandidate(): void {
  const candidate = selectedCandidate.value;
  if (!candidate) {
    choice.value = "add";
    selectedAttachmentId.value = null;
    return;
  }
  const list = candidate.paper.attachments || [];
  if (list.length > 0) {
    choice.value = "replace";
    selectedAttachmentId.value = list[0]?.id ?? null;
  } else {
    choice.value = "add";
    selectedAttachmentId.value = null;
  }
}

function resetSelection(): void {
  const currentId = selectedId.value;
  const exists = currentId
    && props.candidates.some((candidate) => candidate.paper.id === currentId);
  if (!exists) {
    selectedId.value = props.candidates[0]?.paper.id ?? null;
  }
  resetChoiceForCandidate();
}

watch(
  () => [props.open, props.candidates] as const,
  ([open]) => {
    if (!open) return;
    resetSelection();
    void nextTick(() => dialogRef.value?.focus());
  },
  { immediate: true },
);
watch(selectedId, () => resetChoiceForCandidate());

function selectCandidate(candidate: LibraryDuplicateCandidate): void {
  if (props.busy) return;
  if (selectedId.value !== candidate.paper.id) {
    selectedId.value = candidate.paper.id;
  }
}

function setChoice(next: DuplicateChoice): void {
  if (props.busy) return;
  if (next === "replace" && !attachments.value.length) return;
  if (next === "new" && !canCreateNew.value) return;
  choice.value = next;
  if (next === "replace" && !selectedAttachmentId.value) {
    selectedAttachmentId.value = attachments.value[0]?.id ?? null;
  }
}

function requestClose(): void {
  if (props.busy) return;
  emit("close");
}

function confirm(): void {
  if (!canConfirm.value || !selectedCandidate.value) return;
  const paperId = selectedCandidate.value.paper.id;
  let action: LibraryPdfImportAction;
  let attachmentId: string | null = null;
  if (choice.value === "replace") {
    action = "replaceAttachment";
    attachmentId = selectedAttachmentId.value;
  } else if (choice.value === "new") {
    action = "new";
  } else {
    action = "addToPaper";
  }
  emit("confirm", {
    action,
    paperId: action === "new" ? null : paperId,
    attachmentId,
  });
}

function jumpToPaper(paper: LibraryPaperItem): void {
  if (props.busy) return;
  emit("jump", paper);
}

function matchReasonLabel(reason: string): string {
  if (reason === "doi") return t("library.duplicateMatchDoi");
  if (reason === "title") return t("library.duplicateMatchTitle");
  return t("library.duplicateMatchSimilarTitle");
}

function candidateMeta(candidate: LibraryDuplicateCandidate): string {
  const paper = candidate.paper;
  const authors = (paper.authors || []).slice(0, 4).join(", ");
  const parts: string[] = [];
  if (authors) parts.push(authors);
  if (paper.journal && paper.journal.toLowerCase() !== "library") parts.push(paper.journal);
  if (paper.published) parts.push(paper.published.slice(0, 10));
  const doi = normalizeDoi(paper.doi);
  if (doi && !doi.startsWith("local:")) parts.push(`DOI ${paper.doi}`);
  return parts.join(" · ");
}

function attachmentMeta(attachment: LibraryAttachment): string {
  const size = formatBytes(attachment.sizeBytes || 0);
  if (attachment.pageCount) {
    return t("library.duplicatePageInfo", { pages: attachment.pageCount, size });
  }
  return t("library.duplicateNoPages", { size });
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key === "Escape") {
    event.preventDefault();
    event.stopPropagation();
    requestClose();
    return;
  }
  if (event.key !== "Tab") return;
  const dialog = dialogRef.value;
  if (!dialog) return;
  const focusable = [...dialog.querySelectorAll<HTMLElement>(
    "button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled), a[href], [tabindex]:not([tabindex='-1'])",
  )].filter((element) => element.offsetParent !== null || element === document.activeElement);
  if (!focusable.length) {
    event.preventDefault();
    dialog.focus();
    return;
  }
  const first = focusable[0];
  const last = focusable[focusable.length - 1];
  const active = document.activeElement as HTMLElement | null;
  if (event.shiftKey && (active === first || !dialog.contains(active))) {
    event.preventDefault();
    last?.focus();
  } else if (!event.shiftKey && (active === last || !dialog.contains(active))) {
    event.preventDefault();
    first?.focus();
  }
}

onMounted(() => {
  document.addEventListener("keydown", onKeydown);
  void nextTick(() => dialogRef.value?.focus());
});
onBeforeUnmount(() => {
  document.removeEventListener("keydown", onKeydown);
});
</script>

<template>
  <Teleport to="body">
    <div
      v-if="open"
      class="duplicate-overlay"
      role="presentation"
      @pointerdown.self="requestClose"
    >
      <div
        ref="dialogRef"
        class="duplicate-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby="duplicate-dialog-title"
        tabindex="-1"
      >
        <header class="duplicate-dialog-head">
          <div class="duplicate-dialog-heading">
            <span class="duplicate-head-icon" aria-hidden="true" v-html="iconSvg('info')"></span>
            <h2 id="duplicate-dialog-title">{{ t("library.duplicateTitle") }}</h2>
          </div>
          <button
            type="button"
            class="icon-btn duplicate-dialog-close"
            :aria-label="t('common.close')"
            :disabled="busy"
            @click="requestClose"
          >
            <span class="icon-svg" aria-hidden="true" v-html="iconSvg('x')"></span>
          </button>
        </header>

        <p class="duplicate-intro">{{ t("library.duplicateIntro") }}</p>

        <div v-if="metadata" class="duplicate-source">
          <span class="duplicate-source-label">{{ t("library.duplicateSourceLabel") }}</span>
          <span class="duplicate-source-title">{{ metadata.title }}</span>
          <span v-if="metadata.doi" class="duplicate-source-doi">DOI {{ metadata.doi }}</span>
        </div>

        <div
          class="duplicate-candidates"
          role="radiogroup"
          :aria-label="t('library.duplicateCandidatesLabel')"
        >
          <div
            v-for="candidate in candidates"
            :key="candidate.paper.id"
            class="duplicate-candidate"
            :class="{ 'is-selected': candidate.paper.id === selectedId }"
          >
            <div class="duplicate-candidate-head">
              <label class="duplicate-candidate-select">
                <input
                  type="radio"
                  name="duplicate-candidate"
                  :value="candidate.paper.id"
                  :checked="candidate.paper.id === selectedId"
                  :disabled="busy"
                  @change="selectCandidate(candidate)"
                />
                <span class="duplicate-candidate-title">{{ candidate.paper.title }}</span>
              </label>
              <button
                type="button"
                class="text-btn duplicate-jump-btn"
                :disabled="busy"
                @click="jumpToPaper(candidate.paper)"
              >
                <span class="icon-svg" aria-hidden="true" v-html="iconSvg('external-link')"></span>
                {{ t("library.duplicateOpenDetails") }}
              </button>
            </div>

            <p v-if="candidateMeta(candidate)" class="duplicate-candidate-meta">
              {{ candidateMeta(candidate) }}
            </p>

            <div class="duplicate-candidate-badges">
              <span
                v-for="reason in candidate.matchReasons"
                :key="reason"
                class="duplicate-match-badge"
              >{{ matchReasonLabel(reason) }}</span>
            </div>

            <div v-if="candidate.paper.attachments?.length" class="duplicate-existing-pdfs">
              <span class="duplicate-existing-label">
                {{ t("library.duplicateExistingPdfs", { count: candidate.paper.attachments.length }) }}
              </span>
              <span
                v-for="attachment in candidate.paper.attachments"
                :key="attachment.id"
                class="duplicate-pdf-chip"
              >
                <span class="icon-svg duplicate-pdf-icon" aria-hidden="true" v-html="iconSvg('file-pdf')"></span>
                <span class="duplicate-pdf-name">{{ attachment.displayName }}</span>
                <span class="duplicate-pdf-meta">{{ attachmentMeta(attachment) }}</span>
              </span>
            </div>
            <p v-else class="duplicate-no-pdfs">{{ t("library.noAttachments") }}</p>
          </div>
        </div>

        <div v-if="selectedCandidate" class="duplicate-actions">
          <h3>{{ t("library.duplicateChooseAction") }}</h3>

          <label
            v-if="attachments.length"
            class="duplicate-action-option"
            :class="{ 'is-selected': choice === 'replace', 'is-disabled': busy }"
          >
            <input
              type="radio"
              name="duplicate-action"
              value="replace"
              :checked="choice === 'replace'"
              :disabled="busy"
              @change="setChoice('replace')"
            />
            <span class="duplicate-action-copy">
              <span class="duplicate-action-title">{{ t("library.duplicateActionReplace") }}</span>
              <span class="duplicate-action-hint">{{ t("library.duplicateActionReplaceHint") }}</span>
            </span>
          </label>

          <div
            v-if="choice === 'replace' && attachments.length"
            class="duplicate-replace-list"
            role="radiogroup"
            :aria-label="t('library.duplicateReplaceListLabel')"
          >
            <label
              v-for="attachment in attachments"
              :key="attachment.id"
              class="duplicate-replace-option"
              :class="{ 'is-selected': selectedAttachmentId === attachment.id }"
            >
              <input
                v-model="selectedAttachmentId"
                type="radio"
                name="duplicate-replace-attachment"
                :value="attachment.id"
                :disabled="busy"
              />
              <span class="icon-svg duplicate-pdf-icon" aria-hidden="true" v-html="iconSvg('file-pdf')"></span>
              <span class="duplicate-pdf-name">{{ attachment.displayName }}</span>
              <span class="duplicate-pdf-meta">{{ attachmentMeta(attachment) }}</span>
            </label>
          </div>

          <label
            class="duplicate-action-option"
            :class="{ 'is-selected': choice === 'add', 'is-disabled': busy }"
          >
            <input
              type="radio"
              name="duplicate-action"
              value="add"
              :checked="choice === 'add'"
              :disabled="busy"
              @change="setChoice('add')"
            />
            <span class="duplicate-action-copy">
              <span class="duplicate-action-title">{{ t("library.duplicateActionAdd") }}</span>
              <span class="duplicate-action-hint">{{ t("library.duplicateActionAddHint") }}</span>
            </span>
          </label>

          <label
            class="duplicate-action-option"
            :class="{
              'is-selected': choice === 'new',
              'is-disabled': busy || !canCreateNew,
            }"
          >
            <input
              type="radio"
              name="duplicate-action"
              value="new"
              :checked="choice === 'new'"
              :disabled="busy || !canCreateNew"
              @change="setChoice('new')"
            />
            <span class="duplicate-action-copy">
              <span class="duplicate-action-title">{{ t("library.duplicateActionNew") }}</span>
              <span class="duplicate-action-hint">
                {{ canCreateNew ? t("library.duplicateActionNewHint") : t("library.duplicateActionNewBlocked") }}
              </span>
            </span>
          </label>
        </div>

        <footer class="duplicate-dialog-actions">
          <button
            type="button"
            class="confirm-dialog-btn duplicate-cancel-btn"
            :disabled="busy"
            @click="requestClose"
          >{{ t("common.cancel") }}</button>
          <button
            type="button"
            class="confirm-dialog-btn confirm-dialog-accept duplicate-confirm-btn"
            :disabled="!canConfirm"
            @click="confirm"
          >
            <span
              v-if="busy"
              class="icon-svg is-spinning"
              aria-hidden="true"
              v-html="iconSvg('loader-circle')"
            ></span>
            {{ confirmLabel }}
          </button>
        </footer>
      </div>
    </div>
  </Teleport>
</template>
