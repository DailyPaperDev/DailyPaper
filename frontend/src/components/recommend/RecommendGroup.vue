<script setup lang="ts">
import PaperList from "../common/PaperList.vue";
import type { Paper } from "../../types/api";

defineProps<{ title: string; papers: Paper[] }>();
</script>

<template>
  <section class="recommend-group">
    <h3 class="rec-group-title">{{ title }}</h3>
    <PaperList :papers="papers" />
  </section>
</template>
