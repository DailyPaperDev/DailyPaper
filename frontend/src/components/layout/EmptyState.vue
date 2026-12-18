<script setup lang="ts">
defineProps<{
  title: string;
  actionLabel?: string;
  action?: "show-hidden" | "all-history" | "reset-filters";
}>();

const emit = defineEmits<{ action: [] }>();
</script>

<template>
  <div class="empty-state">
    <p class="empty-title">{{ title }}</p>
    <slot />
    <button
      v-if="actionLabel"
      type="button"
      class="text-btn"
      :data-action="action"
      @click="emit('action')"
    >{{ actionLabel }}</button>
  </div>
</template>
