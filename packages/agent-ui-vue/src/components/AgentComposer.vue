<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, useId, watch } from "vue";
import {
  AGENT_REASONING_EFFORTS,
  type AgentReasoningEffort,
} from "@dailypaper/agent-ui-core";
import {
  formatAgentUiLabel,
  reasoningEffortLabelKey,
  resolveAgentUiLabels,
  type AgentUiLabels,
} from "../labels";
import type {
  AgentComposerContext,
  AgentComposerModelOption,
  AgentComposerSubmitPayload,
} from "../types";

const props = withDefaults(defineProps<{
  modelValue?: string;
  model?: string;
  providerId?: string;
  modelOptions?: readonly string[];
  groupedModelOptions?: readonly AgentComposerModelOption[];
  busy?: boolean;
  disabled?: boolean;
  reasoning?: AgentReasoningEffort;
  reasoningOptions?: readonly AgentReasoningEffort[];
  contexts?: AgentComposerContext[];
  labels?: Partial<AgentUiLabels>;
  placeholder?: string;
  maxRows?: number;
  autofocus?: boolean;
  hero?: boolean;
}>(), {
  modelValue: "",
  model: "",
  providerId: "",
  modelOptions: () => [],
  groupedModelOptions: () => [],
  busy: false,
  disabled: false,
  reasoning: "medium",
  reasoningOptions: () => [...AGENT_REASONING_EFFORTS],
  contexts: () => [],
  maxRows: 8,
  autofocus: false,
  hero: false,
});

const emit = defineEmits<{
  (event: "update:modelValue", value: string): void;
  (event: "update:model", value: string): void;
  (event: "select-model", option: AgentComposerModelOption): void;
  (event: "update:reasoning", value: AgentReasoningEffort): void;
  (event: "send", payload: AgentComposerSubmitPayload): void;
  (event: "stop"): void;
  (event: "remove-context", id: string): void;
}>();

const resolvedLabels = computed(() => resolveAgentUiLabels(props.labels));
const placeholderText = computed(() => props.placeholder ?? resolvedLabels.value.composerPlaceholder);
const canSend = computed(() => props.modelValue.trim().length > 0 && !props.busy && !props.disabled);
const maxTextareaHeight = computed(() => Math.max(44, Math.round(props.maxRows) * 24 + 8));
const modelMenuId = useId();
const modelListId = `${modelMenuId}-list`;
const showReasoningSelector = computed(() => props.reasoningOptions.length > 0);
const reasoningIndex = computed(() => {
  const index = props.reasoningOptions.indexOf(props.reasoning);
  return index >= 0 ? index : 0;
});
const reasoningValue = computed(() => props.reasoningOptions[reasoningIndex.value] ?? props.reasoning);
const reasoningValueLabel = computed(() => reasoningLabel(reasoningValue.value));
const normalizedStringModelOptions = computed(() => {
  const result: string[] = [];
  for (const value of props.modelOptions) {
    const model = value.trim();
    if (!model || result.includes(model)) continue;
    result.push(model);
  }
  return result;
});

interface NormalizedModelOption extends AgentComposerModelOption {
  key: string;
}

const normalizedGroupedModelOptions = computed<NormalizedModelOption[]>(() => {
  const result: NormalizedModelOption[] = [];
  const seen = new Set<string>();
  for (const option of props.groupedModelOptions) {
    const providerId = option.providerId.trim();
    const model = option.model.trim();
    if (!providerId || !model) continue;
    const key = `${providerId}\u0000${model}`;
    if (seen.has(key)) continue;
    seen.add(key);
    result.push({
      key,
      providerId,
      providerName: option.providerName.trim() || providerId,
      model,
    });
  }
  return result;
});
const usesGroupedModelOptions = computed(() => normalizedGroupedModelOptions.value.length > 0);
const allModelOptions = computed<NormalizedModelOption[]>(() => {
  if (usesGroupedModelOptions.value) return normalizedGroupedModelOptions.value;
  return normalizedStringModelOptions.value.map((model) => ({
    key: model,
    providerId: "",
    providerName: "",
    model,
  }));
});

function sameModelOption(
  left: Pick<AgentComposerModelOption, "providerId" | "model"> | null | undefined,
  right: Pick<AgentComposerModelOption, "providerId" | "model"> | null | undefined,
): boolean {
  if (!left || !right) return false;
  if (usesGroupedModelOptions.value) {
    return left.providerId === right.providerId && left.model === right.model;
  }
  return left.model === right.model;
}

const currentModelOption = computed<NormalizedModelOption | null>(() => {
  const options = allModelOptions.value;
  if (!options.length) return null;
  const selectedModel = props.model.trim();
  if (usesGroupedModelOptions.value) {
    const selectedProviderId = props.providerId.trim();
    if (selectedProviderId) {
      const exact = options.find((option) => (
        option.providerId === selectedProviderId && option.model === selectedModel
      ));
      if (exact) return exact;
      return options.find((option) => option.providerId === selectedProviderId) ?? options[0];
    }
    if (selectedModel) {
      const match = options.find((option) => option.model === selectedModel);
      if (match) return match;
    }
    return options[0];
  }
  if (selectedModel) {
    const match = options.find((option) => option.model === selectedModel);
    if (match) return match;
  }
  return options[0];
});
const currentModel = computed(() => currentModelOption.value?.model ?? props.model.trim());
const currentProviderName = computed(() => (
  usesGroupedModelOptions.value ? currentModelOption.value?.providerName ?? "" : ""
));
const currentModelDisplay = computed(() => {
  const model = currentModel.value || resolvedLabels.value.modelLabel;
  return currentProviderName.value ? `${currentProviderName.value} / ${model}` : model;
});
const currentModelIndex = computed(() => {
  const option = currentModelOption.value;
  if (!option) return -1;
  return allModelOptions.value.findIndex((candidate) => sameModelOption(candidate, option));
});
function isCurrentModelOption(option: AgentComposerModelOption): boolean {
  return sameModelOption(option, currentModelOption.value);
}
const showModelSelector = computed(() => allModelOptions.value.length > 0);
type ModelMenuPane = "root" | "model" | "effort";
const modelMenuPane = ref<ModelMenuPane>("root");
const modelSearchQuery = ref("");
const modelSearchRef = ref<HTMLInputElement | null>(null);
const highlightedModelIndex = ref(0);
const highlightedReasoningIndex = ref(0);
function modelSearchFields(option: NormalizedModelOption): string[] {
  return [
    option.providerName,
    option.providerId,
    option.model,
    `${option.providerName}/${option.model}`,
    `${option.providerId}/${option.model}`,
  ].map((value) => value.toLowerCase());
}
function matchesModelSearchToken(field: string, token: string): boolean {
  if (field.includes(token)) return true;
  let cursor = 0;
  for (const character of field) {
    if (character === token[cursor]) cursor += 1;
    if (cursor === token.length) return true;
  }
  return false;
}
const filteredModelOptions = computed(() => {
  const query = modelSearchQuery.value.trim().toLowerCase();
  if (!query) return allModelOptions.value;
  const tokens = query.split(/\s+/).filter(Boolean);
  return allModelOptions.value.filter((option) => {
    const fields = modelSearchFields(option);
    return tokens.every((token) => fields.some((field) => matchesModelSearchToken(field, token)));
  });
});
interface FilteredModelGroup {
  key: string;
  providerName: string;
  options: Array<{ option: NormalizedModelOption; index: number }>;
}
const filteredModelGroups = computed<FilteredModelGroup[]>(() => {
  const groups: FilteredModelGroup[] = [];
  const groupMap = new Map<string, FilteredModelGroup>();
  filteredModelOptions.value.forEach((option, index) => {
    const key = usesGroupedModelOptions.value ? option.providerId : "__default__";
    let group = groupMap.get(key);
    if (!group) {
      group = { key, providerName: option.providerName, options: [] };
      groupMap.set(key, group);
      groups.push(group);
    }
    group.options.push({ option, index });
  });
  return groups;
});
const activeModelIndex = computed(() => {
  const length = filteredModelOptions.value.length;
  if (!length) return -1;
  return Math.min(Math.max(0, highlightedModelIndex.value), length - 1);
});
const activeReasoningIndex = computed(() => {
  const length = props.reasoningOptions.length;
  if (!length) return -1;
  return Math.min(Math.max(0, highlightedReasoningIndex.value), length - 1);
});
const modelSelectLabel = computed(() => formatAgentUiLabel(resolvedLabels.value.modelSelect, {
  model: showReasoningSelector.value
    ? `${currentModelDisplay.value} · ${reasoningValueLabel.value}`
    : currentModelDisplay.value,
}));

const textareaRef = ref<HTMLTextAreaElement | null>(null);
const composing = ref(false);
const modelAnchorRef = ref<HTMLElement | null>(null);
const modelButtonRef = ref<HTMLButtonElement | null>(null);
const modelMenuRef = ref<HTMLElement | null>(null);
const modelMenuOpen = ref(false);
let documentListenersActive = false;

function resizeTextarea(): void {
  const element = textareaRef.value;
  if (!element) return;
  element.style.height = "auto";
  const nextHeight = element.scrollHeight;
  if (Number.isFinite(nextHeight) && nextHeight > 0) {
    const clamped = Math.min(nextHeight, maxTextareaHeight.value);
    element.style.height = `${clamped}px`;
    element.style.overflowY = nextHeight > maxTextareaHeight.value ? "auto" : "hidden";
  } else {
    element.style.height = "";
    element.style.overflowY = "";
  }
}

watch(() => props.modelValue, () => {
  void nextTick(resizeTextarea);
});

watch(() => props.maxRows, () => {
  void nextTick(resizeTextarea);
});

onMounted(() => {
  resizeTextarea();
  if (props.autofocus) textareaRef.value?.focus();
});

onBeforeUnmount(() => {
  detachDocumentListeners();
});

function onInput(event: Event): void {
  const target = event.target as HTMLTextAreaElement;
  emit("update:modelValue", target.value);
  resizeTextarea();
}

function onCompositionStart(): void {
  composing.value = true;
}

function onCompositionEnd(): void {
  composing.value = false;
}

function submit(): void {
  if (!canSend.value) return;
  const option = currentModelOption.value;
  const model = option?.model ?? props.model.trim();
  const providerId = usesGroupedModelOptions.value
    ? (option?.providerId ?? props.providerId.trim())
    : "";
  emit("send", {
    text: props.modelValue.trim(),
    reasoning: props.reasoning,
    ...(model ? { model } : {}),
    ...(providerId ? { providerId } : {}),
    contexts: props.contexts.map((context) => ({ ...context })),
  });
}

function stop(): void {
  emit("stop");
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key !== "Enter" || event.shiftKey) return;
  if (event.isComposing || composing.value || event.keyCode === 229) return;
  if (event.ctrlKey || event.metaKey || event.altKey) return;
  event.preventDefault();
  submit();
}

function reasoningLabel(effort: AgentReasoningEffort): string {
  return resolvedLabels.value[reasoningEffortLabelKey(effort)];
}

function removeContext(id: string): void {
  emit("remove-context", id);
}

function contextRemoveLabel(label: string): string {
  return formatAgentUiLabel(resolvedLabels.value.removeContext, { label });
}

function focusModelPane(pane: ModelMenuPane): void {
  if (typeof document === "undefined") return;
  if (pane === "model") {
    modelSearchRef.value?.focus();
    return;
  }
  if (pane === "effort") {
    const target = modelMenuRef.value?.querySelector<HTMLElement>(
      `[data-reasoning-index="${Math.max(0, activeReasoningIndex.value)}"]`,
    ) ?? modelMenuRef.value?.querySelector<HTMLElement>("[data-reasoning-index]");
    target?.focus();
    return;
  }
  modelMenuRef.value?.querySelector<HTMLElement>("[data-model-root-pane]")?.focus();
}

function openModelMenu(initialPane: ModelMenuPane = "root"): void {
  if (!showModelSelector.value || props.disabled || props.busy) return;
  modelSearchQuery.value = "";
  const selectedIndex = currentModelIndex.value;
  highlightedModelIndex.value = selectedIndex >= 0 ? selectedIndex : 0;
  highlightedReasoningIndex.value = reasoningIndex.value;
  modelMenuPane.value = initialPane;
  modelMenuOpen.value = true;
  attachDocumentListeners();
  void nextTick(() => focusModelPane(initialPane));
}

function closeModelMenu(restoreFocus = false): void {
  if (!modelMenuOpen.value) return;
  modelSearchQuery.value = "";
  modelMenuPane.value = "root";
  modelMenuOpen.value = false;
  detachDocumentListeners();
  if (restoreFocus) modelButtonRef.value?.focus();
}

function toggleModelMenu(): void {
  if (modelMenuOpen.value) closeModelMenu();
  else openModelMenu("root");
}

function drillModelPane(pane: "model" | "effort"): void {
  if (pane === "model" && !showModelSelector.value) return;
  if (pane === "effort" && !showReasoningSelector.value) return;
  modelSearchQuery.value = "";
  const selectedIndex = currentModelIndex.value;
  highlightedModelIndex.value = selectedIndex >= 0 ? selectedIndex : 0;
  highlightedReasoningIndex.value = reasoningIndex.value;
  modelMenuPane.value = pane;
  void nextTick(() => focusModelPane(pane));
}

function backToModelRoot(): void {
  const from = modelMenuPane.value;
  if (from === "root") return;
  modelSearchQuery.value = "";
  modelMenuPane.value = "root";
  void nextTick(() => {
    modelMenuRef.value?.querySelector<HTMLElement>(`[data-model-root-pane="${from}"]`)?.focus();
  });
}

function selectModelOption(option: NormalizedModelOption): void {
  emit("update:model", option.model);
  if (usesGroupedModelOptions.value) {
    emit("select-model", {
      providerId: option.providerId,
      providerName: option.providerName,
      model: option.model,
    });
  }
  closeModelMenu(true);
}

function selectReasoning(effort: AgentReasoningEffort): void {
  emit("update:reasoning", effort);
  closeModelMenu(true);
}

function moveRootMenuFocus(delta: number): void {
  const items = Array.from(
    modelMenuRef.value?.querySelectorAll<HTMLElement>("[data-model-root-pane]") ?? [],
  );
  if (!items.length) return;
  const active = document.activeElement;
  const current = items.findIndex((item) => item === active);
  const next = current < 0
    ? (delta > 0 ? 0 : items.length - 1)
    : (current + delta + items.length) % items.length;
  items[next]?.focus();
}

function moveModelHighlight(delta: number): void {
  const options = filteredModelOptions.value;
  if (!options.length) return;
  const current = activeModelIndex.value < 0 ? 0 : activeModelIndex.value;
  const next = (current + delta + options.length) % options.length;
  highlightedModelIndex.value = next;
}

function moveReasoningHighlight(delta: number): void {
  const options = props.reasoningOptions;
  if (!options.length) return;
  const current = activeReasoningIndex.value < 0 ? 0 : activeReasoningIndex.value;
  const next = (current + delta + options.length) % options.length;
  highlightedReasoningIndex.value = next;
}

function onModelSearchInput(event: Event): void {
  if (!(event.target instanceof HTMLInputElement)) return;
  modelSearchQuery.value = event.target.value;
  highlightedModelIndex.value = 0;
}

function clearModelSearch(): void {
  modelSearchQuery.value = "";
  const selectedIndex = currentModelIndex.value;
  highlightedModelIndex.value = selectedIndex >= 0 ? selectedIndex : 0;
  void nextTick(() => modelSearchRef.value?.focus());
}

function onModelButtonKeydown(event: KeyboardEvent): void {
  if (event.key === "ArrowDown" || event.key === "ArrowUp") {
    event.preventDefault();
    if (!modelMenuOpen.value) openModelMenu("root");
    else moveRootMenuFocus(event.key === "ArrowDown" ? 1 : -1);
    return;
  }
  if (event.key === "Escape" && modelMenuOpen.value) {
    event.preventDefault();
    event.stopPropagation();
    closeModelMenu(true);
  }
}

function onModelMenuKeydown(event: KeyboardEvent): void {
  if (event.key === "Escape") {
    event.preventDefault();
    event.stopPropagation();
    if (modelMenuPane.value === "root") closeModelMenu(true);
    else backToModelRoot();
    return;
  }

  if (event.key === "Tab" && event.shiftKey && modelMenuPane.value !== "root") {
    event.preventDefault();
    event.stopPropagation();
    backToModelRoot();
    return;
  }

  if (modelMenuPane.value === "root") {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      moveRootMenuFocus(event.key === "ArrowDown" ? 1 : -1);
    }
    return;
  }

  if (event.key === "ArrowDown" || event.key === "ArrowUp") {
    event.preventDefault();
    if (modelMenuPane.value === "model") moveModelHighlight(event.key === "ArrowDown" ? 1 : -1);
    else moveReasoningHighlight(event.key === "ArrowDown" ? 1 : -1);
    return;
  }

  if (event.key === "Home" || event.key === "End") {
    event.preventDefault();
    if (modelMenuPane.value === "model") {
      const options = filteredModelOptions.value;
      if (!options.length) return;
      highlightedModelIndex.value = event.key === "Home" ? 0 : options.length - 1;
      return;
    }
    const options = props.reasoningOptions;
    if (!options.length) return;
    highlightedReasoningIndex.value = event.key === "Home" ? 0 : options.length - 1;
    return;
  }

  if (event.key === "Enter") {
    if (modelMenuPane.value === "model") {
      const option = filteredModelOptions.value[activeModelIndex.value];
      if (!option) return;
      event.preventDefault();
      selectModelOption(option);
      return;
    }
    const option = props.reasoningOptions[activeReasoningIndex.value];
    if (!option) return;
    event.preventDefault();
    selectReasoning(option);
  }
}

function onDocumentPointerDown(event: PointerEvent): void {
  if (!modelMenuOpen.value) return;
  const target = event.target;
  if (!(target instanceof Node)) return;
  if (modelAnchorRef.value?.contains(target) || modelMenuRef.value?.contains(target)) return;
  closeModelMenu();
}

function onDocumentKeydown(event: KeyboardEvent): void {
  if (event.key !== "Escape" || !modelMenuOpen.value) return;
  const target = event.target;
  if (target instanceof Node && modelAnchorRef.value?.contains(target)) return;
  event.preventDefault();
  event.stopPropagation();
  closeModelMenu(true);
}

function attachDocumentListeners(): void {
  if (documentListenersActive || typeof document === "undefined") return;
  documentListenersActive = true;
  document.addEventListener("pointerdown", onDocumentPointerDown, true);
  document.addEventListener("keydown", onDocumentKeydown, true);
}

function detachDocumentListeners(): void {
  if (!documentListenersActive || typeof document === "undefined") return;
  documentListenersActive = false;
  document.removeEventListener("pointerdown", onDocumentPointerDown, true);
  document.removeEventListener("keydown", onDocumentKeydown, true);
}

function focusInput(): void {
  const element = textareaRef.value;
  if (!element) return;
  element.focus();
  const end = element.value.length;
  element.setSelectionRange?.(end, end);
}

watch(() => props.disabled || props.busy, (locked) => {
  if (locked) closeModelMenu();
});

defineExpose({ focusInput });
</script>

<template>
  <form class="agent-composer" :class="{ 'is-hero': hero }" @submit.prevent="submit">
    <div
      class="agent-composer__field"
      :class="{ 'is-disabled': disabled, 'is-busy': busy }"
      :aria-busy="busy ? 'true' : 'false'"
    >
      <div
        v-if="contexts.length > 0"
        class="agent-composer__contexts"
        :aria-label="resolvedLabels.contextLabel"
      >
        <span v-for="context in contexts" :key="context.id" class="agent-composer__chip">
          <span class="agent-composer__chip-label">{{ context.label }}</span>
          <button
            v-if="context.removable !== false"
            type="button"
            class="agent-composer__chip-remove"
            :aria-label="contextRemoveLabel(context.label)"
            :title="contextRemoveLabel(context.label)"
            @click="removeContext(context.id)"
          >
            ×
          </button>
        </span>
      </div>

      <textarea
        ref="textareaRef"
        class="agent-composer__textarea"
        :value="modelValue"
        :placeholder="placeholderText"
        :aria-label="placeholderText"
        :title="resolvedLabels.composerHint"
        :disabled="disabled"
        rows="1"
        :style="{ maxHeight: `${maxTextareaHeight}px` }"
        @input="onInput"
        @keydown="onKeydown"
        @compositionstart="onCompositionStart"
        @compositionend="onCompositionEnd"
      />

      <div class="agent-composer__footer">
        <div v-if="showModelSelector" ref="modelAnchorRef" class="agent-composer__model">
          <button
            ref="modelButtonRef"
            type="button"
            class="agent-composer__model-trigger"
            :disabled="disabled || busy"
            :aria-label="modelSelectLabel"
            :title="modelSelectLabel"
            aria-haspopup="menu"
            :aria-expanded="modelMenuOpen ? 'true' : 'false'"
            :aria-controls="modelMenuId"
            @click="toggleModelMenu"
            @keydown="onModelButtonKeydown"
          >
            <span v-if="currentProviderName" class="agent-composer__model-provider">{{ currentProviderName }}</span>
            <span v-if="currentProviderName" class="agent-composer__model-separator" aria-hidden="true">/</span>
            <span class="agent-composer__model-name">{{ currentModel }}</span>
            <span v-if="showReasoningSelector" class="agent-composer__model-effort">
              {{ reasoningValueLabel }}
            </span>
            <svg
              class="agent-composer__model-chevron"
              :class="{ 'is-open': modelMenuOpen }"
              viewBox="0 0 16 16"
              aria-hidden="true"
            >
              <path d="m4 6 4 4 4-4" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          </button>
          <Transition name="agent-model-menu">
            <div
              v-if="modelMenuOpen"
              :id="modelMenuId"
              ref="modelMenuRef"
              class="agent-composer__model-menu"
              :class="{ 'is-root': modelMenuPane === 'root' }"
              :role="modelMenuPane === 'root' ? 'menu' : 'group'"
              :aria-label="modelMenuPane === 'effort' ? resolvedLabels.reasoningLabel : resolvedLabels.modelLabel"
              @keydown="onModelMenuKeydown"
            >
              <template v-if="modelMenuPane === 'root'">
                <button
                  type="button"
                  class="agent-composer__model-nav"
                  role="menuitem"
                  data-model-root-pane="model"
                  @click="drillModelPane('model')"
                >
                  <span class="agent-composer__model-nav-label">{{ resolvedLabels.modelLabel }}</span>
                  <span class="agent-composer__model-nav-value">{{ currentModelDisplay }}</span>
                  <svg class="agent-composer__model-nav-chevron" viewBox="0 0 16 16" aria-hidden="true">
                    <path d="M6 3.5 10.5 8 6 12.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
                  </svg>
                </button>
                <button
                  v-if="showReasoningSelector"
                  type="button"
                  class="agent-composer__model-nav"
                  role="menuitem"
                  data-model-root-pane="effort"
                  @click="drillModelPane('effort')"
                >
                  <span class="agent-composer__model-nav-label">{{ resolvedLabels.reasoningLabel }}</span>
                  <span class="agent-composer__model-nav-value">{{ reasoningValueLabel }}</span>
                  <svg class="agent-composer__model-nav-chevron" viewBox="0 0 16 16" aria-hidden="true">
                    <path d="M6 3.5 10.5 8 6 12.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" />
                  </svg>
                </button>
              </template>

              <template v-else-if="modelMenuPane === 'model'">
                <div class="agent-composer__model-search">
                  <input
                    ref="modelSearchRef"
                    class="agent-composer__model-search-input"
                    type="search"
                    role="combobox"
                    autocomplete="off"
                    spellcheck="false"
                    aria-autocomplete="list"
                    aria-expanded="true"
                    :value="modelSearchQuery"
                    :placeholder="resolvedLabels.modelSearchPlaceholder"
                    :aria-label="resolvedLabels.modelSearchPlaceholder"
                    :aria-controls="modelListId"
                    :aria-activedescendant="activeModelIndex >= 0 ? `${modelListId}-option-${activeModelIndex}` : undefined"
                    @input="onModelSearchInput"
                  >
                <button
                  v-if="modelSearchQuery"
                  type="button"
                  class="agent-composer__model-search-clear"
                  :aria-label="resolvedLabels.modelSearchClear"
                  :title="resolvedLabels.modelSearchClear"
                  @click="clearModelSearch"
                >
                  <svg viewBox="0 0 16 16" aria-hidden="true">
                    <path d="M4.5 4.5 11.5 11.5M11.5 4.5 4.5 11.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
                  </svg>
                </button>
              </div>

                <div
                  :id="modelListId"
                  class="agent-composer__model-options"
                  role="listbox"
                  :aria-label="resolvedLabels.modelLabel"
                >
                  <div
                    v-for="group in filteredModelGroups"
                    :key="group.key"
                    class="agent-composer__model-group"
                    :role="usesGroupedModelOptions ? 'group' : undefined"
                    :aria-label="usesGroupedModelOptions ? group.providerName : undefined"
                  >
                    <div
                      v-if="usesGroupedModelOptions"
                      class="agent-composer__model-group-label"
                      aria-hidden="true"
                    >
                      {{ group.providerName }}
                    </div>
                    <button
                      v-for="entry in group.options"
                      :id="`${modelListId}-option-${entry.index}`"
                      :key="entry.option.key"
                      type="button"
                      class="agent-composer__model-option"
                      :class="{ 'is-selected': isCurrentModelOption(entry.option), 'is-active': entry.index === activeModelIndex }"
                      role="option"
                      :aria-selected="isCurrentModelOption(entry.option) ? 'true' : 'false'"
                      :data-provider-id="entry.option.providerId || undefined"
                      :data-model="entry.option.model"
                      :tabindex="-1"
                      @click="selectModelOption(entry.option)"
                      @mouseenter="highlightedModelIndex = entry.index"
                    >
                      <span class="agent-composer__model-option-name">{{ entry.option.model }}</span>
                      <svg v-if="isCurrentModelOption(entry.option)" viewBox="0 0 16 16" aria-hidden="true">
                        <path d="m3.5 8.2 2.9 2.9 6.1-6.2" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" />
                      </svg>
                    </button>
                  </div>
                </div>

                <p v-if="filteredModelOptions.length === 0" class="agent-composer__model-empty">
                  {{ resolvedLabels.modelSearchNoResults }}
                </p>
              </template>

              <template v-else>
                <div
                  class="agent-composer__model-options"
                  role="listbox"
                  :aria-label="resolvedLabels.reasoningLabel"
                >
                  <button
                    v-for="(effort, effortIndex) in reasoningOptions"
                    :key="effort"
                    type="button"
                    class="agent-composer__reasoning-option"
                    :class="{ 'is-selected': effort === reasoningValue, 'is-active': effortIndex === activeReasoningIndex }"
                    role="option"
                    :aria-selected="effort === reasoningValue ? 'true' : 'false'"
                    :tabindex="-1"
                    :data-reasoning-index="effortIndex"
                    @click="selectReasoning(effort)"
                    @mouseenter="highlightedReasoningIndex = effortIndex"
                  >
                    <span class="agent-composer__model-option-name">{{ reasoningLabel(effort) }}</span>
                    <svg v-if="effort === reasoningValue" viewBox="0 0 16 16" aria-hidden="true">
                      <path d="m3.5 8.2 2.9 2.9 6.1-6.2" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" />
                    </svg>
                  </button>
                </div>
              </template>
            </div>
          </Transition>
        </div>

        <button
          type="button"
          class="agent-composer__action"
          :class="{ 'is-stop': busy, 'has-value': modelValue.trim().length > 0 }"
          :disabled="!busy && !canSend"
          :aria-label="busy ? resolvedLabels.composerStop : resolvedLabels.composerSend"
          :title="busy ? resolvedLabels.composerStop : resolvedLabels.composerSend"
          @click="busy ? stop() : submit()"
        >
          <svg v-if="busy" class="agent-composer__icon is-stop-icon" viewBox="0 0 16 16" aria-hidden="true">
            <rect x="4.5" y="4.5" width="7" height="7" rx="1.2" fill="currentColor" />
          </svg>
          <svg v-else class="agent-composer__icon is-send-icon" viewBox="0 0 16 16" aria-hidden="true">
            <path d="M8 12.5V4M4.5 7.2 8 3.7l3.5 3.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </button>
      </div>
    </div>
  </form>
</template>

<style scoped>
.agent-composer {
  display: flex;
  flex-direction: column;
  min-width: 0;
  color: var(--agent-text, #1c2430);
  font-family: var(--agent-font, inherit);
}

.agent-composer__contexts {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 5px;
  padding: 8px 12px 0;
}

.agent-composer__chip {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  max-width: 100%;
  padding: 3px 5px 3px 8px;
  border: 0.5px solid color-mix(in srgb, var(--agent-accent, #2563eb) 18%, transparent);
  border-radius: 999px;
  background: var(--agent-accent-soft, rgba(37, 99, 235, 0.1));
  color: var(--agent-accent, #2563eb);
  font-size: 11px;
  font-weight: 500;
  line-height: 16px;
  animation: agent-chip-in 200ms cubic-bezier(0.34, 1.56, 0.64, 1) both;
  transition: background 150ms ease, transform 150ms ease;
}

.agent-composer__chip:hover {
  background: color-mix(in srgb, var(--agent-accent, #2563eb) 13%, transparent);
}

.agent-composer__chip-label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent-composer__chip-remove {
  display: grid;
  place-items: center;
  width: 15px;
  height: 15px;
  padding: 0;
  border: 0;
  border-radius: 50%;
  background: transparent;
  color: inherit;
  font-size: 12px;
  line-height: 1;
  cursor: pointer;
  transition: background 140ms ease, transform 140ms cubic-bezier(0.34, 1.56, 0.64, 1);
}

.agent-composer__chip-remove:hover {
  background: color-mix(in srgb, var(--agent-accent, #2563eb) 18%, transparent);
  transform: scale(1.12);
}

.agent-composer__field {
  position: relative;
  display: flex;
  flex-direction: column;
  min-width: 0;
  border: 0.5px solid color-mix(in srgb, var(--agent-border, #dfe3ea) 88%, transparent);
  border-radius: 24px;
  background: var(--agent-input-bg, var(--agent-bg, #ffffff));
  box-shadow: 0 4px 18px -14px rgba(15, 23, 42, 0.38), 0 1px 2px rgba(15, 23, 42, 0.04);
  transition: border-color 140ms ease, box-shadow 160ms ease, background 140ms ease;
}

.agent-composer__field:focus-within {
  border-color: color-mix(in srgb, var(--agent-accent, #2563eb) 52%, var(--agent-border, #dfe3ea));
  box-shadow: 0 6px 22px -14px rgba(15, 23, 42, 0.45), 0 0 0 3px color-mix(in srgb, var(--agent-accent, #2563eb) 12%, transparent);
}

.agent-composer__field.is-busy {
  border-color: color-mix(in srgb, var(--agent-accent, #2563eb) 28%, var(--agent-border, #dfe3ea));
}

.agent-composer__field.is-disabled {
  opacity: 0.65;
}

.agent-composer__textarea {
  display: block;
  width: 100%;
  min-height: 36px;
  padding: 4px 8px 0 14px;
  border: 0;
  outline: 0;
  background: transparent;
  color: inherit;
  font: inherit;
  font-size: 14px;
  line-height: 24px;
  resize: none;
  overflow-y: hidden;
  scrollbar-color: var(--agent-scrollbar-thumb, rgba(100, 116, 139, 0.35)) transparent;
  scrollbar-width: thin;
}

.agent-composer.is-hero .agent-composer__textarea {
  min-height: 52px;
}

.agent-composer__textarea::placeholder {
  color: var(--agent-muted, #657083);
}

.agent-composer__footer {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  padding: 4px 8px 8px;
}

.agent-composer__model {
  position: relative;
  flex: 0 1 auto;
  margin-left: auto;
  min-width: 0;
}

.agent-composer__model-trigger {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  min-width: 0;
  max-width: 360px;
  height: 28px;
  padding: 0 4px 0 8px;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--agent-muted, #657083);
  font: inherit;
  font-size: 13px;
  font-weight: 400;
  line-height: 20px;
  cursor: pointer;
  transition: background 120ms ease, color 120ms ease;
}

.agent-composer__model-trigger:hover:not(:disabled) {
  background: var(--agent-surface-hover, #eef1f5);
  color: var(--agent-text, #1c2430);
}

.agent-composer__model-trigger:focus-visible {
  outline: none;
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--agent-accent, #2563eb) 58%, transparent);
}

.agent-composer__model-trigger:disabled {
  cursor: not-allowed;
  opacity: 0.55;
}

.agent-composer__model-name {
  flex: 0 1 auto;
  min-width: 0;
  overflow: hidden;
  color: inherit;
  font-weight: 400;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent-composer__model-provider {
  flex: 0 1 auto;
  min-width: 0;
  overflow: hidden;
  color: var(--agent-muted, #657083);
  font-size: 12px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent-composer__model-separator {
  flex: none;
  color: var(--agent-muted, #657083);
  font-size: 12px;
}

.agent-composer__model-effort {
  flex: 0 1000 auto;
  min-width: 0;
  overflow: hidden;
  color: var(--agent-muted, #657083);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent-composer__model-chevron {
  width: 12px;
  height: 12px;
  flex: none;
  color: var(--agent-muted, #657083);
  transition: transform 120ms ease;
}

.agent-composer__model-chevron.is-open {
  transform: rotate(180deg);
}

.agent-composer__model-menu {
  position: absolute;
  right: 0;
  bottom: calc(100% + 8px);
  left: auto;
  z-index: 40;
  display: flex;
  flex-direction: column;
  gap: 2px;
  width: fit-content;
  min-width: min(240px, calc(100vw - 24px));
  max-width: min(420px, calc(100vw - 24px));
  max-height: min(360px, calc(100dvh - 96px));
  padding: 4px;
  overflow: hidden;
  border: 0.5px solid var(--agent-border, #dfe3ea);
  border-radius: 14px;
  background: var(--agent-bg, #ffffff);
  box-shadow: 0 18px 42px -18px rgba(15, 23, 42, 0.42), 0 2px 8px rgba(15, 23, 42, 0.06);
  color: var(--agent-text, #1c2430);
}

.agent-composer__model-menu.is-root {
  width: min(240px, calc(100vw - 24px));
}

.agent-composer__model-nav {
  display: flex;
  align-items: center;
  gap: 6px;
  width: auto;
  min-width: 100%;
  height: 34px;
  padding: 0 8px;
  border: 0;
  border-radius: 10px;
  outline: none;
  background: transparent;
  color: var(--agent-text, #1c2430);
  font: inherit;
  font-size: 13px;
  font-weight: 400;
  line-height: 20px;
  text-align: left;
  cursor: pointer;
  transition: background 120ms ease;
}

.agent-composer__model-nav:hover,
.agent-composer__model-nav:focus-visible {
  background: var(--agent-surface-hover, #eef1f5);
}

.agent-composer__model-nav-label {
  flex: none;
  white-space: nowrap;
}

.agent-composer__model-nav-value {
  flex: 1 1 auto;
  min-width: 0;
  overflow: hidden;
  color: var(--agent-muted, #657083);
  text-align: right;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent-composer__model-nav-chevron {
  width: 12px;
  height: 12px;
  flex: none;
  color: var(--agent-muted, #657083);
}

.agent-composer__model-search {
  position: relative;
  display: flex;
  flex: none;
  margin: 2px 0 3px;
}

.agent-composer__model-search-input {
  display: block;
  width: 100%;
  height: 32px;
  padding: 5px 30px 5px 7px;
  border: 0;
  border-radius: 9px;
  outline: none;
  background: transparent;
  color: var(--agent-text, #1c2430);
  font: inherit;
  font-size: 12px;
  line-height: 20px;
  appearance: none;
  -webkit-appearance: none;
}

.agent-composer__model-search-input::placeholder {
  color: var(--agent-muted, #657083);
}

.agent-composer__model-search-input::-webkit-search-cancel-button,
.agent-composer__model-search-input::-webkit-search-decoration {
  display: none;
  appearance: none;
  -webkit-appearance: none;
}

.agent-composer__model-search-clear {
  position: absolute;
  top: 50%;
  right: 4px;
  display: grid;
  place-items: center;
  width: 24px;
  height: 24px;
  padding: 0;
  border: 0;
  border-radius: 50%;
  background: transparent;
  color: var(--agent-muted, #657083);
  cursor: pointer;
  transform: translateY(-50%);
  transition: background 120ms ease, color 120ms ease;
}

.agent-composer__model-search-clear:hover,
.agent-composer__model-search-clear:focus-visible {
  outline: none;
  background: var(--agent-surface-hover, #eef1f5);
  color: var(--agent-text, #1c2430);
}

.agent-composer__model-search-clear svg {
  width: 12px;
  height: 12px;
}

.agent-composer__model-options {
  display: flex;
  flex-direction: column;
  gap: 2px;
  width: 100%;
  min-height: 0;
  overflow-x: hidden;
  overflow-y: auto;
  scrollbar-color: transparent transparent;
  scrollbar-width: thin;
  transition: scrollbar-color 160ms ease;
}

.agent-composer__model-group {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.agent-composer__model-group + .agent-composer__model-group {
  margin-top: 2px;
  padding-top: 5px;
  border-top: 0.5px solid var(--agent-border, #dfe3ea);
}

.agent-composer__model-group-label {
  padding: 2px 7px;
  overflow: hidden;
  color: var(--agent-muted, #657083);
  font-size: 11px;
  font-weight: 600;
  line-height: 16px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent-composer__model-options:hover,
.agent-composer__model-options:focus-within {
  scrollbar-color: var(--agent-scrollbar-thumb, rgba(100, 116, 139, 0.35)) transparent;
}

.agent-composer__model-options::-webkit-scrollbar {
  width: 4px;
}

.agent-composer__model-options::-webkit-scrollbar-track {
  background: transparent;
}

.agent-composer__model-options::-webkit-scrollbar-thumb {
  border-radius: 999px;
  background: transparent;
  transition: background 160ms ease;
}

.agent-composer__model-options:hover::-webkit-scrollbar-thumb,
.agent-composer__model-options:focus-within::-webkit-scrollbar-thumb {
  background: var(--agent-scrollbar-thumb, rgba(100, 116, 139, 0.35));
}

.agent-composer__model-option,
.agent-composer__reasoning-option {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  width: auto;
  min-width: 100%;
  min-height: 34px;
  padding: 5px 7px;
  border: 0;
  border-radius: 10px;
  outline: none;
  background: transparent;
  color: var(--agent-text, #1c2430);
  font: inherit;
  font-size: 13px;
  font-weight: 400;
  line-height: 18px;
  text-align: left;
  cursor: pointer;
  transition: background 120ms ease;
}

.agent-composer__model-option:hover,
.agent-composer__model-option:focus-visible,
.agent-composer__model-option.is-active,
.agent-composer__reasoning-option:hover,
.agent-composer__reasoning-option:focus-visible,
.agent-composer__reasoning-option.is-active {
  background: var(--agent-surface-hover, #eef1f5);
}

.agent-composer__model-option.is-selected,
.agent-composer__reasoning-option.is-selected {
  color: var(--agent-text, #1c2430);
}

.agent-composer__model-option-name {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.agent-composer__model-option svg,
.agent-composer__reasoning-option svg {
  width: 14px;
  height: 14px;
  flex: none;
  color: var(--agent-text, #1c2430);
}

.agent-composer__model-empty {
  margin: 0;
  padding: 8px;
  color: var(--agent-muted, #657083);
  font-size: 12px;
  line-height: 18px;
}

.agent-composer__action {
  display: grid;
  place-items: center;
  width: 32px;
  height: 32px;
  flex: none;
  padding: 0;
  border: 0;
  border-radius: 50%;
  background: var(--agent-accent, #2563eb);
  color: var(--agent-accent-contrast, #ffffff);
  cursor: pointer;
  transition: transform 140ms cubic-bezier(0.34, 1.56, 0.64, 1), background 120ms ease, opacity 120ms ease;
}

.agent-composer__action svg {
  width: 15px;
  height: 15px;
}

.agent-composer__icon {
  animation: agent-composer-icon-in 180ms cubic-bezier(0.34, 1.56, 0.64, 1) both;
}

.agent-composer__action:hover:not(:disabled) {
  background: var(--agent-accent-hover, #1d4ed8);
  transform: translateY(-1px) scale(1.04);
}

.agent-composer__action:active:not(:disabled) {
  transform: translateY(0) scale(0.92);
}

.agent-composer__action:focus-visible {
  outline: 2px solid var(--agent-accent, #2563eb);
  outline-offset: 2px;
}

.agent-composer__action:disabled {
  cursor: not-allowed;
  opacity: 0.4;
  transform: none;
}

.agent-model-menu-enter-active,
.agent-model-menu-leave-active {
  transform-origin: bottom right;
  transition: opacity 140ms ease, transform 170ms cubic-bezier(0.22, 1, 0.36, 1);
}

.agent-model-menu-enter-from,
.agent-model-menu-leave-to {
  opacity: 0;
  transform: translateY(4px) scale(0.98);
}

.agent-composer__sr-only {
  position: absolute;
  width: 1px;
  height: 1px;
  padding: 0;
  margin: -1px;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
  border: 0;
}

@keyframes agent-chip-in {
  from {
    opacity: 0;
    transform: translateY(3px) scale(0.92);
  }
  to {
    opacity: 1;
    transform: translateY(0) scale(1);
  }
}

@keyframes agent-composer-icon-in {
  from {
    opacity: 0;
    transform: scale(0.65) rotate(-12deg);
  }
  to {
    opacity: 1;
    transform: scale(1) rotate(0deg);
  }
}

@media (prefers-reduced-motion: reduce) {
  .agent-composer__chip,
  .agent-composer__icon {
    animation: none;
  }

  .agent-composer__chip,
  .agent-composer__chip-remove,
  .agent-composer__field,
  .agent-composer__model-trigger,
  .agent-composer__model-chevron,
  .agent-composer__model-search-clear,
  .agent-composer__model-nav,
  .agent-composer__model-options,
  .agent-composer__model-option,
  .agent-composer__reasoning-option,
  .agent-model-menu-enter-active,
  .agent-model-menu-leave-active,
  .agent-composer__action {
    transition: none;
  }
}
</style>
