<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import AppIcon from "../ui/AppIcon.vue";
import AppModal from "../ui/AppModal.vue";
import { LIBRARY_COLLECTION_ICONS, collectionIcon } from "../../domain/libraryIcons";

const props = withDefaults(defineProps<{
  open: boolean;
  selected?: string;
  busy?: boolean;
}>(), {
  selected: undefined,
  busy: false,
});

const emit = defineEmits<{
  (event: "close"): void;
  (event: "select", icon: string): void;
}>();

const { t } = useI18n();
const selectedId = computed(() => collectionIcon(props.selected).id);
</script>

<template>
  <AppModal
    :open="open"
    :busy="busy"
    width="min(288px, 100%)"
    dialog-class="collection-icon-dialog"
    title-id="collection-icon-dialog-title"
    @close="emit('close')"
  >
    <template #title>
      <h2 id="collection-icon-dialog-title">{{ t("library.collectionIconTitle") }}</h2>
    </template>
    <div
      class="collection-icon-grid"
      role="listbox"
      :aria-label="t('library.collectionIconTitle')"
    >
      <button
        v-for="item in LIBRARY_COLLECTION_ICONS"
        :key="item.id"
        type="button"
        class="collection-icon-option"
        :class="{ 'is-selected': item.id === selectedId }"
        :style="{ '--collection-icon-color': item.color }"
        role="option"
        :aria-selected="item.id === selectedId ? 'true' : 'false'"
        :data-autofocus="item.id === selectedId ? '' : undefined"
        :aria-label="t(item.labelKey)"
        :data-tooltip="t(item.labelKey)"
        :disabled="busy"
        @click="emit('select', item.id)"
      >
        <AppIcon :name="item.icon" />
        <AppIcon
          v-if="item.id === selectedId"
          name="check"
          class="collection-icon-check"
        />
      </button>
    </div>
  </AppModal>
</template>
