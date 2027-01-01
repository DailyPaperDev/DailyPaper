<script setup lang="ts">
import { computed } from "vue";
import "../../styles/agent-context.css";
import { currentLocale } from "../../i18n";
import {
  agentContextIsCompressing,
  agentContextThreshold,
  agentContextUsagePercent,
  agentContextUsedTokens,
  agentContextWindowTokens,
  formatAgentContextCopy,
  formatAgentContextExactTokenCount,
  formatAgentContextTokenCount,
  resolveAgentContextCopy,
  type AgentContextCopy,
  type AgentContextStatus,
} from "../../types/agentContext";
import AppIcon from "../ui/AppIcon.vue";

const props = withDefaults(defineProps<{
  status?: AgentContextStatus | null;
  loading?: boolean;
  compressing?: boolean;
  disabled?: boolean;
  labels?: Partial<AgentContextCopy>;
}>(), {
  status: null,
  loading: false,
  compressing: false,
  disabled: false,
  labels: () => ({}),
});

const emit = defineEmits<{
  (event: "open"): void;
}>();

const locale = computed(() => currentLocale());
const copy = computed(() => resolveAgentContextCopy(locale.value, props.labels));
const windowTokens = computed(() => agentContextWindowTokens(props.status));
const usedTokens = computed(() => agentContextUsedTokens(props.status));
const usagePercent = computed(() => agentContextUsagePercent(props.status));
const thresholdTokens = computed(() => agentContextThreshold(props.status));
const isCompressing = computed(() => props.compressing || agentContextIsCompressing(props.status));
const isLoading = computed(() => props.loading && !props.status);

const percentValue = computed(() => {
  if (usagePercent.value !== undefined) return Math.round(usagePercent.value);
  const window = windowTokens.value;
  const used = usedTokens.value;
  if (window && used !== undefined) return Math.round(Math.min(100, Math.max(0, (used / window) * 100)));
  return 0;
});

const displayPercent = computed(() => `${percentValue.value}%`);

const tokensText = computed(() => {
  const window = windowTokens.value;
  const used = usedTokens.value;
  if (window && used !== undefined) {
    return `${formatAgentContextTokenCount(used, locale.value)}/${formatAgentContextTokenCount(window, locale.value)}`;
  }
  if (window) return `—/${formatAgentContextTokenCount(window, locale.value)}`;
  if (used !== undefined) return formatAgentContextTokenCount(used, locale.value);
  return "";
});

const toneClass = computed(() => {
  if (percentValue.value >= 90) return "is-critical";
  if (
    percentValue.value >= 75
    || (thresholdTokens.value !== undefined
      && usedTokens.value !== undefined
      && usedTokens.value >= thresholdTokens.value)
  ) {
    return "is-warn";
  }
  return "";
});

const ariaLabel = computed(() => {
  const text = copy.value;
  if (isLoading.value) return `${text.context}: ${text.loading}`;
  const window = windowTokens.value;
  const used = usedTokens.value;
  const usedText = formatAgentContextExactTokenCount(used, locale.value);
  const windowText = formatAgentContextExactTokenCount(window, locale.value);
  let label = text.context;
  if (usagePercent.value !== undefined && used !== undefined && window !== undefined) {
    label = formatAgentContextCopy(text.contextMeterAria, {
      percent: Math.round(usagePercent.value),
      used: usedText,
      window: windowText,
    });
  } else if (usagePercent.value !== undefined && used !== undefined) {
    label = formatAgentContextCopy(text.contextMeterAriaSingle, {
      percent: Math.round(usagePercent.value),
      used: usedText,
    });
  } else if (used !== undefined && window !== undefined) {
    label = formatAgentContextCopy(text.contextMeterAriaNoPercent, {
      used: usedText,
      window: windowText,
    });
  } else if (usagePercent.value !== undefined) {
    label = `${text.context} ${formatAgentContextCopy(text.contextUsage, {
      percent: Math.round(usagePercent.value),
    })}`;
  }
  return isCompressing.value ? `${label}; ${text.contextMeterAriaCompressing}` : label;
});

function openPanel(): void {
  emit("open");
}
</script>

<template>
  <button
    type="button"
    class="agent-context-meter"
    :class="[toneClass, { 'is-compressing': isCompressing, 'is-loading': isLoading }]"
    :disabled="disabled"
    :aria-label="ariaLabel"
    :title="ariaLabel"
    :aria-busy="isCompressing || isLoading ? 'true' : undefined"
    aria-haspopup="dialog"
    @click="openPanel"
  >
    <span
      class="agent-context-meter__ring"
      :style="{ '--agent-context-percent': String(percentValue) }"
      aria-hidden="true"
    />
    <span class="agent-context-meter__percent">{{ displayPercent }}</span>
    <span v-if="tokensText" class="agent-context-meter__tokens">{{ tokensText }}</span>
    <AppIcon
      v-if="isCompressing"
      class="agent-context-meter__spinner"
      name="loader-circle"
      spinning
    />
    <span v-if="isCompressing" class="agent-context-meter__state">{{ copy.compressing }}</span>
    <span v-else-if="isLoading" class="agent-context-meter__state">{{ copy.loading }}</span>
  </button>
</template>
