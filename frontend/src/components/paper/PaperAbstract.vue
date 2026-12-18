<script setup lang="ts">
import { computed } from "vue";
import { highlightText } from "../../domain";
import { useReadingStore } from "../../stores/reading";
import type { Paper } from "../../types/api";

const props = defineProps<{ paper: Paper; tokens: string[] }>();
const reading = useReadingStore();

const originalAbstract = computed(() => props.paper.abstract || props.paper.method || "");
const showChinese = computed(() => reading.chineseView.has(props.paper.id) && Boolean(props.paper.abstractZh));
const shownAbstract = computed(() => showChinese.value ? props.paper.abstractZh : originalAbstract.value);
const expanded = computed(() => reading.expandedAbstracts.has(props.paper.id));
const longAbstract = computed(() => (
  originalAbstract.value.length > 360 || (props.paper.abstractZh || "").length > 360
));
const translating = computed(() => reading.translatingIds.has(props.paper.id));
</script>

<template>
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
