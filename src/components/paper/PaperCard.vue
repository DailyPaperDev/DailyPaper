<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useRouter } from "vue-router";
import {
  RATE_BUTTON_LABELS,
  computeFit,
  highlightText,
  iconSvg,
  shortTitleOf,
} from "../../domain";
import { useResourceGroupPopover } from "../../composables/useResourceGroupPopover";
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

const router = useRouter();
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
const tags = computed(() => (props.paper.tags || [])
  .map((tag) => String(tag || "").trim())
  .filter(Boolean)
  .slice(0, 4));

const {
  resourceGroups,
  openGroupKey,
  groupPanelStyle,
  groupPanelId,
  groupButtonId,
  closeGroup,
  onGroupPointerEnter,
  onGroupPointerLeave,
  toggleGroup,
  onGroupFocusIn,
  onGroupFocusOut,
  onGroupEscape,
} = useResourceGroupPopover(
  () => props.paper.id,
  () => props.paper.links,
);

function openKeyword(tag: string): void {
  void router.push({ name: "daily", query: { keyword: tag } });
}

function openJournal(): void {
  const journal = props.paper.journal.trim();
  if (!journal) return;
  void router.push({ name: "daily", query: { journal } });
}

function openPublishedDate(): void {
  const published = props.paper.published.trim();
  if (!published) return;
  void router.push({ name: "daily", query: { published } });
}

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

const ratingExpanded = ref(false);
const hasRating = computed(() => currentRating.value !== null);
const ratingCollapsed = computed(() => hasRating.value && !ratingExpanded.value);
let lastRatePointerDownAt = 0;

watch(currentRating, () => {
  ratingExpanded.value = false;
});

function ratingAriaLabel(level: number): string {
  return `将《${shortTitleOf(props.paper)}》的兴趣评为 ${level} 档：${labels.value[String(level)] || ""}`;
}

function ratingTitle(level: number): string {
  const base = `${level} 档 · ${labels.value[String(level)] || ""}`;
  if (currentRating.value !== level) return base;
  if (ratingCollapsed.value) {
    return `${base}（点击展开并重选；再次点击取消）`;
  }
  return `${base}（再次点击取消）`;
}

function onRatePointerEnter(event: PointerEvent): void {
  if (event.pointerType === "mouse" && hasRating.value) {
    ratingExpanded.value = true;
  }
}

function onRatePointerLeave(event: PointerEvent): void {
  if (event.pointerType !== "mouse") return;
  const active = document.activeElement;
  if (
    active instanceof HTMLElement
    && active.matches(":focus-visible")
    && (event.currentTarget as HTMLElement).contains(active)
  ) {
    return;
  }
  ratingExpanded.value = false;
}

function onRatePointerDown(): void {
  lastRatePointerDownAt = Date.now();
}

function onRateFocusIn(event: FocusEvent): void {
  const target = event.target;
  if (!hasRating.value || !(target instanceof HTMLElement)) return;
  if (Date.now() - lastRatePointerDownAt < 500) return;
  if (target.matches(":focus-visible")) {
    ratingExpanded.value = true;
  }
}

function onRateFocusOut(event: FocusEvent): void {
  const next = event.relatedTarget;
  if (!(next instanceof Node) || !(event.currentTarget as HTMLElement).contains(next)) {
    ratingExpanded.value = false;
  }
}

function onRateKeydown(event: KeyboardEvent): void {
  if (event.key !== "Escape" || !hasRating.value) return;
  ratingExpanded.value = false;
  const selected = (event.currentTarget as HTMLElement)
    .querySelector<HTMLElement>(".rate-btn[aria-pressed='true']");
  selected?.focus();
}

async function onRateClick(level: number): Promise<void> {
  if (preferences.saving) return;
  if (currentRating.value !== null && !ratingExpanded.value && currentRating.value === level) {
    // Touch has no hover: first tap expands the collapsed rating for reselection.
    ratingExpanded.value = true;
    return;
  }
  await preferences.submitRating(props.paper.id, level);
  ratingExpanded.value = false;
}
</script>

<template>
  <article class="paper-entry" :data-paper-id="paper.id">
    <div class="entry-head">
      <div class="entry-meta">
        <button
          v-if="paper.journal.trim()"
          type="button"
          class="entry-journal entry-link is-journal"
          data-action="aggregate-journal"
          :data-journal="paper.journal"
          :data-tooltip="`按期刊筛选：${paper.journal}`"
          :aria-label="`按期刊筛选：${paper.journal}`"
          @click="openJournal"
        ><span v-html="highlightText(paper.journal, tokens)"></span></button>
        <span v-else class="entry-journal">—</span>
        <span class="entry-sep" aria-hidden="true">·</span>
        <button
          v-if="paper.published.trim()"
          type="button"
          class="entry-date entry-link is-date"
          data-action="aggregate-published"
          :data-published="paper.published"
          :data-tooltip="`按日期筛选：${paper.published}`"
          :aria-label="`按日期筛选：${paper.published}`"
          @click="openPublishedDate"
        >{{ paper.published }}</button>
        <span v-else class="entry-date">—</span>
      </div>
      <div v-if="tags.length" class="entry-tags" role="group" aria-label="主题关键词">
        <template v-for="(tag, index) in tags" :key="`${tag}-${index}`">
          <span v-if="index" class="entry-tag-sep" aria-hidden="true">·</span>
          <button
            type="button"
            class="entry-tag-btn"
            data-action="aggregate-keyword"
            :data-keyword="tag"
            :data-tooltip="`聚合关键词“${tag}”的相关论文`"
            :aria-label="`聚合关键词“${tag}”的相关论文`"
            @click="openKeyword(tag)"
          ><span v-html="highlightText(tag, tokens)"></span></button>
        </template>
      </div>
    </div>
    <h2 class="entry-title">
      <a
        :href="doiUrl"
        target="_blank"
        rel="noopener noreferrer"
        :data-tooltip="`在 DOI 打开：${paper.doi}`"
      >
        <span v-html="highlightText(paper.title, tokens)"></span>
        <span class="title-external-icon icon-svg" aria-hidden="true" v-html="iconSvg('external-link')"></span>
      </a>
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
        <span v-else class="entry-placeholder">—</span>
        <div v-if="longAbstract || (abstractText && translationEnabled)" class="abstract-actions">
          <button
            v-if="longAbstract"
            type="button"
            class="icon-btn icon-color-action"
            data-action="toggle-abstract"
            :data-paper-id="paper.id"
            :data-tooltip="expanded ? '收起摘要' : '显示全部摘要'"
            :aria-label="expanded ? '收起摘要' : '显示全部摘要'"
            :aria-expanded="expanded ? 'true' : 'false'"
            @click="reading.toggleAbstract(paper.id)"
          >
            <span
              class="icon-svg"
              :class="{ 'is-expanded': expanded }"
              aria-hidden="true"
              v-html="iconSvg('chevron-down')"
            ></span>
          </button>
          <button
            v-if="abstractText && translationEnabled"
            type="button"
            class="icon-btn icon-color-language"
            :class="{ 'is-active': showChinese }"
            data-action="toggle-language"
            :data-paper-id="paper.id"
            :disabled="translating"
            :data-tooltip="translating ? '正在翻译摘要…' : (showChinese ? '显示英文原文' : '显示中文译文')"
            :aria-label="translating ? '正在翻译摘要…' : (showChinese ? '显示英文原文' : '显示中文译文')"
            :aria-pressed="showChinese ? 'true' : 'false'"
            @click="reading.translateAbstract(paper.id)"
          >
            <span
              class="icon-svg"
              :class="{ 'is-spinning': translating }"
              aria-hidden="true"
              v-html="iconSvg(translating ? 'loader-circle' : 'languages')"
            ></span>
          </button>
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
        <span v-else class="entry-placeholder">—</span>
        <div v-if="reading.isLong(methodText) || !methodText || paper.methodGeneratedAt" class="abstract-actions">
          <button
            v-if="reading.isLong(methodText)"
            type="button"
            class="icon-btn icon-color-action"
            data-action="toggle-field"
            data-field="method"
            :data-paper-id="paper.id"
            :data-tooltip="reading.isExpanded(paper.id, 'method') ? '收起方法要点' : '显示全部方法要点'"
            :aria-label="reading.isExpanded(paper.id, 'method') ? '收起方法要点' : '显示全部方法要点'"
            :aria-expanded="reading.isExpanded(paper.id, 'method') ? 'true' : 'false'"
            @click="reading.toggleField(paper.id, 'method')"
          >
            <span
              class="icon-svg"
              :class="{ 'is-expanded': reading.isExpanded(paper.id, 'method') }"
              aria-hidden="true"
              v-html="iconSvg('chevron-down')"
            ></span>
          </button>
          <button
            v-if="!methodText"
            type="button"
            class="icon-btn icon-color-insight"
            data-action="generate-insight"
            data-field="method"
            :data-paper-id="paper.id"
            :disabled="generatingMethod"
            :data-tooltip="generatingMethod ? '正在生成方法解读…' : 'AI 生成方法解读'"
            :aria-label="generatingMethod ? '正在生成方法解读…' : 'AI 生成方法解读'"
            @click="reading.generateInsight(paper.id, 'method')"
          >
            <span
              class="icon-svg"
              :class="{ 'is-spinning': generatingMethod }"
              aria-hidden="true"
              v-html="iconSvg(generatingMethod ? 'loader-circle' : 'sparkles')"
            ></span>
          </button>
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
        <span v-else class="entry-placeholder">—</span>
        <div v-if="reading.isLong(contributionText) || !contributionText || paper.contributionGeneratedAt" class="abstract-actions">
          <button
            v-if="reading.isLong(contributionText)"
            type="button"
            class="icon-btn icon-color-action"
            data-action="toggle-field"
            data-field="contribution"
            :data-paper-id="paper.id"
            :data-tooltip="reading.isExpanded(paper.id, 'contribution') ? '收起贡献要点' : '显示全部贡献要点'"
            :aria-label="reading.isExpanded(paper.id, 'contribution') ? '收起贡献要点' : '显示全部贡献要点'"
            :aria-expanded="reading.isExpanded(paper.id, 'contribution') ? 'true' : 'false'"
            @click="reading.toggleField(paper.id, 'contribution')"
          >
            <span
              class="icon-svg"
              :class="{ 'is-expanded': reading.isExpanded(paper.id, 'contribution') }"
              aria-hidden="true"
              v-html="iconSvg('chevron-down')"
            ></span>
          </button>
          <button
            v-if="!contributionText"
            type="button"
            class="icon-btn icon-color-insight"
            data-action="generate-insight"
            data-field="contribution"
            :data-paper-id="paper.id"
            :disabled="generatingContribution"
            :data-tooltip="generatingContribution ? '正在生成贡献解读…' : 'AI 生成贡献解读'"
            :aria-label="generatingContribution ? '正在生成贡献解读…' : 'AI 生成贡献解读'"
            @click="reading.generateInsight(paper.id, 'contribution')"
          >
            <span
              class="icon-svg"
              :class="{ 'is-spinning': generatingContribution }"
              aria-hidden="true"
              v-html="iconSvg(generatingContribution ? 'loader-circle' : 'sparkles')"
            ></span>
          </button>
        </div>
      </div>
    </div>

    <div class="entry-actions">
      <div
        class="entry-rate"
        :class="{ 'is-collapsed': ratingCollapsed }"
        role="group"
        :aria-label="`对《${shortTitleOf(paper)}》的兴趣程度`"
        @pointerdown="onRatePointerDown"
        @pointerenter="onRatePointerEnter"
        @pointerleave="onRatePointerLeave"
        @focusin="onRateFocusIn"
        @focusout="onRateFocusOut"
        @keydown="onRateKeydown"
      >
        <div class="rate-options">
          <button
            v-for="level in [1, 2, 3, 4, 5]"
            :key="level"
            type="button"
            class="rate-btn"
            :class="[`rate-${level}`, { 'is-hidden-option': ratingCollapsed && currentRating !== level }]"
            :data-paper-id="paper.id"
            :data-rating="level"
            :tabindex="ratingCollapsed && currentRating !== level ? -1 : 0"
            :aria-hidden="ratingCollapsed && currentRating !== level ? 'true' : undefined"
            :aria-pressed="currentRating === level ? 'true' : 'false'"
            :aria-expanded="currentRating === level ? (ratingCollapsed ? 'false' : 'true') : undefined"
            :aria-label="ratingAriaLabel(level)"
            :title="ratingTitle(level)"
            @click="onRateClick(level)"
          >{{ RATE_BUTTON_LABELS[level] }}</button>
        </div>
      </div>

      <div class="entry-tools" role="group" aria-label="论文资源与操作">
        <button
          v-if="localPdf"
          type="button"
          class="icon-btn icon-color-pdf"
          data-action="open-local-pdf"
          :data-paper-id="paper.id"
          data-tooltip="打开本地 PDF"
          aria-label="打开本地 PDF"
          @click="pdf.open(paper.id)"
        >
          <span class="icon-svg" aria-hidden="true" v-html="iconSvg('file-pdf')"></span>
        </button>
        <a
          v-else-if="remotePdfUrl"
          class="icon-btn icon-color-pdf"
          data-action="open-remote-pdf"
          :href="remotePdfUrl"
          target="_blank"
          rel="noopener noreferrer"
          data-tooltip="打开开放获取 PDF（新窗口）"
          aria-label="打开开放获取 PDF（新窗口）"
        >
          <span class="icon-svg" aria-hidden="true" v-html="iconSvg('file-pdf')"></span>
        </a>
        <template v-for="group in resourceGroups" :key="group.key">
          <a
            v-if="group.links.length === 1"
            class="icon-btn"
            :class="`icon-color-${group.color}`"
            data-action="open-resource"
            :href="group.links[0].url"
            target="_blank"
            rel="noopener noreferrer"
            :data-tooltip="group.links[0].tooltip"
            :aria-label="group.links[0].tooltip"
          >
            <span v-if="group.icon" class="icon-svg" aria-hidden="true" v-html="iconSvg(group.icon)"></span>
            <span v-else class="icon-badge" aria-hidden="true">{{ group.badge }}</span>
          </a>
          <div
            v-else
            class="resource-group"
            :class="{ 'is-open': openGroupKey === group.key }"
            @pointerenter="onGroupPointerEnter(group.key, $event)"
            @pointerleave="onGroupPointerLeave(group.key)"
            @focusin="onGroupFocusIn(group.key, $event)"
            @focusout="onGroupFocusOut(group.key, $event)"
            @keydown.esc.stop.prevent="onGroupEscape(group.key)"
          >
            <button
              :id="groupButtonId(group.key)"
              type="button"
              class="icon-btn resource-group-btn"
              :class="`icon-color-${group.color}`"
              data-action="open-resource-group"
              :data-paper-id="paper.id"
              :data-resource-group="group.key"
              :aria-label="`${group.typeLabel}，${group.links.length} 个链接`"
              :aria-expanded="openGroupKey === group.key ? 'true' : 'false'"
              :aria-controls="groupPanelId(group.key)"
              @click="toggleGroup(group.key, $event)"
            >
              <span v-if="group.icon" class="icon-svg" aria-hidden="true" v-html="iconSvg(group.icon)"></span>
              <span v-else class="icon-badge" aria-hidden="true">{{ group.badge }}</span>
              <span class="resource-count-badge" aria-hidden="true">{{ group.links.length }}</span>
            </button>
            <div
              v-if="openGroupKey === group.key"
              :id="groupPanelId(group.key)"
              class="resource-panel"
              role="group"
              :aria-label="`${group.typeLabel}链接`"
              :style="groupPanelStyle"
            >
              <p class="resource-panel-title">{{ group.typeLabel }} · {{ group.links.length }} 个链接</p>
              <a
                v-for="link in group.links"
                :key="link.key"
                class="resource-panel-link"
                :href="link.url"
                target="_blank"
                rel="noopener noreferrer"
                :aria-label="`${link.tooltip}（新窗口）`"
                @click="closeGroup(false)"
              >
                <span class="resource-panel-label">{{ link.label }}</span>
                <span v-if="link.pathLabel !== link.label" class="resource-panel-url">{{ link.pathLabel }}</span>
              </a>
            </div>
          </div>
        </template>
        <a
          v-if="paper.supplementaryUrl"
          class="icon-btn icon-color-supplement"
          data-action="open-supplement"
          :href="paper.supplementaryUrl"
          target="_blank"
          rel="noopener noreferrer"
          data-tooltip="打开补充材料（新窗口）"
          aria-label="打开补充材料（新窗口）"
        >
          <span class="icon-badge" aria-hidden="true">附</span>
        </a>
        <button
          type="button"
          class="icon-btn fav-btn"
          :class="{ 'is-favorite': favorite }"
          :data-favorite-id="paper.id"
          :aria-pressed="favorite ? 'true' : 'false'"
          :data-tooltip="favorite ? '取消收藏' : '收藏'"
          :aria-label="favorite ? '取消收藏' : '收藏'"
          @click="favorites.toggleFavorite(paper.id, !favorite)"
        >
          <span class="icon-svg" aria-hidden="true" v-html="iconSvg('star')"></span>
        </button>
      </div>
    </div>

    <FavoriteTools v-if="favoriteTools && favorite" :paper="paper" :favorite="favorite" />
  </article>
</template>
