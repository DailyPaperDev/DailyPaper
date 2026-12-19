<script setup lang="ts">
import { computed } from "vue";
import {
  RATE_BUTTON_LABELS,
  computeFit,
  highlightText,
  shortTitleOf,
} from "../../domain";
import { insightPoints } from "../../domain/insights";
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

const translationEnabled = computed<boolean>(() => content.aiFeatures.translation);
const insightsEnabled = computed<boolean>(() => content.aiFeatures.insights);
const currentRating = computed<number | null>(() => content.ratingOf(props.paper.id));
const favorite = computed(() => content.favoriteRecord(props.paper.id));
const labels = computed(() => content.ratingsLabels || {});
const doiUrl = computed(() => `https://doi.org/${props.paper.doi}`);
const supplementUrl = computed(() => props.paper.supplementaryUrl || doiUrl.value);
const tags = computed(() => (props.paper.tags || []).slice(0, 4));
const links = computed(() => props.paper.links || []);
const localPdf = computed(() => pdf.localPdf(props.paper.id));
const remotePdfUrl = computed(() => props.paper.pdfUrl || props.paper.oaUrl || "");
const fit = computed(() => {
  if (!content.ready) return null;
  return computeFit(props.paper, currentRating.value, {
    recommendation: content.recommendation,
    papers: Object.values(content.papersById),
    ratingsLabels: content.ratingsLabels,
  });
});

// Unified card fields: every paper shows 摘要 / 方法 / 贡献 in the same order.
// Missing data uses one consistent placeholder instead of a different card layout.
const abstractText = computed(() => props.paper.abstract || "");
const methodText = computed(() => props.paper.method || "");
const contributionText = computed(() => props.paper.contribution || "");
const methodPoints = computed(() => insightPoints(methodText.value));
const contributionPoints = computed(() => insightPoints(contributionText.value));
const showChinese = computed(() => (
  translationEnabled.value
  && reading.showChinese(props.paper.id)
  && Boolean(props.paper.abstractZh)
));
const shownAbstract = computed(() => showChinese.value ? (props.paper.abstractZh || "") : abstractText.value);
const expanded = computed(() => reading.isExpanded(props.paper.id, "abstract"));
const longAbstract = computed(() => reading.isLong(shownAbstract.value) || reading.isLong(abstractText.value));
const translating = computed(() => reading.translatingIds.has(props.paper.id));
const generatingMethod = computed(() => reading.isGeneratingInsight(props.paper.id, "method"));
const generatingContribution = computed(() => reading.isGeneratingInsight(props.paper.id, "contribution"));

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
    <div v-if="fit && fit.dimensions.length" class="fit-dimensions" aria-label="推荐依据">
      <span
        v-for="dimension in fit.dimensions"
        :key="dimension.key"
        class="fit-dimension"
        :class="`is-${dimension.tone}`"
        :title="dimension.note || dimension.label"
      >
        <span class="fit-dim-label">{{ dimension.label }}</span>
        <strong>{{ dimension.percent }}%</strong>
      </span>
    </div>

    <div class="entry-line entry-abstract">
      <span class="entry-label is-method">摘要</span>
      <div class="entry-text">
        <span
          v-if="shownAbstract"
          class="abstract-text"
          :class="{ 'is-expanded': expanded }"
          v-html="highlightText(shownAbstract, tokens)"
        ></span>
        <span v-else class="entry-placeholder">暂无公开摘要，可查看下方方法与贡献</span>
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
            v-if="abstractText && translationEnabled"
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

    <div v-if="insightsEnabled" class="entry-line">
      <span class="entry-label is-method">方法</span>
      <div class="entry-text">
        <ul
          v-if="methodPoints.length"
          class="insight-points"
          :class="{ 'is-expanded': reading.isExpanded(paper.id, 'method') }"
        >
          <li v-for="(point, pointIndex) in methodPoints" :key="pointIndex" v-html="highlightText(point, tokens)"></li>
        </ul>
        <span v-else class="entry-placeholder">尚未精编，暂无结构化方法说明</span>
        <div v-if="reading.isLong(methodText) || !methodText || paper.methodGeneratedAt" class="abstract-actions">
          <button
            v-if="reading.isLong(methodText)"
            type="button"
            class="text-btn"
            data-action="toggle-field"
            data-field="method"
            :data-paper-id="paper.id"
            :aria-expanded="reading.isExpanded(paper.id, 'method') ? 'true' : 'false'"
            @click="reading.toggleField(paper.id, 'method')"
          >{{ reading.isExpanded(paper.id, "method") ? "收起" : "显示全部" }}</button>
          <button
            v-if="!methodText"
            type="button"
            class="text-btn"
            data-action="generate-insight"
            data-field="method"
            :data-paper-id="paper.id"
            :disabled="generatingMethod"
            @click="reading.generateInsight(paper.id, 'method')"
          >{{ generatingMethod ? "生成中…" : "AI 生成方法解读" }}</button>
          <span
            v-if="paper.methodGeneratedAt"
            class="insight-note"
            :title="paper.insightModel ? `由 ${paper.insightModel} 根据论文全文生成，仅供参考` : '由 AI 根据论文全文生成，仅供参考'"
          >AI 生成 · 仅供参考</span>
        </div>
      </div>
    </div>

    <div v-if="insightsEnabled" class="entry-line">
      <span class="entry-label is-contribution">贡献</span>
      <div class="entry-text">
        <ul
          v-if="contributionPoints.length"
          class="insight-points"
          :class="{ 'is-expanded': reading.isExpanded(paper.id, 'contribution') }"
        >
          <li v-for="(point, pointIndex) in contributionPoints" :key="pointIndex" v-html="highlightText(point, tokens)"></li>
        </ul>
        <span v-else class="entry-placeholder">尚未精编，暂无结构化贡献说明</span>
        <div v-if="reading.isLong(contributionText) || !contributionText || paper.contributionGeneratedAt" class="abstract-actions">
          <button
            v-if="reading.isLong(contributionText)"
            type="button"
            class="text-btn"
            data-action="toggle-field"
            data-field="contribution"
            :data-paper-id="paper.id"
            :aria-expanded="reading.isExpanded(paper.id, 'contribution') ? 'true' : 'false'"
            @click="reading.toggleField(paper.id, 'contribution')"
          >{{ reading.isExpanded(paper.id, "contribution") ? "收起" : "显示全部" }}</button>
          <button
            v-if="!contributionText"
            type="button"
            class="text-btn"
            data-action="generate-insight"
            data-field="contribution"
            :data-paper-id="paper.id"
            :disabled="generatingContribution"
            @click="reading.generateInsight(paper.id, 'contribution')"
          >{{ generatingContribution ? "生成中…" : "AI 生成贡献解读" }}</button>
          <span
            v-if="paper.contributionGeneratedAt"
            class="insight-note"
            :title="paper.insightModel ? `由 ${paper.insightModel} 根据论文全文生成，仅供参考` : '由 AI 根据论文全文生成，仅供参考'"
          >AI 生成 · 仅供参考</span>
        </div>
      </div>
    </div>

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
        <div class="doi-stack">
          <span class="doi-link">DOI：<a :href="doiUrl" target="_blank" rel="noopener noreferrer" v-html="highlightText(paper.doi, tokens)"></a></span>
          <a
            class="supplement-link"
            :href="supplementUrl"
            target="_blank"
            rel="noopener noreferrer"
            :title="paper.supplementaryUrl ? '打开论文补充材料' : '前往出版商页面查找补充材料'"
          >补充材料 ↗</a>
        </div>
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
