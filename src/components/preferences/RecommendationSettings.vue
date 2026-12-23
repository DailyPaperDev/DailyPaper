<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from "vue";
import { useContentStore } from "../../stores/content";
import { usePreferencesStore } from "../../stores/preferences";
import { useUiStore } from "../../stores/ui";
import { currentLocale, joinList } from "../../i18n";
import { useI18n } from "vue-i18n";

const { t } = useI18n();

defineProps<{ embedded?: boolean }>();
const emit = defineEmits<{
  (event: "configure-ai"): void;
}>();

const content = useContentStore();
const preferences = usePreferencesStore();
const ui = useUiStore();

const stats = computed(() => content.recommendation.stats || { rated: 0, positive: 0, negative: 0, neutral: 0 });
const positiveTags = computed(() => content.recommendation.positiveTags || []);
const negativeTags = computed(() => content.recommendation.negativeTags || []);
const hiddenCount = computed(() => preferences.hiddenCount);
const profile = computed(() => content.recommendationProfile);
const archives = computed(() => content.archives);
const aiFeatureEnabled = computed(() => content.aiFeatures.recommendation);
const aiAvailable = computed(() => Boolean(content.aiConfigured && aiFeatureEnabled.value));

const keywordDraft = ref("");
const descriptionDraft = ref("");
const aiEnabledDraft = ref(false);
const localError = ref("");
let autoSaveReady = false;
let autoSaveTimer: number | undefined;

function syncProfileDraft(): void {
  autoSaveReady = false;
  const active = document.activeElement;
  const editingText = active instanceof HTMLElement
    && (active.id === "recommend-keywords-input" || active.id === "recommend-description-input");
  if (!editingText) {
    keywordDraft.value = (profile.value?.keywords || []).join("，");
    descriptionDraft.value = profile.value?.description || "";
  }
  aiEnabledDraft.value = Boolean(profile.value?.aiEnabled) && aiFeatureEnabled.value;
  void nextTick(() => { autoSaveReady = true; });
}

watch(() => profile.value?.updatedAt, syncProfileDraft, { immediate: true });
watch(aiFeatureEnabled, syncProfileDraft);

onMounted(() => {
  void preferences.refresh();
});



const profileErrorText = computed<string>(() => localError.value || preferences.profileError);

function parseKeywords(): string[] {
  const seen = new Set<string>();
  const result: string[] = [];
  for (const raw of keywordDraft.value.split(/[,，、;\n]+/)) {
    const text = raw.trim();
    if (!text) continue;
    const key = text.toLocaleLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    result.push(text);
  }
  return result;
}

function autoSaveProfile(): void {
  if (!autoSaveReady) return;
  if (preferences.profileSaving) {
    scheduleAutoSave();
    return;
  }
  localError.value = "";
  const keywords = parseKeywords();
  const description = descriptionDraft.value.trim();
  const wantAi = aiEnabledDraft.value && aiFeatureEnabled.value;
  if (wantAi && !aiAvailable.value) {
    localError.value = t("recommendationSettings.needAiConfig");
    return;
  }
  if (wantAi && !keywords.length && !description) {
    localError.value = t("recommendationSettings.needKeywords");
    return;
  }
  void preferences.saveProfile(keywords, description, wantAi, true);
}

function scheduleAutoSave(): void {
  if (!autoSaveReady) return;
  if (autoSaveTimer !== undefined) window.clearTimeout(autoSaveTimer);
  autoSaveTimer = window.setTimeout(() => {
    autoSaveTimer = undefined;
    autoSaveProfile();
  }, 900);
}

watch([keywordDraft, descriptionDraft], scheduleAutoSave);
watch(aiEnabledDraft, () => {
  if (!autoSaveReady) return;
  if (autoSaveTimer !== undefined) {
    window.clearTimeout(autoSaveTimer);
    autoSaveTimer = undefined;
  }
  autoSaveProfile();
});

function formatArchiveTime(value: string): string {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value;
  return date.toLocaleString(currentLocale(), {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
}

function archiveSourceLabel(source: string): string {
  if (source === "auto") return t("recommendationSettings.archiveAuto");
  if (source === "reset") return t("recommendationSettings.archiveReset");
  return t("recommendationSettings.archiveManual");
}
</script>

<template>
  <div class="recommend-settings" id="settings-recommend">
    <div class="settings-card" id="preferences-summary">
      <h3 class="settings-card-title">{{ t("recommendationSettings.statsTitle") }}</h3>
      <p v-if="!stats.rated" class="pref-line">{{ t("recommendationSettings.noRatings") }}</p>
      <template v-else>
        <p class="pref-line">{{ t("recommendationSettings.ratedCount", { count: stats.rated }) }}</p>
        <p class="pref-line">
          {{ t("recommendationSettings.positiveNegative", { positive: stats.positive, negative: stats.negative }) }}<template v-if="stats.neutral">{{ t("recommendationSettings.neutralSuffix", { neutral: stats.neutral }) }}</template>
        </p>
        <p v-if="positiveTags.length" class="pref-line">
          {{ t("recommendationSettings.positiveTags") }}<span class="pos-text">{{ joinList(positiveTags.slice(0, 4)) }}</span>
        </p>
        <p v-if="negativeTags.length" class="pref-line">
          {{ t("recommendationSettings.negativeTags") }}<span class="neg-text">{{ joinList(negativeTags.slice(0, 3)) }}</span>
        </p>
        <p v-if="hiddenCount" class="pref-line">
          {{ t("recommendationSettings.hiddenCount", { count: hiddenCount }) }}
          <button type="button" id="toggle-hidden" @click="preferences.toggleHidden">{{ ui.showHidden ? t("common.hide") : t("common.show") }}</button>
        </p>
      </template>
      <p v-if="stats.rated" class="pref-actions">
        <button
          type="button"
          id="clear-ratings"
          :class="{ 'is-armed': preferences.archiveArmed }"
          @click="preferences.archiveAllRatings"
        >{{ preferences.archiveArmed ? t("recommendationSettings.archiveConfirm") : t("recommendationSettings.archiveButton") }}</button>
      </p>
    </div>

    <div class="settings-card pref-section" id="recommendation-prefs">
      <h3 class="settings-card-title">{{ t("recommendationSettings.prefsTitle") }}</h3>
      <label class="pref-field" for="recommend-keywords-input">{{ t("recommendationSettings.keywordsLabel") }}</label>
      <input
        id="recommend-keywords-input"
        v-model="keywordDraft"
        class="pref-input"
        type="text"
        maxlength="500"
        :placeholder="t('recommendationSettings.keywordsPlaceholder')"
        :disabled="preferences.profileSaving"
      >
      <label class="pref-field" for="recommend-description-input">{{ t("recommendationSettings.descriptionLabel") }}</label>
      <textarea
        id="recommend-description-input"
        v-model="descriptionDraft"
        class="pref-textarea"
        rows="2"
        maxlength="1000"
        :placeholder="t('recommendationSettings.descriptionPlaceholder')"
        :disabled="preferences.profileSaving"
      ></textarea>
      <div v-if="aiFeatureEnabled" class="pref-ai-row">
        <label class="provider-check" for="recommend-ai-toggle">
          <input
            id="recommend-ai-toggle"
            v-model="aiEnabledDraft"
            type="checkbox"
            :disabled="!aiAvailable || preferences.profileSaving"
          >
          <span>{{ t("recommendationSettings.enableAi") }}</span>
        </label>
        <button
          v-if="!aiAvailable"
          type="button"
          class="text-btn"
          id="recommend-ai-settings-link"
          @click="emit('configure-ai')"
        >{{ t("recommendationSettings.configureAi") }}</button>
      </div>
      <p v-if="aiFeatureEnabled && profile?.aiEnabled && profile.aiError" class="pref-line pref-error" role="alert">
        {{ profile.aiError }}
      </p>
      <p v-if="profileErrorText" class="pref-line pref-error" role="alert">{{ profileErrorText }}</p>
    </div>

    <div v-if="archives.length" class="settings-card pref-section" id="rating-archives">
      <h3 class="settings-card-title">{{ t("recommendationSettings.archivesTitle") }}</h3>
      <ul class="archive-list">
        <li v-for="archive in archives" :key="archive.id" class="archive-item">
          <div class="archive-main">
            <span class="archive-title">{{ archive.label }}</span>
            <span class="archive-meta">
              {{ t("recommendationSettings.archiveMeta", { time: formatArchiveTime(archive.createdAt), source: archiveSourceLabel(archive.source), count: archive.count, positive: archive.stats.positive, negative: archive.stats.negative }) }}
            </span>
          </div>
          <div class="archive-actions">
            <button
              type="button"
              class="text-btn archive-restore"
              :data-restore-archive="archive.id"
              :disabled="preferences.saving"
              @click="preferences.restoreArchive(archive)"
            >{{ t("recommendationSettings.restore") }}</button>
            <button
              type="button"
              class="text-btn archive-delete"
              :class="{ 'is-armed': preferences.deleteArmedId === archive.id }"
              :data-delete-archive="archive.id"
              :disabled="preferences.saving"
              @click="preferences.deleteArchive(archive)"
            >{{ preferences.deleteArmedId === archive.id ? t("recommendationSettings.deleteConfirm") : t("recommendationSettings.delete") }}</button>
          </div>
        </li>
      </ul>
    </div>
  </div>
</template>
