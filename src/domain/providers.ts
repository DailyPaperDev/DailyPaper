import { translate as t } from "../i18n";
import type { AiProviderType } from "../types/api";

export type ProviderType = AiProviderType;

interface ProviderOption {
  value: ProviderType;
  label: string;
  baseUrl: string;
  modelHint: string;
}

const PROVIDER_BASES: Array<{
  value: ProviderType;
  labelKey: string;
  legacyLabelKey?: string;
  modelHintKey: string;
  baseUrl: string;
}> = [
  {
    value: "openai-compatible",
    labelKey: "settingsPage.ai.providerTypeResponses",
    legacyLabelKey: "providers.openaiCompatible",
    modelHintKey: "providers.modelHintOpenAI",
    baseUrl: "https://api.openai.com/v1",
  },
  {
    value: "openai-completions",
    labelKey: "settingsPage.ai.providerTypeCompletions",
    modelHintKey: "providers.modelHintOpenAI",
    baseUrl: "https://api.openai.com/v1",
  },
  {
    value: "anthropic",
    labelKey: "providers.anthropic",
    modelHintKey: "providers.modelHintAnthropic",
    baseUrl: "https://api.anthropic.com",
  },
  {
    value: "gemini",
    labelKey: "providers.gemini",
    modelHintKey: "providers.modelHintGemini",
    baseUrl: "https://generativelanguage.googleapis.com",
  },
];

function providerOptionFrom(
  item: (typeof PROVIDER_BASES)[number],
  legacyLabel = false,
): ProviderOption {
  return {
    value: item.value,
    label: t(legacyLabel && item.legacyLabelKey ? item.legacyLabelKey : item.labelKey),
    baseUrl: item.baseUrl,
    modelHint: t(item.modelHintKey),
  };
}

/** Legacy provider choices kept for compatibility with existing callers. */
export function providerOptions(): ProviderOption[] {
  return PROVIDER_BASES
    .filter((item) => item.value !== "openai-completions")
    .map((item) => providerOptionFrom(item, true));
}

/** Selectable provider protocols, including OpenAI Completions and Responses. */
export function providerTypeOptions(): ProviderOption[] {
  return PROVIDER_BASES.map((item) => providerOptionFrom(item));
}

export function providerOption(type: string): ProviderOption {
  return providerTypeOptions().find((item) => item.value === type) || providerTypeOptions()[0];
}

export function providerTypeOption(type: string): ProviderOption {
  return providerOption(type);
}

/** Fill the conventional endpoint/model hint when switching provider types. */
export function switchProviderDefaults(
  previousType: string,
  nextType: string,
  currentBaseUrl: string,
  currentModel: string,
): { baseUrl: string; model: string } {
  const previous = providerOption(previousType);
  const next = providerOption(nextType);
  const knownUrls = PROVIDER_BASES.map((item) => item.baseUrl);
  const baseUrl = !currentBaseUrl.trim() || knownUrls.includes(currentBaseUrl.trim())
    ? next.baseUrl
    : currentBaseUrl;
  const model = previous.value === next.value ? currentModel : "";
  return { baseUrl, model };
}
