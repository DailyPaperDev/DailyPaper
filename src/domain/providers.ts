import { translate as t } from "../i18n";

export type ProviderType = "openai-compatible" | "anthropic" | "gemini";

export interface ProviderOption {
  value: ProviderType;
  label: string;
  baseUrl: string;
  modelHint: string;
}

const PROVIDER_BASES: Array<{ value: ProviderType; labelKey: string; modelHintKey: string; baseUrl: string }> = [
  {
    value: "openai-compatible",
    labelKey: "providers.openaiCompatible",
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

export function providerOptions(): ProviderOption[] {
  return PROVIDER_BASES.map((item) => ({
    value: item.value,
    label: t(item.labelKey),
    baseUrl: item.baseUrl,
    modelHint: t(item.modelHintKey),
  }));
}

export function providerOption(type: string): ProviderOption {
  return providerOptions().find((item) => item.value === type) || providerOptions()[0];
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
