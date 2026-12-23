<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue";
import { translate } from "../../i18n";

defineOptions({ inheritAttrs: false });

export interface AppSelectOption {
  value: string | number;
  label: string;
}

const props = withDefaults(defineProps<{
  modelValue: string | number;
  options: readonly AppSelectOption[];
  id?: string;
  ariaLabel?: string;
  disabled?: boolean;
  placeholder?: string;
}>(), {
  id: undefined,
  ariaLabel: undefined,
  disabled: false,
  placeholder: undefined,
});

const emit = defineEmits<{
  (event: "update:modelValue", value: string): void;
}>();

const selectId = `app-select-${Math.random().toString(36).slice(2, 9)}`;
const menuId = computed(() => `${props.id || selectId}-menu`);

const rootRef = ref<HTMLElement | null>(null);
const triggerRef = ref<HTMLButtonElement | null>(null);
const menuRef = ref<HTMLElement | null>(null);
const open = ref(false);
const activeIndex = ref(-1);
const menuStyle = ref<Record<string, string>>({});
let listenersAttached = false;

const selectedIndex = computed(() => props.options.findIndex((option) => String(option.value) === String(props.modelValue)));
const selectedOption = computed(() => selectedIndex.value >= 0 ? props.options[selectedIndex.value] : null);
const displayLabel = computed(() => selectedOption.value?.label || props.placeholder || translate("common.select"));

function positionMenu(): void {
  const trigger = triggerRef.value;
  if (!trigger) return;
  const rect = trigger.getBoundingClientRect();
  const longest = props.options.reduce((max, option) => Math.max(max, String(option.label).length), 0);
  const estimated = Math.min(360, Math.max(180, 24 + longest * 12));
  const width = Math.min(window.innerWidth - 16, Math.max(rect.width, estimated));
  const left = Math.max(8, Math.min(rect.left, window.innerWidth - width - 8));
  const spaceBelow = window.innerHeight - rect.bottom - 8;
  const openUp = spaceBelow < 150 && rect.top > spaceBelow;
  const maxHeight = Math.min(300, Math.max(120, openUp ? rect.top - 8 : spaceBelow));
  menuStyle.value = openUp
    ? {
        left: `${left}px`,
        bottom: `${window.innerHeight - rect.top + 4}px`,
        width: `${width}px`,
        maxHeight: `${maxHeight}px`,
      }
    : {
        left: `${left}px`,
        top: `${rect.bottom + 4}px`,
        width: `${width}px`,
        maxHeight: `${maxHeight}px`,
      };
}

function scrollActiveIntoView(): void {
  const menu = menuRef.value;
  if (!menu) return;
  const option = menu.querySelector<HTMLElement>(".app-select-option.is-active");
  option?.scrollIntoView({ block: "nearest" });
}

function setActive(index: number): void {
  const count = props.options.length;
  if (!count) {
    activeIndex.value = -1;
    return;
  }
  activeIndex.value = ((index % count) + count) % count;
  void nextTick(scrollActiveIntoView);
}

function attachListeners(): void {
  if (listenersAttached) return;
  listenersAttached = true;
  document.addEventListener("pointerdown", onDocumentPointerDown, true);
  window.addEventListener("resize", positionMenu);
  window.addEventListener("scroll", positionMenu, true);
  window.addEventListener("blur", onWindowBlur);
}

function detachListeners(): void {
  if (!listenersAttached) return;
  listenersAttached = false;
  document.removeEventListener("pointerdown", onDocumentPointerDown, true);
  window.removeEventListener("resize", positionMenu);
  window.removeEventListener("scroll", positionMenu, true);
  window.removeEventListener("blur", onWindowBlur);
}

function openMenu(): void {
  if (props.disabled || open.value) return;
  positionMenu();
  open.value = true;
  activeIndex.value = selectedIndex.value >= 0 ? selectedIndex.value : 0;
  attachListeners();
  void nextTick(positionMenu);
  void nextTick(scrollActiveIntoView);
}

function closeMenu(restoreFocus = false): void {
  if (!open.value) return;
  open.value = false;
  detachListeners();
  if (restoreFocus) void nextTick(() => triggerRef.value?.focus());
}

function toggleMenu(): void {
  if (open.value) closeMenu();
  else openMenu();
}

function selectOption(option: AppSelectOption): void {
  emit("update:modelValue", String(option.value));
  closeMenu(true);
}

function selectActive(): void {
  const option = props.options[activeIndex.value];
  if (option) selectOption(option);
}

function moveActive(delta: number): void {
  if (!open.value) {
    openMenu();
    return;
  }
  setActive(activeIndex.value + delta);
}

function onTriggerKeydown(event: KeyboardEvent): void {
  if (props.disabled) return;
  switch (event.key) {
    case "ArrowDown":
      event.preventDefault();
      moveActive(1);
      break;
    case "ArrowUp":
      event.preventDefault();
      moveActive(-1);
      break;
    case "Enter":
    case " ":
      event.preventDefault();
      if (!open.value) openMenu();
      else selectActive();
      break;
    case "Home":
      if (open.value) {
        event.preventDefault();
        setActive(0);
      }
      break;
    case "End":
      if (open.value) {
        event.preventDefault();
        setActive(props.options.length - 1);
      }
      break;
    case "Escape":
      if (open.value) {
        event.preventDefault();
        closeMenu();
      }
      break;
    case "Tab":
      closeMenu();
      break;
  }
}

function onDocumentPointerDown(event: PointerEvent): void {
  const target = event.target;
  if (!(target instanceof Node)) return;
  if (rootRef.value?.contains(target) || menuRef.value?.contains(target)) return;
  closeMenu();
}

function onWindowBlur(): void {
  closeMenu();
}

watch(() => props.disabled, (disabled) => {
  if (disabled) closeMenu();
});

watch(() => props.options, () => {
  if (open.value) {
    activeIndex.value = selectedIndex.value >= 0 ? selectedIndex.value : 0;
    void nextTick(positionMenu);
  }
}, { deep: true });

onBeforeUnmount(() => {
  detachListeners();
});
</script>

<template>
  <div ref="rootRef" class="app-select" :class="{ 'is-open': open, 'is-disabled': disabled }" v-bind="$attrs">
    <button
      ref="triggerRef"
      :id="id"
      type="button"
      class="app-select__trigger"
      :disabled="disabled"
      aria-haspopup="listbox"
      :aria-expanded="open ? 'true' : 'false'"
      :aria-controls="menuId"
      :aria-label="ariaLabel"
      @click="toggleMenu"
      @keydown="onTriggerKeydown"
    >
      <span class="app-select__label">{{ displayLabel }}</span>
      <svg class="app-select__chevron" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
        <path d="m6 9 6 6 6-6" />
      </svg>
    </button>
  </div>
  <Teleport to="body">
    <div
      v-if="open"
      ref="menuRef"
      :id="menuId"
      class="app-select-menu"
      role="listbox"
      :aria-label="ariaLabel"
      :style="menuStyle"
    >
      <button
        v-for="(option, index) in options"
        :key="String(option.value)"
        type="button"
        class="app-select-option"
        :class="{ 'is-selected': index === selectedIndex, 'is-active': index === activeIndex }"
        role="option"
        :aria-selected="index === selectedIndex ? 'true' : 'false'"
        :title="option.label"
        tabindex="-1"
        @pointerenter="activeIndex = index"
        @click="selectOption(option)"
      >
        <span class="app-select-option-label">{{ option.label }}</span>
        <svg v-if="index === selectedIndex" class="app-select-check" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <path d="M20 6 9 17l-5-5" />
        </svg>
      </button>
    </div>
  </Teleport>
</template>
