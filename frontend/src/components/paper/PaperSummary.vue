<script setup lang="ts">
import { highlightText } from "../../domain";
import type { Paper } from "../../types/api";

defineProps<{ paper: Paper; tokens: string[] }>();
</script>

<template>
  <p class="entry-line">
    <span class="entry-label is-method">方法</span>
    <span class="entry-text" v-html="highlightText(paper.method, tokens)"></span>
  </p>
  <p class="entry-line">
    <span class="entry-label is-contribution">贡献</span>
    <span class="entry-text" v-html="highlightText(paper.contribution, tokens)"></span>
  </p>
</template>
