<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import AppSelect from "./AppSelect.vue";
import { usePageSizeOptions, type PageSizeLabel } from "./pager";
import { useUiStore } from "../../stores/ui";

const props = withDefaults(defineProps<{
  id: string;
  ariaLabel?: string;
  page: number;
  totalPages: number;
  total: number;
  hasPrev: boolean;
  hasNext: boolean;
  pageSize?: number;
  showPageSize?: boolean;
  pageSizeId?: string;
  pageSizeLabel?: PageSizeLabel;
}>(), {
  ariaLabel: undefined,
  pageSize: undefined,
  showPageSize: false,
  pageSizeId: undefined,
  pageSizeLabel: "short",
});

const emit = defineEmits<{
  (event: "prev"): void;
  (event: "next"): void;
  (event: "update:pageSize", value: number): void;
}>();

const { t } = useI18n();
const ui = useUiStore();
const pageSizeOptions = usePageSizeOptions(props.pageSizeLabel);
const selectedPageSize = computed(() => props.pageSize ?? ui.pageSize);

function onPageSizeChange(value: string): void {
  emit("update:pageSize", Number(value));
}
</script>

<template>
  <div class="pagination-bar" :id="id" :aria-label="ariaLabel">
    <template v-if="showPageSize">
      <label class="pagination-size" :for="pageSizeId">{{ t("pager.perPage") }}</label>
      <AppSelect
        :id="pageSizeId"
        class="is-page-size is-compact"
        :model-value="selectedPageSize"
        :options="pageSizeOptions"
        :aria-label="t('pager.perPageAria')"
        @update:model-value="onPageSizeChange"
      />
    </template>
    <span class="pagination-info">{{ t("pager.info", { page, totalPages, total }) }}</span>
    <button
      type="button"
      class="text-btn"
      data-action="prev-page"
      :disabled="!hasPrev"
      @click="emit('prev')"
    >{{ t("pager.prev") }}</button>
    <button
      type="button"
      class="text-btn"
      data-action="next-page"
      :disabled="!hasNext"
      @click="emit('next')"
    >{{ t("pager.next") }}</button>
  </div>
</template>
