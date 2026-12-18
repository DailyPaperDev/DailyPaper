<script setup lang="ts">
import { computed } from "vue";
import ClearRatingsButton from "./ClearRatingsButton.vue";
import HiddenVisibilityToggle from "./HiddenVisibilityToggle.vue";
import PreferenceSummary from "./PreferenceSummary.vue";
import { useContentStore } from "../../stores/content";

const content = useContentStore();
const rated = computed(() => Boolean(content.recommendation?.stats.rated));
</script>

<template>
  <div class="preferences-panel" id="preferences-panel">
    <h2 class="section-title">偏好</h2>
    <PreferenceSummary />
    <template v-if="rated">
      <HiddenVisibilityToggle />
      <ClearRatingsButton />
    </template>
  </div>
</template>
