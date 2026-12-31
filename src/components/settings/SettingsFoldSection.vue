<script setup lang="ts">
import { useId } from "vue";

const props = withDefaults(defineProps<{
  title: string;
  open: boolean;
  collapsible?: boolean;
  ariaLabel?: string;
}>(), {
  collapsible: true,
  ariaLabel: "",
});

const emit = defineEmits<{
  (event: "toggle", open: boolean): void;
}>();

const bodyId = useId();
</script>

<template>
  <section class="settings-fold" :aria-label="ariaLabel || title">
    <div class="settings-fold__head">
      <button
        v-if="collapsible"
        type="button"
        class="settings-fold__toggle"
        :aria-expanded="open ? 'true' : 'false'"
        :aria-controls="bodyId"
        @click="emit('toggle', !open)"
      >
        <span>{{ title }}</span>
        <svg
          class="settings-fold__chevron"
          :class="{ 'is-open': open }"
          viewBox="0 0 16 16"
          aria-hidden="true"
        >
          <path d="m6 3.5 4.5 4.5L6 12.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
        </svg>
      </button>
      <span v-else class="settings-fold__title">{{ title }}</span>
      <slot name="status" />
      <span v-if="$slots.actions" class="settings-fold__actions">
        <slot name="actions" />
      </span>
    </div>
    <slot name="notice" />
    <div :id="bodyId" class="settings-fold__body" :hidden="collapsible && !open">
      <slot />
    </div>
  </section>
</template>

<style scoped>
.settings-fold {
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-width: 0;
  padding-top: 12px;
  border-top: 0.5px solid var(--line-soft);
}

.settings-fold__head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 4px 8px;
  min-height: 28px;
  min-width: 0;
}

.settings-fold__toggle,
.settings-fold__title {
  color: var(--ink);
  font: inherit;
  font-size: 13px;
  font-weight: 500;
  line-height: 20px;
}

.settings-fold__toggle {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  margin-left: -4px;
  padding: 2px 4px;
  border: 0;
  border-radius: 8px;
  background: transparent;
  cursor: pointer;
  transition: background-color 120ms ease;
}

.settings-fold__toggle:hover {
  background: var(--surface-hover);
}

.settings-fold__chevron {
  width: 14px;
  height: 14px;
  flex: none;
  transition: transform 160ms ease;
}

.settings-fold__chevron.is-open {
  transform: rotate(90deg);
}

.settings-fold__actions {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  margin-left: auto;
}

.settings-fold__body {
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-width: 0;
}

.settings-fold__body[hidden] {
  display: none;
}

.settings-fold__toggle:focus-visible {
  outline: none;
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--blue) 36%, transparent);
}

@media (prefers-reduced-motion: reduce) {
  .settings-fold__toggle,
  .settings-fold__chevron {
    transition: none;
  }
}
</style>
