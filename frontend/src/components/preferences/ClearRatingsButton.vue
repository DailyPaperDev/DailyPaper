<script setup lang="ts">
import { usePreferencesStore } from "../../stores/preferences";

const preferences = usePreferencesStore();
</script>

<template>
  <p class="pref-actions">
    <button
      type="button"
      id="clear-ratings"
      :class="{ 'is-armed': preferences.clearArmed }"
      @click="preferences.clearAllRatings"
    >{{ preferences.clearArmed ? "再次点击确认清空" : "清空评分" }}</button>
  </p>
</template>
