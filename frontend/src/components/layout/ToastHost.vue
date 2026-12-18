<script setup lang="ts">
import { useUiStore } from "../../stores/ui";

const ui = useUiStore();
</script>

<template>
  <div
    class="toast"
    :class="{ 'is-visible': ui.toast.visible, 'is-error': ui.toast.isError }"
    id="toast"
    role="status"
    aria-live="polite"
  >{{ ui.toast.message }}</div>
</template>
