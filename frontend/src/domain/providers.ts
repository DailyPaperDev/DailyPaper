export type ProviderType = "openai-compatible" | "anthropic" | "gemini";

export interface ProviderOption {
  value: ProviderType;
  label: string;
  baseUrl: string;
  modelHint: string;
}

export const PROVIDER_OPTIONS: ProviderOption[] = [
  {
    value: "openai-compatible",
    label: "OpenAI 兼容",
    baseUrl: "https://api.openai.com/v1",
    modelHint: "例如 gpt-4o-mini / deepseek-chat",
  },
  {
    value: "anthropic",
    label: "Anthropic",
    baseUrl: "https://api.anthropic.com",
    modelHint: "例如 claude-sonnet-4-5",
  },
  {
    value: "gemini",
    label: "Gemini",
    baseUrl: "https://generativelanguage.googleapis.com",
    modelHint: "例如 gemini-2.5-flash",
  },
];

export function providerOption(type: string): ProviderOption {
  return PROVIDER_OPTIONS.find((item) => item.value === type) || PROVIDER_OPTIONS[0];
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
  const knownUrls = PROVIDER_OPTIONS.map((item) => item.baseUrl);
  const baseUrl = !currentBaseUrl.trim() || knownUrls.includes(currentBaseUrl.trim())
    ? next.baseUrl
    : currentBaseUrl;
  const model = previous.value === next.value ? currentModel : "";
  return { baseUrl, model };
}
