<script setup lang="ts">
import { computed, ref, watch } from "vue";
import AppIcon from "../ui/AppIcon.vue";
import { useI18n } from "vue-i18n";
import { formatBytes } from "../../domain";
import { normalizeDoi } from "../../domain/library";
import AppModal from "../ui/AppModal.vue";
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
const selectedId = ref<string | null>(null);
const choice = ref<DuplicateChoice>("add");
const selectedAttachmentId = ref<string | null>(null);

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
const actionOptions = computed(() => [
  {
    value: "replace" as const,
    titleKey: "library.duplicateActionReplace",
    hintKey: "library.duplicateActionReplaceHint",
    visible: attachments.value.length > 0,
    disabled: props.busy,
  },
  {
    value: "add" as const,
    titleKey: "library.duplicateActionAdd",
    hintKey: "library.duplicateActionAddHint",
    visible: true,
    disabled: props.busy,
  },
  {
    value: "new" as const,
    titleKey: "library.duplicateActionNew",
    hintKey: canCreateNew.value ? "library.duplicateActionNewHint" : "library.duplicateActionNewBlocked",
    visible: true,
    disabled: props.busy || !canCreateNew.value,
  },
]);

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

</script>

<template>
  <AppModal
    :open="open"
    :busy="busy"
    width="min(720px, 100%)"
    dialog-class="duplicate-dialog"
    title-id="duplicate-dialog-title"
    @close="requestClose"
  >
    <template #title>
      <div class="duplicate-dialog-heading">
        <AppIcon name="info" class="duplicate-head-icon" />
        <h2 id="duplicate-dialog-title">{{ t("library.duplicateTitle") }}</h2>
      </div>
    </template>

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
                <AppIcon name="external-link" />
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
                <AppIcon name="file-pdf" class="duplicate-pdf-icon" />
                <span class="duplicate-pdf-name">{{ attachment.displayName }}</span>
                <span class="duplicate-pdf-meta">{{ attachmentMeta(attachment) }}</span>
              </span>
            </div>
            <p v-else class="duplicate-no-pdfs">{{ t("library.noAttachments") }}</p>
          </div>
        </div>

        <div v-if="selectedCandidate" class="duplicate-actions">
          <h3>{{ t("library.duplicateChooseAction") }}</h3>

          <template v-for="option in actionOptions" :key="option.value">
            <label
              v-if="option.visible"
              class="duplicate-action-option"
              :class="{ 'is-selected': choice === option.value, 'is-disabled': option.disabled }"
            >
              <input
                type="radio"
                name="duplicate-action"
                :value="option.value"
                :checked="choice === option.value"
                :disabled="option.disabled"
                @change="setChoice(option.value)"
              />
              <span class="duplicate-action-copy">
                <span class="duplicate-action-title">{{ t(option.titleKey) }}</span>
                <span class="duplicate-action-hint">{{ t(option.hintKey) }}</span>
              </span>
            </label>
            <div
              v-if="option.value === 'replace' && option.visible && choice === 'replace'"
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
                <AppIcon name="file-pdf" class="duplicate-pdf-icon" />
                <span class="duplicate-pdf-name">{{ attachment.displayName }}</span>
                <span class="duplicate-pdf-meta">{{ attachmentMeta(attachment) }}</span>
              </label>
            </div>
          </template>
        </div>

    <template #footer>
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
        <AppIcon v-if="busy" name="loader-circle" spinning />
        {{ confirmLabel }}
      </button>
    </template>
  </AppModal>
</template>
