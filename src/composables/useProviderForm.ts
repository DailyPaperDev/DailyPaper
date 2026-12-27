import { computed, ref } from "vue";
import { providerOption, switchProviderDefaults, type ProviderType } from "../domain/providers";
import type { ProviderInput } from "../services/aiproviders";
import type { AiProvider } from "../types/api";

export interface ProviderFormState {
  name: string;
  providerType: ProviderType;
  baseUrl: string;
  model: string;
  models: string[];
  apiKey: string;
  isDefault: boolean;
}

type ProviderValidationError = "apiKey" | "fields" | null;
export type ProviderModelValidationError = "empty" | "duplicate" | "max" | null;

export const MAX_PROVIDER_MODELS = 32;

const DEFAULT_TYPE: ProviderType = "openai-compatible";

function emptyForm(): ProviderFormState {
  return {
    name: "",
    providerType: DEFAULT_TYPE,
    baseUrl: providerOption(DEFAULT_TYPE).baseUrl,
    model: "",
    models: [],
    apiKey: "",
    isDefault: false,
  };
}

function normalizeModels(values: readonly string[]): string[] {
  const models: string[] = [];
  for (const value of values) {
    const model = value.trim();
    if (!model || models.includes(model)) continue;
    models.push(model);
  }
  return models;
}

export function validateProviderModels(
  defaultModel: string,
  extraModels: readonly string[],
): ProviderModelValidationError {
  const rows = [defaultModel, ...extraModels].map((value) => value.trim());
  if (rows.length > MAX_PROVIDER_MODELS) return "max";
  if (rows.some((value) => !value)) return "empty";
  if (new Set(rows).size !== rows.length) return "duplicate";
  return null;
}

/**
 * Shared AI provider form state: editing/create hydration, provider-type defaults,
 * field validation and payload construction. Pages own persistence and toasts.
 */
export function useProviderForm(defaultName: () => string) {
  const form = ref<ProviderFormState>(emptyForm());
  const editing = ref<AiProvider | null>(null);
  const previousType = ref<ProviderType>(DEFAULT_TYPE);

  const fieldsComplete = computed(() => Boolean(
    form.value.name.trim() && form.value.model.trim() && form.value.baseUrl.trim(),
  ));

  function reset(provider: AiProvider | null, fallback: AiProvider | null = null): void {
    const base = provider ?? fallback;
    const type = base?.providerType ?? DEFAULT_TYPE;
    editing.value = provider;
    previousType.value = type;
    form.value = {
      name: provider ? provider.name : (fallback?.name || defaultName()),
      providerType: type,
      baseUrl: provider ? provider.baseUrl : (fallback?.baseUrl || providerOption(type).baseUrl),
      model: provider ? provider.model : "",
      models: provider
        ? normalizeModels(provider.models ?? []).filter((model) => model !== provider.model)
        : [],
      apiKey: "",
      isDefault: provider ? provider.isDefault : (!fallback || fallback.isDefault),
    };
  }

  function changeType(value: string): void {
    const next = value as ProviderType;
    form.value.providerType = next;
    const typeChanged = previousType.value !== next;
    const defaults = switchProviderDefaults(previousType.value, next, form.value.baseUrl, form.value.model);
    form.value.baseUrl = defaults.baseUrl;
    form.value.model = defaults.model;
    if (typeChanged) form.value.models = [];
    previousType.value = next;
  }

  function syncEditing(provider: AiProvider | null): void {
    editing.value = provider;
  }

  function clearApiKey(): void {
    form.value.apiKey = "";
  }

  function validationError(requireApiKey: boolean): ProviderValidationError {
    if (requireApiKey && !form.value.apiKey.trim()) return "apiKey";
    return fieldsComplete.value ? null : "fields";
  }

  function buildInput(options: {
    includeApiKey?: boolean;
    isDefault?: boolean;
    clearApiKey?: boolean;
  } = {}): ProviderInput {
    const model = form.value.model.trim();
    const input: ProviderInput = {
      name: form.value.name.trim(),
      providerType: form.value.providerType,
      baseUrl: form.value.baseUrl.trim(),
      model,
      models: normalizeModels([model, ...form.value.models]),
      apiKey: options.includeApiKey === false ? "" : form.value.apiKey.trim(),
      isDefault: options.isDefault ?? form.value.isDefault,
    };
    if (options.clearApiKey === true) input.clearApiKey = true;
    return input;
  }

  return {
    form,
    editing,
    fieldsComplete,
    reset,
    changeType,
    syncEditing,
    clearApiKey,
    validationError,
    buildInput,
  };
}
