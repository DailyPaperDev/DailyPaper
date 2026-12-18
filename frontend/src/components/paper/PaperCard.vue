<script setup lang="ts">
import { computed } from "vue";
import {
  RATE_BUTTON_LABELS,
  computeFit,
  highlightText,
  shortTitleOf,
} from "../../domain";
import { useContentStore } from "../../stores/content";
import { useFavoritesStore } from "../../stores/favorites";
import { usePdfStore } from "../../stores/pdf";
import { usePreferencesStore } from "../../stores/preferences";
import { useReadingStore } from "../../stores/reading";
import type { Paper } from "../../types/api";
import FavoriteTools from "./FavoriteTools.vue";

const props = withDefaults(defineProps<{
  paper: Paper;
  tokens?: string[];
  favoriteTools?: boolean;
}>(), {
  tokens: () => [],
  favoriteTools: false,
});

const content = useContentStore();
const favorites = useFavoritesStore();
const pdf = usePdfStore();
const preferences = usePreferencesStore();
const reading = useReadingStore();

const currentRating = computed<number | null>(() => content.feedback?.ratings[props.paper.id] || null);
const favorite = computed(() => content.favoriteRecord(props.paper.id));
const labels = computed(() => content.feedback?.ratingsLabels || {});
const doiUrl = computed(() => `https://doi.org/${props.paper.doi}`);
const tags = computed(() => (props.paper.tags || []).slice(0, 4));
const links = computed(() => props.paper.links || []);
const localPdf = computed(() => pdf.localPdf(props.paper.id));
const remotePdfUrl = computed(() => props.paper.pdfUrl || props.paper.oaUrl || "");
const fit = computed(() => {
  if (!content.data) return null;
  return computeFit(props.paper, currentRating.value, {
    recommendation: content.data.recommendation,
    papers: content.data.papers,
    ratingsLabels: content.data.feedback.ratingsLabels,
  });
});
const originalAbstract = computed(() => props.paper.abstract || props.paper.method || "");
const showChinese = computed(() => reading.chineseView.has(props.paper.id) && Boolean(props.paper.abstractZh));
const shownAbstract = computed(() => showChinese.value ? props.paper.abstractZh : originalAbstract.value);
const expanded = computed(() => reading.expandedAbstracts.has(props.paper.id));
const longAbstract = computed(() => (
  originalAbstract.value.length > 360 || (props.paper.abstractZh || "").length > 360
));
const translating = computed(() => reading.translatingIds.has(props.paper.id));

function ratingAriaLabel(level: number): string {
  return `将《${shortTitleOf(props.paper)}》的兴趣评为 ${level} 档：${labels.value[String(level)] || ""}`;
}

function ratingTitle(level: number): string {
  return `${level} 档 · ${labels.value[String(level)] || ""}${currentRating.value === level ? "（再次点击取消）" : ""}`;
}
</script>

<template>
  <article class="paper-entry" :data-paper-id="paper.id">
    <div class="entry-meta">
      <span class="entry-journal" v-html="highlightText(paper.journal, tokens)"></span>
      <span class="entry-sep" aria-hidden="true">·</span>
      <span>在线发表 {{ paper.published }}</span>
    </div>
    <h2 class="entry-title">
      <a :href="doiUrl" target="_blank" rel="noopener noreferrer" v-html="highlightText(paper.title, tokens)"></a>
    </h2>
    <p v-if="fit" class="entry-fit" :class="`is-${fit.tone}`">
      <span class="fit-score">偏好匹配 {{ fit.match }}%</span>
      <span class="fit-reason">{{ fit.reason }}</span>
    </p>

    <template v-if="paper.poolOnly">
      <div class="entry-line entry-abstract">
        <span class="entry-label is-method">摘要</span>
        <div class="entry-text">
          <span class="abstract-text" :class="{ 'is-expanded': expanded }" v-html="highlightText(shownAbstract, tokens)"></span>
          <div class="abstract-actions">
            <button
              v-if="longAbstract"
              type="button"
              class="text-btn"
              data-action="toggle-abstract"
              :data-paper-id="paper.id"
              :aria-expanded="expanded ? 'true' : 'false'"
              @click="reading.toggleAbstract(paper.id)"
            >{{ expanded ? "收起" : "显示全部" }}</button>
            <button
              type="button"
              class="text-btn"
              data-action="toggle-language"
              :data-paper-id="paper.id"
              :disabled="translating"
              @click="reading.translateAbstract(paper.id)"
            >{{ translating ? "翻译中…" : (showChinese ? "英文原文" : "中文") }}</button>
          </div>
        </div>
      </div>
    </template>
    <template v-else>
      <p class="entry-line">
        <span class="entry-label is-method">方法</span>
        <span class="entry-text" v-html="highlightText(paper.method, tokens)"></span>
      </p>
      <p class="entry-line">
        <span class="entry-label is-contribution">贡献</span>
        <span class="entry-text" v-html="highlightText(paper.contribution, tokens)"></span>
      </p>
    </template>

    <div class="entry-foot">
      <div class="entry-resources">
        <template v-for="(link, index) in links" :key="index">
          <a :href="link.url" target="_blank" rel="noopener noreferrer" v-html="highlightText(link.label, tokens)"></a>
        </template>
        <button
          v-if="localPdf"
          type="button"
          class="text-btn"
          data-action="open-local-pdf"
          :data-paper-id="paper.id"
          @click="pdf.open(paper.id)"
        >打开 PDF</button>
        <a
          v-else-if="remotePdfUrl"
          class="pdf-link"
          :href="remotePdfUrl"
          target="_blank"
          rel="noopener noreferrer"
        >开放获取 PDF ↗</a>
        <span class="doi-link">DOI：<a :href="doiUrl" target="_blank" rel="noopener noreferrer" v-html="highlightText(paper.doi, tokens)"></a></span>
      </div>
      <div v-if="tags.length" class="entry-tags">
        主题：<span v-html="tags.map((tag) => highlightText(tag, tokens)).join('、')"></span>
      </div>
    </div>

    <div class="entry-rate" role="group" :aria-label="`对《${shortTitleOf(paper)}》的兴趣程度`">
      <button
        v-for="level in [1, 2, 3, 4, 5]"
        :key="level"
        type="button"
        class="rate-btn"
        :class="`rate-${level}`"
        :data-paper-id="paper.id"
        :data-rating="level"
        :aria-pressed="currentRating === level ? 'true' : 'false'"
        :aria-label="ratingAriaLabel(level)"
        :title="ratingTitle(level)"
        @click="preferences.submitRating(paper.id, level)"
      >{{ RATE_BUTTON_LABELS[level] }}</button>
      <button
        type="button"
        class="fav-btn"
        :class="{ 'is-favorite': favorite }"
        :data-favorite-id="paper.id"
        :aria-pressed="favorite ? 'true' : 'false'"
        :title="favorite ? '移出收藏夹' : '收藏'"
        @click="favorites.toggleFavorite(paper.id, !favorite)"
      >{{ favorite ? "★ 已收藏" : "☆ 收藏" }}</button>
    </div>

    <FavoriteTools v-if="favoriteTools && favorite" :paper="paper" :favorite="favorite" />
  </article>
</template>
