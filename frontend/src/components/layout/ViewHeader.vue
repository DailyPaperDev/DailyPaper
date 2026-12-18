<script setup lang="ts">
defineProps<{ title: string; meta?: string; metaId?: string }>();
</script>

<template>
  <div class="view-head">
    <div>
      <h2 class="section-title">{{ title }}</h2>
      <p v-if="meta !== undefined" class="recommend-meta" :id="metaId">{{ meta }}</p>
      <slot name="controls" />
    </div>
    <slot name="actions" />
  </div>
</template>
