<script setup lang="ts">
import { computed } from "vue";
import { highlightText } from "../../domain";
import type { Paper } from "../../types/api";

const props = defineProps<{ paper: Paper; tokens: string[] }>();
const tags = computed(() => (props.paper.tags || []).slice(0, 4));
const links = computed(() => props.paper.links || []);
const doiUrl = computed(() => `https://doi.org/${props.paper.doi}`);
</script>

<template>
  <div class="entry-foot">
    <div class="entry-resources">
      <template v-for="(link, index) in links" :key="index">
        <a :href="link.url" target="_blank" rel="noopener noreferrer" v-html="highlightText(link.label, tokens)"></a>
      </template>
      <span class="doi-link">DOI：<a :href="doiUrl" target="_blank" rel="noopener noreferrer" v-html="highlightText(paper.doi, tokens)"></a></span>
    </div>
    <div v-if="tags.length" class="entry-tags">
      主题：<span v-html="tags.map((tag) => highlightText(tag, tokens)).join('、')"></span>
    </div>
  </div>
</template>
