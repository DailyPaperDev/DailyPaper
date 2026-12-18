<script setup lang="ts">
import PaperCard from "../paper/PaperCard.vue";
import type { Paper } from "../../types/api";

withDefaults(defineProps<{
  papers: Paper[];
  tokens?: string[];
  favoriteTools?: boolean;
}>(), {
  tokens: () => [],
  favoriteTools: false,
});
</script>

<template>
  <section class="paper-list" aria-live="polite">
    <PaperCard
      v-for="paper in papers"
      :key="paper.id"
      :paper="paper"
      :tokens="tokens"
      :favorite-tools="favoriteTools"
    />
  </section>
</template>
