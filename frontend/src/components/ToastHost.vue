<script setup>
import { state } from "../store";
</script>

<template>
  <div
    class="toast"
    :class="{ 'is-visible': state.toast.visible, 'is-error': state.toast.isError }"
    id="toast"
    role="status"
    aria-live="polite"
  >{{ state.toast.message }}</div>
</template>
