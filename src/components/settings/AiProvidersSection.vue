<script setup lang="ts">
import { useI18n } from "vue-i18n";
import { providerTypeOption } from "../../domain/providers";
import type { AiProvider } from "../../types/api";

const props = withDefaults(defineProps<{
  providers: AiProvider[];
  editingId?: string | "new" | null;
}>(), {
  editingId: null,
});

const emit = defineEmits<{
  (event: "add"): void;
  (event: "edit", provider: AiProvider): void;
  (event: "delete", providerId: string): void;
  (event: "set-default", providerId: string): void;
  (event: "test", providerId: string): void;
}>();

const { t } = useI18n();

function providerTypeLabel(type: string): string {
  return providerTypeOption(type).label;
}

function isOpen(id: string): boolean {
  return props.editingId === id;
}
</script>

<template>
  <section class="ai-providers" :aria-label="t('settingsPage.ai.servicesTitle')">
    <ul class="ai-providers__list">
      <li
        v-for="provider in providers"
        :key="provider.id"
        class="ai-provider-card"
        :class="{ 'is-open': isOpen(provider.id) }"
        :data-provider-id="provider.id"
      >
        <div class="ai-provider-card__head">
          <span class="ai-provider-card__identity">
            <span class="ai-provider-card__name">{{ provider.name }}</span>
            <span class="ai-provider-card__tag">{{ providerTypeLabel(provider.providerType) }}</span>
            <span v-if="provider.isDefault" class="ai-provider-card__tag">{{ t("settingsPage.ai.defaultBadge") }}</span>
            <span
              v-if="provider.configured"
              class="ai-provider-card__dot is-configured"
              role="img"
              :aria-label="t('settingsPage.ai.credentialConfigured')"
              :title="t('settingsPage.ai.credentialConfigured')"
            />
            <span v-else class="ai-provider-card__missing">
              <span class="ai-provider-card__dot is-missing" aria-hidden="true" />
              {{ t("settingsPage.ai.credentialMissing") }}
            </span>
          </span>

          <span v-if="!isOpen(provider.id)" class="ai-provider-card__actions">
            <button
              v-if="!provider.isDefault"
              type="button"
              class="ai-provider-card__action"
              @click="emit('set-default', provider.id)"
            >{{ t("settingsPage.ai.setDefault") }}</button>
            <button
              type="button"
              class="ai-provider-card__action"
              @click="emit('test', provider.id)"
            >{{ t("settingsPage.ai.test") }}</button>
            <button
              type="button"
              class="ai-provider-card__action"
              @click="emit('edit', provider)"
            >{{ t("settingsPage.ai.edit") }}</button>
            <button
              type="button"
              class="ai-provider-card__action is-danger"
              @click="emit('delete', provider.id)"
            >{{ t("settingsPage.ai.delete") }}</button>
          </span>
        </div>

        <slot v-if="isOpen(provider.id)" name="editor" :provider="provider" />
      </li>

      <li
        v-if="editingId === 'new'"
        class="ai-provider-card is-open is-new"
        data-provider-id="new"
      >
        <div class="ai-provider-card__head">
          <span class="ai-provider-card__identity">
            <span class="ai-provider-card__name">{{ t("settingsPage.ai.addTitle") }}</span>
          </span>
        </div>
        <slot name="editor" :provider="null" />
      </li>
    </ul>

    <button
      v-if="editingId === null"
      type="button"
      class="ai-providers__add"
      @click="emit('add')"
    >
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <path d="M8 3.5v9M3.5 8h9" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
      </svg>
      <span>{{ t("settingsPage.ai.add") }}</span>
    </button>
  </section>
</template>

<style scoped>
.ai-providers {
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-width: 0;
}

.ai-providers__list {
  display: flex;
  flex-direction: column;
  gap: 12px;
  margin: 0;
  padding: 0;
  list-style: none;
}

.ai-provider-card {
  display: flex;
  flex-direction: column;
  gap: 16px;
  min-width: 0;
  padding: 12px 14px;
  border: 0.5px solid var(--line-soft);
  border-radius: var(--ui-radius-lg);
  background: var(--paper);
  transition: border-color 160ms ease, background 160ms ease, padding 160ms ease;
}

.ai-provider-card.is-open {
  gap: 14px;
  padding: 14px 16px;
  border-color: transparent;
  background: var(--surface-subtle);
  overflow: clip;
}

.ai-provider-card__head {
  display: flex;
  align-items: center;
  gap: 10px;
  min-height: 28px;
  min-width: 0;
}

.ai-provider-card__identity {
  display: inline-flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 2px 6px;
  min-width: 0;
}

.ai-provider-card__name {
  color: var(--ink);
  font-size: 14px;
  font-weight: 500;
  line-height: 22px;
  overflow-wrap: anywhere;
}

.ai-provider-card__tag {
  flex: none;
  padding: 1px 6px;
  border: 0.5px solid var(--line-control);
  border-radius: 6px;
  color: var(--muted);
  font-size: 11px;
  line-height: 16px;
}

.ai-provider-card__dot {
  box-sizing: border-box;
  display: inline-block;
  flex: none;
  width: 8px;
  height: 8px;
  border-radius: 50%;
}

.ai-provider-card__dot.is-configured {
  background: var(--green);
}

.ai-provider-card__dot.is-missing {
  background: var(--red);
}

.ai-provider-card__missing {
  display: inline-flex;
  flex: none;
  align-items: center;
  gap: 6px;
  color: var(--red);
  font-size: 12px;
  line-height: 18px;
}

.ai-provider-card__actions {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  margin-left: auto;
}

.ai-provider-card__action {
  box-sizing: border-box;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  height: 28px;
  padding: 0 10px;
  border: 0.5px solid var(--line-control);
  border-radius: 8px;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: 12px;
  line-height: 18px;
  white-space: nowrap;
  cursor: pointer;
  transition: background-color 120ms ease, border-color 120ms ease, color 120ms ease;
}

.ai-provider-card__action:hover {
  border-color: var(--line-strong);
  background: var(--surface-hover);
}

.ai-provider-card__action.is-danger {
  border-color: transparent;
  color: var(--red);
}

.ai-provider-card__action.is-danger:hover {
  border-color: transparent;
  background: var(--red-soft);
}

.ai-provider-card__action:focus-visible,
.ai-providers__add:focus-visible {
  outline: none;
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--blue) 36%, transparent);
}

.ai-providers__add {
  box-sizing: border-box;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  width: 100%;
  min-width: 180px;
  height: 44px;
  padding: 0 14px;
  border: 1px dashed var(--line-control);
  border-radius: var(--ui-radius-lg);
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-size: 14px;
  line-height: 22px;
  cursor: pointer;
  transition: background-color 120ms ease, border-color 120ms ease;
}

.ai-providers__add svg {
  width: 14px;
  height: 14px;
  flex: none;
}

.ai-providers__add:hover {
  border-color: var(--line-strong);
  background: var(--surface-hover);
}

@media (max-width: 520px) {
  .ai-provider-card__head {
    flex-wrap: wrap;
  }

  .ai-provider-card__actions {
    margin-left: 0;
  }
}

@media (prefers-reduced-motion: reduce) {
  .ai-provider-card,
  .ai-provider-card__action,
  .ai-providers__add {
    transition: none;
  }
}
</style>
