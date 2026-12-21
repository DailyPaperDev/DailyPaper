<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useRouter } from "vue-router";
import {
  RATE_BUTTON_LABELS,
  compactUrl,
  computeFit,
  highlightText,
  iconSvg,
  resolveResourceIcon,
  shortTitleOf,
} from "../../domain";
import type { IconName, ResourceColorKey, ResourceIconInfo } from "../../domain";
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

interface ResourceLinkView extends ResourceIconInfo {
  key: string;
  url: string;
  pathLabel: string;
}
interface ResourceGroupView {
  key: string;
  icon: IconName | null;
  badge: string;
  color: ResourceColorKey;
  typeLabel: string;
  links: ResourceLinkView[];
}

const resourceGroups = computed<ResourceGroupView[]>(() => {
  const groups = new Map<string, ResourceGroupView>();
  for (const [index, link] of (props.paper.links || []).entries()) {
    const url = String(link?.url || "").trim();
    if (!url) continue;
    const info = resolveResourceIcon({ label: link.label, url });
    const key = info.icon ? `icon:${info.icon}` : `badge:${info.badge}`;
    let group = groups.get(key);
    if (!group) {
      group = {
        key,
        icon: info.icon,
        badge: info.badge,
        color: info.color,
        typeLabel: info.typeLabel,
        links: [],
      };
      groups.set(key, group);
    }
    group.links.push({
      ...info,
      key: `${url}-${index}`,
      url,
      pathLabel: compactUrl(url),
    });
  }
  return [...groups.values()];
});

const openGroupKey = ref<string | null>(null);
const pinnedGroupKey = ref<string | null>(null);
const groupPanelStyle = ref<Record<string, string>>({});
let groupCloseTimer: number | undefined;
let groupAnchor: DOMRect | null = null;
let suppressGroupFocusOpenUntil = 0;

function safeIdPart(value: string): string {
  return value.replace(/[^a-zA-Z0-9_-]/g, "-");
}

function groupPanelId(key: string): string {
  return `resource-panel-${safeIdPart(props.paper.id)}-${safeIdPart(key)}`;
}

function groupButtonId(key: string): string {
  return `resource-button-${safeIdPart(props.paper.id)}-${safeIdPart(key)}`;
}

function clearGroupCloseTimer(): void {
  if (groupCloseTimer !== undefined) {
    window.clearTimeout(groupCloseTimer);
    groupCloseTimer = undefined;
  }
}

function positionGroupPanel(key: string): void {
  const panel = document.getElementById(groupPanelId(key));
  const anchor = groupAnchor;
  if (!panel || !anchor) return;
  const width = panel.offsetWidth;
  const height = panel.offsetHeight;
  const margin = 10;
  const gap = 8;
  const left = Math.max(margin, Math.min(anchor.right - width, window.innerWidth - width - margin));
  let top = anchor.top - height - gap;
  if (top < margin) {
    top = Math.min(anchor.bottom + gap, Math.max(margin, window.innerHeight - height - margin));
  }
  groupPanelStyle.value = {
    left: `${Math.round(left)}px`,
    top: `${Math.round(top)}px`,
    visibility: "visible",
  };
}

async function openGroup(key: string, anchorEl: HTMLElement, pin = false): Promise<void> {
  clearGroupCloseTimer();
  if (pin) pinnedGroupKey.value = key;
  else if (pinnedGroupKey.value && pinnedGroupKey.value !== key) pinnedGroupKey.value = null;
  groupAnchor = anchorEl.getBoundingClientRect();
  if (openGroupKey.value !== key) {
    groupPanelStyle.value = { left: "0px", top: "0px", visibility: "hidden" };
    openGroupKey.value = key;
    await nextTick();
  }
  if (openGroupKey.value === key) positionGroupPanel(key);
}

function closeGroup(restoreFocus = false): void {
  clearGroupCloseTimer();
  const key = openGroupKey.value;
  openGroupKey.value = null;
  pinnedGroupKey.value = null;
  groupPanelStyle.value = {};
  groupAnchor = null;
  if (restoreFocus && key) {
    suppressGroupFocusOpenUntil = Date.now() + 400;
    window.requestAnimationFrame(() => {
      document.getElementById(groupButtonId(key))?.focus();
    });
  }
}

function groupWrapperFrom(event: Event): HTMLElement | null {
  return event.currentTarget instanceof HTMLElement ? event.currentTarget : null;
}

function onGroupPointerEnter(key: string, event: PointerEvent): void {
  if (event.pointerType === "touch") return;
  const wrapper = groupWrapperFrom(event);
  if (!wrapper) return;
  void openGroup(key, wrapper, pinnedGroupKey.value === key);
}

function onGroupPointerLeave(key: string): void {
  if (pinnedGroupKey.value === key) return;
  clearGroupCloseTimer();
  groupCloseTimer = window.setTimeout(() => {
    groupCloseTimer = undefined;
    if (openGroupKey.value === key && pinnedGroupKey.value !== key) {
      openGroupKey.value = null;
      groupPanelStyle.value = {};
      groupAnchor = null;
    }
  }, 150);
}

function toggleGroup(key: string, event: MouseEvent): void {
  const trigger = event.currentTarget;
  if (!(trigger instanceof HTMLElement)) return;
  const wrapper = trigger.closest<HTMLElement>(".resource-group");
  if (!wrapper) return;
  if (openGroupKey.value === key && pinnedGroupKey.value === key) {
    closeGroup(false);
    return;
  }
  void openGroup(key, wrapper, true);
}

function onGroupFocusIn(key: string, event: FocusEvent): void {
  if (Date.now() < suppressGroupFocusOpenUntil) return;
  const wrapper = groupWrapperFrom(event);
  const target = event.target;
  if (!wrapper || !(target instanceof HTMLElement)) return;
  if (target.matches(":focus-visible") && openGroupKey.value !== key) {
    void openGroup(key, wrapper, false);
  }
}

function onGroupFocusOut(key: string, event: FocusEvent): void {
  const wrapper = groupWrapperFrom(event);
  const next = event.relatedTarget;
  if (wrapper && next instanceof Node && wrapper.contains(next)) return;
  if (openGroupKey.value === key) closeGroup(false);
}

function onDocumentPointerDown(event: PointerEvent): void {
  const target = event.target;
  if (target instanceof Element && target.closest(".resource-group.is-open")) return;
  closeGroup(false);
}

function onGroupEscape(key: string): void {
  if (openGroupKey.value === key) closeGroup(true);
}

function onViewportChange(): void {
  if (openGroupKey.value) closeGroup(false);
}

function openKeyword(tag: string): void {
  void router.push({ name: "daily", query: { keyword: tag } });
}

watch(openGroupKey, (key) => {
  if (key) document.addEventListener("pointerdown", onDocumentPointerDown, true);
  else document.removeEventListener("pointerdown", onDocumentPointerDown, true);
});
watch(() => props.paper.id, () => closeGroup(false));

onMounted(() => {
  window.addEventListener("resize", onViewportChange);
  window.addEventListener("scroll", onViewportChange, true);
});
onBeforeUnmount(() => {
  window.removeEventListener("resize", onViewportChange);
  window.removeEventListener("scroll", onViewportChange, true);
  document.removeEventListener("pointerdown", onDocumentPointerDown, true);
  clearGroupCloseTimer();
});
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
        <span class="entry-journal" v-html="highlightText(paper.journal, tokens)"></span>
        <span class="entry-sep" aria-hidden="true">·</span>
        <span>在线发表 {{ paper.published }}</span>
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
        <span v-else class="entry-placeholder">暂无公开摘要，可查看下方方法与贡献</span>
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
        <span v-else class="entry-placeholder">尚未精编，暂无结构化方法说明</span>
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
          <span
            v-if="paper.contributionGeneratedAt"
            class="insight-note"
            :title="paper.insightModel ? `由 ${paper.insightModel} 根据论文全文生成，仅供参考` : '由 AI 根据论文全文生成，仅供参考'"
          >AI 生成 · 仅供参考</span>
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
