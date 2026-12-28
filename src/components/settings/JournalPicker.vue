<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { formatJournalImpactFactor, journalImpactFactorFor } from "../../domain/journalImpactFactors";

const props = withDefaults(defineProps<{
  core: string[];
  extended: string[];
  selected: string[];
  variant?: "settings" | "onboarding";
  availableCount?: number;
}>(), {
  variant: "settings",
  availableCount: 0,
});

const emit = defineEmits<{
  (event: "update:selected", value: string[]): void;
  (event: "select-all"): void;
  (event: "select-core"): void;
  (event: "clear"): void;
}>();

const { t } = useI18n();
const isOnboarding = computed(() => props.variant === "onboarding");
const labelPrefix = computed(() => (isOnboarding.value ? "onboarding" : "settingsPage.collector"));

const labels = computed(() => ({
  core: t(`${labelPrefix.value}.coreJournals`),
  extended: t(`${labelPrefix.value}.extendedJournals`),
  selectAll: t(`${labelPrefix.value}.selectAll`),
  selectCore: t(`${labelPrefix.value}.selectCore`),
  clear: t(`${labelPrefix.value}.clear`),
}));

const groups = computed(() => [
  { key: "core", title: labels.value.core, items: props.core },
  { key: "extended", title: labels.value.extended, items: props.extended },
].filter((group) => group.items.length));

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
    <button type="button" class="text-btn" @click="emit('select-core')">{{ labels.selectCore }}</button>
    <button type="button" class="text-btn" @click="emit('clear')">{{ labels.clear }}</button>
    <span class="onboarding-count">{{ selected.length }} / {{ availableCount }}</span>
  </div>
  <div
    :class="isOnboarding ? 'onboarding-journals' : 'collector-journals'"
    :aria-label="isOnboarding ? undefined : t('settingsPage.collector.journalsAria')"
  >
    <div v-for="group in groups" :key="group.key" class="journal-group">
      <p class="journal-group-title">{{ group.title }}</p>
      <div class="collector-journal-list">
        <label v-for="name in group.items" :key="name" class="collector-journal-item">
          <input type="checkbox" :value="name" :checked="selected.includes(name)" @change="onToggle(name, $event)">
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
