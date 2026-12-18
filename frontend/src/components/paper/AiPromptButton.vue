<script setup lang="ts">
import { useFavoritesStore } from "../../stores/favorites";

defineProps<{ paperId: string }>();
const favorites = useFavoritesStore();
</script>

<template>
  <button
    type="button"
    class="text-btn"
    data-action="copy-ai-prompt"
    :data-paper-id="paperId"
    @click="favorites.copyAiPrompt(paperId)"
  >复制解读提示词</button>
</template>
