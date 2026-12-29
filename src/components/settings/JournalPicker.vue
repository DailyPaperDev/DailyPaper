<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { formatJournalImpactFactor, journalImpactFactorFor } from "../../domain/journalImpactFactors";

const props = withDefaults(defineProps<{
  core: string[];
  extended: string[];
  selected: string[];
  variant?: "settings" | "onboarding";
  availableCount?: number;
  initialSelectedOnly?: boolean;
}>(), {
  variant: "settings",
  availableCount: 0,
  initialSelectedOnly: false,
});

const emit = defineEmits<{
  (event: "update:selected", value: string[]): void;
  (event: "select-all"): void;
  (event: "select-core"): void;
  (event: "clear"): void;
}>();

const { t } = useI18n();
const query = ref("");
const initialSelectedOnlyApplied = ref(props.initialSelectedOnly && props.selected.length > 0);
const selectedOnly = ref(initialSelectedOnlyApplied.value);
const collapsedGroups = ref<Record<string, boolean>>({});
const isOnboarding = computed(() => props.variant === "onboarding");
const labelPrefix = computed(() => (isOnboarding.value ? "onboarding" : "settingsPage.collector"));
const selectedSet = computed(() => new Set(props.selected));
const totalCount = computed(() => props.availableCount || props.core.length + props.extended.length);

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

const labels = computed(() => ({
  core: t(`${labelPrefix.value}.coreJournals`),
  extended: t(`${labelPrefix.value}.extendedJournals`),
  selectAll: t(`${labelPrefix.value}.selectAll`),
  selectCore: t(`${labelPrefix.value}.selectCore`),
  clear: t(`${labelPrefix.value}.clear`),
  search: t(isOnboarding.value ? "collectorPicker.searchAndAddJournals" : "collectorPicker.searchJournals"),
  selectedOnly: t("collectorPicker.selectedOnly"),
  noMatches: t("collectorPicker.noMatches"),
}));

const onboardingJournals = computed(() => Array.from(new Set([...props.core, ...props.extended])));

const groups = computed(() => {
  const needle = query.value.trim().toLocaleLowerCase();
  const queryActive = Boolean(needle);
  const filterItems = (items: string[]) => items.filter((name) => {
    if (selectedOnly.value && !queryActive && !selectedSet.value.has(name)) return false;
    return !needle || name.toLocaleLowerCase().includes(needle);
  });
  if (isOnboarding.value) {
    const allItems = onboardingJournals.value;
    const items = filterItems(allItems);
    return items.length
      ? [{
          key: "all",
          title: "",
          hideHead: true,
          items,
          selected: allItems.filter((name) => selectedSet.value.has(name)).length,
          total: allItems.length,
          collapsed: false,
        }]
      : [];
  }
  return [
    { key: "core", title: labels.value.core, items: props.core },
    { key: "extended", title: labels.value.extended, items: props.extended },
  ]
    .map((group) => {
      const allItems = group.items;
      const items = filterItems(allItems);
      return {
        ...group,
        hideHead: false,
        items,
        selected: allItems.filter((name) => selectedSet.value.has(name)).length,
        total: allItems.length,
        collapsed: !queryActive && (collapsedGroups.value[group.key]
          ?? (group.key === "extended" && items.length > 24)),
      };
    })
    .filter((group) => group.items.length);
});

function toggleGroup(key: string): void {
  const group = groups.value.find((item) => item.key === key);
  if (!group) return;
  collapsedGroups.value = { ...collapsedGroups.value, [key]: !group.collapsed };
}

function impactFactorLabel(name: string): string {
  const entry = journalImpactFactorFor(name);
  if (!entry) return "";
  return entry.value === null
    ? t("paperCard.impactFactorUnavailable")
    : t("paperCard.impactFactorValue", { value: formatJournalImpactFactor(entry) });
}

function onToggle(name: string, event: Event): void {
  if (!(event.target instanceof HTMLInputElement)) return;
  if (event.target.checked) {
    emit("update:selected", props.selected.includes(name) ? props.selected : [...props.selected, name]);
  } else {
    emit("update:selected", props.selected.filter((item) => item !== name));
  }
}
</script>

<template>
  <div v-if="isOnboarding" class="onboarding-journal-actions">
    <button type="button" class="text-btn" @click="emit('select-all')">{{ labels.selectAll }}</button>
    <button type="button" class="text-btn" @click="emit('clear')">{{ labels.clear }}</button>
    <span class="onboarding-count">{{ selected.length }} / {{ totalCount }}</span>
  </div>
  <div
    :class="isOnboarding ? 'onboarding-journals' : 'collector-journals'"
    :aria-label="isOnboarding ? undefined : t('settingsPage.collector.journalsAria')"
  >
    <div class="collector-picker-toolbar">
      <input
        v-model="query"
        type="search"
        class="collector-picker-search"
        :placeholder="labels.search"
        :aria-label="labels.search"
      >
      <label class="collector-picker-filter">
        <input v-model="selectedOnly" type="checkbox">
        <span>{{ labels.selectedOnly }}</span>
      </label>
    </div>
    <p v-if="!groups.length" class="collector-picker-empty">{{ labels.noMatches }}</p>
    <div v-for="group in groups" :key="group.key" class="journal-group">
      <div v-if="!group.hideHead" class="journal-group-head">
        <button
          type="button"
          class="journal-group-toggle"
          :aria-expanded="!group.collapsed"
          @click="toggleGroup(group.key)"
        >
          <span class="journal-group-caret" :class="{ 'is-collapsed': group.collapsed }" aria-hidden="true"></span>
          <span class="journal-group-title">{{ group.title }}</span>
        </button>
        <small class="journal-group-count">{{ t("collectorPicker.groupCount", { selected: group.selected, total: group.total }) }}</small>
      </div>
      <div v-show="!group.collapsed" class="collector-journal-list">
        <label v-for="name in group.items" :key="name" class="collector-journal-item" :class="{ 'is-selected': selectedSet.has(name) }">
          <input type="checkbox" :value="name" :checked="selectedSet.has(name)" @change="onToggle(name, $event)">
          <span>{{ name }}</span>
          <small v-if="impactFactorLabel(name)" class="collector-journal-if">{{ impactFactorLabel(name) }}</small>
        </label>
      </div>
    </div>
    <div v-if="!isOnboarding" class="settings-actions">
      <button type="button" class="text-btn" @click="emit('select-all')">{{ labels.selectAll }}</button>
      <button type="button" class="text-btn" @click="emit('select-core')">{{ labels.selectCore }}</button>
      <button type="button" class="text-btn" @click="emit('clear')">{{ labels.clear }}</button>
    </div>
  </div>
</template>
