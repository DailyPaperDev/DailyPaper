<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { CollectorCategoryGroup } from "../../types/api";
import {
  categoryGroupLabel,
  categoryLabel,
  categorySearchText,
} from "../../domain/collectorCategories";

const props = withDefaults(defineProps<{
  source?: "arxiv" | "biorxiv";
  groups: CollectorCategoryGroup[];
  selected: string[];
  defaults?: string[];
  maxSelected?: number;
  variant?: "settings" | "onboarding";
  initialSelectedOnly?: boolean;
}>(), {
  source: "arxiv",
  defaults: () => [],
  maxSelected: 20,
  variant: "settings",
  initialSelectedOnly: false,
});

const emit = defineEmits<{
  (event: "update:selected", value: string[]): void;
}>();

const { t, locale } = useI18n();
const query = ref("");
const initialSelectedOnlyApplied = ref(props.initialSelectedOnly && props.selected.length > 0);
const selectedOnly = ref(initialSelectedOnlyApplied.value);
const collapsedGroups = ref<Record<string, boolean>>({});
const isOnboarding = computed(() => props.variant === "onboarding");
const sourceId = computed(() => (props.source === "biorxiv" ? "biorxiv" : "arxiv"));
const sourceTitle = computed(() => (sourceId.value === "biorxiv" ? "Biorxiv" : "Arxiv"));
const labelPrefix = computed(() => (isOnboarding.value ? "onboarding" : "settingsPage.collector"));
const selectedSet = computed(() => new Set(props.selected));
const searchPlaceholder = computed(() => t(
  isOnboarding.value ? "collectorPicker.searchAndAddCategories" : "collectorPicker.searchCategories",
));

watch(() => props.selected.length, (length) => {
  if (length === 0) {
    selectedOnly.value = false;
    return;
  }
  if (props.initialSelectedOnly && !initialSelectedOnlyApplied.value) {
    initialSelectedOnlyApplied.value = true;
    selectedOnly.value = true;
  }
});

const visibleGroups = computed(() => {
  const needle = query.value.trim().toLocaleLowerCase();
  const queryActive = Boolean(needle);
  return props.groups
    .map((group) => {
      const allCategories = group.categories;
      const categories = allCategories.filter((category) => {
        if (selectedOnly.value && !queryActive && !selectedSet.value.has(category)) return false;
        return !needle || categorySearchText(sourceId.value, category).includes(needle);
      });
      return {
        id: group.id,
        title: categoryGroupLabel(sourceId.value, group.id, locale.value),
        categories,
        selected: allCategories.filter((category) => selectedSet.value.has(category)).length,
        total: allCategories.length,
        collapsed: !queryActive && Boolean(collapsedGroups.value[group.id]),
      };
    })
    .filter((group) => group.categories.length);
});

function toggleGroup(groupId: string): void {
  const group = visibleGroups.value.find((item) => item.id === groupId);
  if (!group) return;
  collapsedGroups.value = { ...collapsedGroups.value, [groupId]: !group.collapsed };
}
const defaultsActive = computed(() => {
  if (!props.defaults.length || props.defaults.length !== props.selected.length) return false;
  const selected = new Set(props.selected);
  return props.defaults.every((category) => selected.has(category));
});
const selectedLimitReached = computed(() => props.selected.length >= props.maxSelected);
const requiredMessage = computed(() => t(
  isOnboarding.value
    ? `onboarding.errors.need${sourceTitle.value}Category`
    : `settingsPage.toasts.need${sourceTitle.value}Category`,
));
const hint = computed(() => (
  props.selected.length
    ? t(`${labelPrefix.value}.${sourceId.value}CategoryHint`, { count: props.maxSelected })
    : requiredMessage.value
));
const restoreLabel = computed(() => t(`${labelPrefix.value}.restoreDefault${sourceTitle.value}`));
const ariaLabel = computed(() => t(`settingsPage.collector.${sourceId.value}CategoryAria`));
const categoryListClass = computed(() => [
  isOnboarding.value ? "onboarding-journals" : "collector-journals",
  `${sourceId.value}-categories`,
]);
const onboardingActionsClass = computed(() => [
  "onboarding-journal-actions",
  `${sourceId.value}-category-actions`,
]);
const settingsActionsClass = computed(() => [
  "settings-actions",
  `${sourceId.value}-category-actions`,
]);

function isDisabled(category: string): boolean {
  return !props.selected.includes(category) && selectedLimitReached.value;
}

function restoreDefaults(): void {
  if (props.defaults.length && !defaultsActive.value) {
    emit("update:selected", [...props.defaults]);
  }
}

function onToggle(category: string, event: Event): void {
  if (!(event.target instanceof HTMLInputElement)) return;
  const selected = props.selected.includes(category);
  if (event.target.checked && !selected) {
    if (selectedLimitReached.value) {
      event.target.checked = false;
      return;
    }
    emit("update:selected", [...props.selected, category]);
    return;
  }
  if (!event.target.checked && selected) {
    emit("update:selected", props.selected.filter((item) => item !== category));
  }
}
</script>

<template>
  <div v-if="isOnboarding" :class="onboardingActionsClass">
    <button
      type="button"
      class="text-btn"
      :disabled="defaultsActive || !defaults.length"
      @click="restoreDefaults"
    >{{ restoreLabel }}</button>
    <span class="onboarding-count">{{ selected.length }} / {{ maxSelected }}</span>
  </div>
  <div
    :class="categoryListClass"
    :aria-label="isOnboarding ? undefined : ariaLabel"
  >
    <p class="collector-category-hint" :class="{ 'is-error': !selected.length }">{{ hint }}</p>
    <div class="collector-picker-toolbar">
      <input
        v-model="query"
        type="search"
        class="collector-picker-search"
        :placeholder="searchPlaceholder"
        :aria-label="searchPlaceholder"
      >
      <label class="collector-picker-filter">
        <input v-model="selectedOnly" type="checkbox">
        <span>{{ t('collectorPicker.selectedOnly') }}</span>
      </label>
    </div>
    <p v-if="!visibleGroups.length" class="collector-picker-empty">{{ t("collectorPicker.noMatches") }}</p>
    <div v-for="group in visibleGroups" :key="group.id" class="journal-group">
      <div class="journal-group-head">
        <button
          type="button"
          class="journal-group-toggle"
          :aria-expanded="!group.collapsed"
          @click="toggleGroup(group.id)"
        >
          <span class="journal-group-caret" :class="{ 'is-collapsed': group.collapsed }" aria-hidden="true"></span>
          <span class="journal-group-title">{{ group.title }}</span>
        </button>
        <small class="journal-group-count">{{ t("collectorPicker.groupCount", { selected: group.selected, total: group.total }) }}</small>
      </div>
      <div v-show="!group.collapsed" class="collector-journal-list">
        <label
          v-for="category in group.categories"
          :key="category"
          class="collector-journal-item"
          :class="{ 'is-disabled': isDisabled(category), 'is-selected': selectedSet.has(category) }"
        >
          <input
            type="checkbox"
            :value="category"
            :checked="selectedSet.has(category)"
            :disabled="isDisabled(category)"
            @change="onToggle(category, $event)"
          >
          <span :title="category">{{ categoryLabel(sourceId, category, locale) }}</span>
        </label>
      </div>
    </div>
    <div v-if="!isOnboarding" :class="settingsActionsClass">
      <button
        type="button"
        class="text-btn"
        :disabled="defaultsActive || !defaults.length"
        @click="restoreDefaults"
      >{{ restoreLabel }}</button>
      <span class="collector-category-count">{{ selected.length }} / {{ maxSelected }}</span>
    </div>
  </div>
</template>
