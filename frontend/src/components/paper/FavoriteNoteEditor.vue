<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useFavoritesStore } from "../../stores/favorites";
import type { Favorite, Paper } from "../../types/api";

const props = defineProps<{ paper: Paper; favorite: Favorite }>();
const favorites = useFavoritesStore();
const noteDraft = ref(props.favorite.note || "");
const noteId = computed(() => `favorite-note-${props.paper.id.replace(/[^a-zA-Z0-9_-]/g, "")}`);

watch(() => props.favorite.note, (note) => {
  if ((note || "") !== noteDraft.value) noteDraft.value = note || "";
});
</script>

<template>
  <label class="fav-note-label" :for="noteId">笔记</label>
  <textarea
    :id="noteId"
    v-model="noteDraft"
    class="favorite-note"
    :data-note-for="paper.id"
    rows="3"
    placeholder="记下要精读的问题，或把 PDF 交给 AI 后得到的解读粘贴在这里…"
  ></textarea>
  <div class="favorite-note-actions">
    <button
      type="button"
      class="text-btn"
      data-action="save-note"
      :data-paper-id="paper.id"
      @click="favorites.saveFavoriteNote(paper.id, noteDraft)"
    >保存笔记</button>
  </div>
</template>
