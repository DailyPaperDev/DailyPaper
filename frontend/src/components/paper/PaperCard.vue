<script setup lang="ts">
import { computed } from "vue";
import { computeFit, highlightText } from "../../domain";
import { useContentStore } from "../../stores/content";
import type { Paper } from "../../types/api";
import FavoriteTools from "./FavoriteTools.vue";
import PaperAbstract from "./PaperAbstract.vue";
import PaperFitLine from "./PaperFitLine.vue";
import PaperMeta from "./PaperMeta.vue";
import PaperRatingBar from "./PaperRatingBar.vue";
import PaperResources from "./PaperResources.vue";
import PaperSummary from "./PaperSummary.vue";

const props = withDefaults(defineProps<{
  paper: Paper;
  tokens?: string[];
  favoriteTools?: boolean;
}>(), {
  tokens: () => [],
  favoriteTools: false,
});
const content = useContentStore();
const currentRating = computed<number | null>(() => content.feedback?.ratings[props.paper.id] || null);
const favorite = computed(() => content.favoriteRecord(props.paper.id));
const doiUrl = computed(() => `https://doi.org/${props.paper.doi}`);
const fit = computed(() => {
  if (!content.data) return null;
  return computeFit(props.paper, currentRating.value, {
    recommendation: content.data.recommendation,
    papers: content.data.papers,
    ratingsLabels: content.data.feedback.ratingsLabels,
  });
});
</script>

<template>
  <article class="paper-entry" :data-paper-id="paper.id">
    <PaperMeta :paper="paper" :tokens="tokens" />
    <h2 class="entry-title">
      <a :href="doiUrl" target="_blank" rel="noopener noreferrer" v-html="highlightText(paper.title, tokens)"></a>
    </h2>
    <PaperFitLine :fit="fit" />
    <PaperAbstract v-if="paper.poolOnly" :paper="paper" :tokens="tokens" />
    <PaperSummary v-else :paper="paper" :tokens="tokens" />
    <PaperResources :paper="paper" :tokens="tokens" />
    <PaperRatingBar :paper="paper" />
    <FavoriteTools v-if="favoriteTools && favorite" :paper="paper" :favorite="favorite" />
  </article>
</template>
