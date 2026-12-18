<script setup lang="ts">
import { computed } from "vue";
import EmptyState from "../layout/EmptyState.vue";
import { hiddenCountIn } from "../../domain";
import { useContentStore } from "../../stores/content";
import { useFavoritesStore } from "../../stores/favorites";
import { usePreferencesStore } from "../../stores/preferences";

const content = useContentStore();
const favorites = useFavoritesStore();
const preferences = usePreferencesStore();
const hiddenCount = computed(() => hiddenCountIn(favorites.all, content.feedback?.ratings || {}));
</script>

<template>
  <EmptyState v-if="!favorites.all.length" title="收藏夹还是空的。">
    <p>点“☆ 收藏”加入。</p>
  </EmptyState>
  <EmptyState
    v-else
    title="收藏的论文当前都被隐藏。"
    :action-label="`显示已隐藏的 ${hiddenCount} 篇`"
    action="show-hidden"
    @action="preferences.toggleHidden"
  />
</template>
