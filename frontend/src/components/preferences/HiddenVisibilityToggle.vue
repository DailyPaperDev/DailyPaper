<script setup lang="ts">
import { computed } from "vue";
import { hiddenCountIn } from "../../domain";
import { useContentStore } from "../../stores/content";
import { usePreferencesStore } from "../../stores/preferences";
import { useUiStore } from "../../stores/ui";

const content = useContentStore();
const preferences = usePreferencesStore();
const ui = useUiStore();
const hiddenCount = computed(() => hiddenCountIn(content.papers, content.feedback?.ratings || {}));
</script>

<template>
  <p v-if="hiddenCount" class="pref-line">
    已隐藏 {{ hiddenCount }} 篇
    <button type="button" id="toggle-hidden" @click="preferences.toggleHidden">{{ ui.showHidden ? "收起" : "显示" }}</button>
  </p>
</template>
