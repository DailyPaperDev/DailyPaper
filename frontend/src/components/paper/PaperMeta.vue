<script setup lang="ts">
import { highlightText } from "../../domain";
import type { Paper } from "../../types/api";

defineProps<{ paper: Paper; tokens: string[] }>();
</script>

<template>
  <div class="entry-meta">
    <span class="entry-journal" v-html="highlightText(paper.journal, tokens)"></span>
    <span class="entry-sep" aria-hidden="true">·</span>
    <span>在线发表 {{ paper.published }}</span>
  </div>
</template>
