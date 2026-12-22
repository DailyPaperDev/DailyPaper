<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from "vue";
import { useRouter } from "vue-router";
import { useContentStore } from "../../stores/content";
import { usePreferencesStore } from "../../stores/preferences";
import { useUiStore } from "../../stores/ui";

const props = withDefaults(defineProps<{ embedded?: boolean }>(), { embedded: false });
const emit = defineEmits<{
  (event: "configure-ai"): void;
}>();

const router = useRouter();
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

const modeText = computed<string>(() => {
  const current = profile.value;
  if (!current?.hasIntent) return "尚未设置自定义偏好，将根据评分学习你的兴趣";
  if (!aiFeatureEnabled.value) return "AI 推荐偏好辅助已关闭，当前使用本地关键词与描述匹配";
  if (current.mode === "ai") {
    return `AI 辅助推荐已启用 · 已扩展 ${current.aiKeywords.length} 个关键词`;
  }
  if (current.aiEnabled && current.aiError) {
    return "AI 解析未生效，当前使用本地关键词匹配";
  }
  if (current.aiEnabled) return "AI 辅助推荐已启用";
  return "当前使用本地关键词与描述匹配";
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
    localError.value = "请先配置 AI provider 与 API Key，再启用 AI 辅助推荐";
    return;
  }
  if (wantAi && !keywords.length && !description) {
    localError.value = "启用 AI 辅助推荐前请填写关键词或描述";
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
  return date.toLocaleString("zh-CN", {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
}

function archiveSourceLabel(source: string): string {
  if (source === "auto") return "自动归档";
  if (source === "reset") return "重置归档";
  return "手动归档";
}
</script>

<template>
  <div class="recommend-settings" id="settings-recommend">
    <div class="settings-card" id="preferences-summary">
      <h3 class="settings-card-title">评分偏好</h3>
      <p v-if="!stats.rated" class="pref-line">尚未评分</p>
      <template v-else>
        <p class="pref-line">已评 {{ stats.rated }} 篇</p>
        <p class="pref-line">
          正向 {{ stats.positive }} · 负向 {{ stats.negative }}<template v-if="stats.neutral"> · 中性 {{ stats.neutral }}</template>
        </p>
        <p v-if="positiveTags.length" class="pref-line">
          偏好：<span class="pos-text">{{ positiveTags.slice(0, 4).join("、") }}</span>
        </p>
        <p v-if="negativeTags.length" class="pref-line">
          减少：<span class="neg-text">{{ negativeTags.slice(0, 3).join("、") }}</span>
        </p>
        <p v-if="hiddenCount" class="pref-line">
          已隐藏 {{ hiddenCount }} 篇
          <button type="button" id="toggle-hidden" @click="preferences.toggleHidden">{{ ui.showHidden ? "收起" : "显示" }}</button>
        </p>
      </template>
      <p v-if="stats.rated" class="pref-actions">
        <button
          type="button"
          id="clear-ratings"
          :class="{ 'is-armed': preferences.archiveArmed }"
          @click="preferences.archiveAllRatings"
        >{{ preferences.archiveArmed ? "再次点击确认归档" : "归档评分" }}</button>
        <span class="pref-hint">先保存为档案，之后可重新启用</span>
      </p>
    </div>

    <div class="settings-card pref-section" id="recommendation-prefs">
      <h3 class="settings-card-title">推荐偏好</h3>
      <p class="pref-line pref-mode" id="recommend-profile-mode">{{ modeText }}</p>
      <label class="pref-field" for="recommend-keywords-input">关键词</label>
      <input
        id="recommend-keywords-input"
        v-model="keywordDraft"
        class="pref-input"
        type="text"
        maxlength="500"
        placeholder="用逗号分隔，如：长读长测序，基因组组装"
        :disabled="preferences.profileSaving"
      >
      <label class="pref-field" for="recommend-description-input">描述</label>
      <textarea
        id="recommend-description-input"
        v-model="descriptionDraft"
        class="pref-textarea"
        rows="2"
        maxlength="1000"
        placeholder="描述希望关注的研究方向（可选）"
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
          <span>启用 AI 辅助推荐</span>
        </label>
        <button
          v-if="!aiAvailable"
          type="button"
          class="text-btn"
          id="recommend-ai-settings-link"
          @click="embedded ? emit('configure-ai') : router.push({ name: 'settings' })"
        >去配置 AI</button>
        <span v-else class="pref-hint">
          {{ aiEnabledDraft ? "保存时调用已配置 AI 解析关键词" : "未启用时只做本地关键词/描述匹配" }}
        </span>
      </div>
      <p v-if="aiFeatureEnabled && profile?.aiSummary" class="pref-line pref-ai-summary">
        AI 解析：{{ profile.aiSummary }}
      </p>
      <p v-if="aiFeatureEnabled && profile?.aiEnabled && profile.aiKeywords.length" class="pref-line">
        AI 扩展词：{{ profile.aiKeywords.join("、") }}
      </p>
      <p v-if="aiFeatureEnabled && profile?.aiEnabled && profile.aiError" class="pref-line pref-error" role="alert">
        AI 解析未生效：{{ profile.aiError }}（当前使用关键词匹配）
      </p>
      <p v-if="profileErrorText" class="pref-line pref-error" role="alert">{{ profileErrorText }}</p>
      <p class="pref-hint" role="status">
        {{ preferences.profileSaving
          ? (aiEnabledDraft ? "正在自动保存并调用 AI 解析…" : "正在自动保存…")
          : (aiEnabledDraft && aiAvailable ? "修改后自动保存并调用 AI 解析" : "修改后自动保存；留空则仅按评分推荐") }}
      </p>
    </div>

    <div v-if="archives.length" class="settings-card pref-section" id="rating-archives">
      <h3 class="settings-card-title">评分档案</h3>
      <ul class="archive-list">
        <li v-for="archive in archives" :key="archive.id" class="archive-item">
          <div class="archive-main">
            <span class="archive-title">{{ archive.label }}</span>
            <span class="archive-meta">
              {{ formatArchiveTime(archive.createdAt) }} · {{ archiveSourceLabel(archive.source) }} · {{ archive.count }} 条评分 · 正向 {{ archive.stats.positive }} / 负向 {{ archive.stats.negative }}
            </span>
          </div>
          <div class="archive-actions">
            <button
              type="button"
              class="text-btn archive-restore"
              :data-restore-archive="archive.id"
              :disabled="preferences.saving"
              @click="preferences.restoreArchive(archive)"
            >重新启用</button>
            <button
              type="button"
              class="text-btn archive-delete"
              :class="{ 'is-armed': preferences.deleteArmedId === archive.id }"
              :data-delete-archive="archive.id"
              :disabled="preferences.saving"
              @click="preferences.deleteArchive(archive)"
            >{{ preferences.deleteArmedId === archive.id ? "再次点击确认删除" : "删除" }}</button>
          </div>
        </li>
      </ul>
    </div>
  </div>
</template>
