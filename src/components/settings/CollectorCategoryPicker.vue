<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import type { CollectorCategoryGroup } from "../../types/api";

const props = withDefaults(defineProps<{
  source?: "arxiv" | "biorxiv";
  groups: CollectorCategoryGroup[];
  selected: string[];
  defaults?: string[];
  maxSelected?: number;
  variant?: "settings" | "onboarding";
}>(), {
  source: "arxiv",
  defaults: () => [],
  maxSelected: 20,
  variant: "settings",
});

const emit = defineEmits<{
  (event: "update:selected", value: string[]): void;
}>();

const { t, te } = useI18n();
const isOnboarding = computed(() => props.variant === "onboarding");
const sourceId = computed(() => (props.source === "biorxiv" ? "biorxiv" : "arxiv"));
const sourceTitle = computed(() => (sourceId.value === "biorxiv" ? "Biorxiv" : "Arxiv"));
const labelPrefix = computed(() => (isOnboarding.value ? "onboarding" : "settingsPage.collector"));
const visibleGroups = computed(() => props.groups.filter((group) => group.categories.length));
const defaultsActive = computed(() => (
  props.defaults.length > 0
  && props.defaults.length === props.selected.length
  && props.defaults.every((category, index) => category === props.selected[index])
));
const selectedLimitReached = computed(() => props.selected.length >= props.maxSelected);
const onlyOneSelected = computed(() => props.selected.length <= 1);
const hint = computed(() => t(`${labelPrefix.value}.${sourceId.value}CategoryHint`, { count: props.maxSelected }));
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

function groupTitle(id: string): string {
  const key = `${labelPrefix.value}.${sourceId.value}Groups.${id}`;
  return te(key) ? t(key) : id;
}

function isDisabled(category: string): boolean {
  const selected = props.selected.includes(category);
  return selected ? onlyOneSelected.value : selectedLimitReached.value;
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
    if (onlyOneSelected.value) {
      event.target.checked = true;
      return;
    }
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
    <p class="collector-category-hint">{{ hint }}</p>
    <div v-for="group in visibleGroups" :key="group.id" class="journal-group">
      <p class="journal-group-title">{{ groupTitle(group.id) }}</p>
      <div class="collector-journal-list">
        <label
          v-for="category in group.categories"
          :key="category"
          class="collector-journal-item"
          :class="{ 'is-disabled': isDisabled(category) }"
        >
          <input
            type="checkbox"
            :value="category"
            :checked="selected.includes(category)"
            :disabled="isDisabled(category)"
            @change="onToggle(category, $event)"
          >
          <span>{{ category }}</span>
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
