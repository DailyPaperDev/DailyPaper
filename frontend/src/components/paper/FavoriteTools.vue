<script setup lang="ts">
import AiPromptButton from "./AiPromptButton.vue";
import FavoriteNoteEditor from "./FavoriteNoteEditor.vue";
import PdfLookupAction from "./PdfLookupAction.vue";
import type { Favorite, Paper } from "../../types/api";

defineProps<{ paper: Paper; favorite: Favorite }>();
</script>

<template>
  <div class="favorite-tools">
    <div class="favorite-tool-row">
      <PdfLookupAction :paper="paper" />
      <AiPromptButton :paper-id="paper.id" />
    </div>
    <FavoriteNoteEditor :paper="paper" :favorite="favorite" />
  </div>
</template>
