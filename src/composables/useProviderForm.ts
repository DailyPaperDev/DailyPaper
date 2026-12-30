import { computed, ref } from "vue";
import { providerOption, switchProviderDefaults, type ProviderType } from "../domain/providers";
import type { ProviderInput } from "../services/aiproviders";
import type { AiProvider, AiProviderModelSpec } from "../types/api";

export interface ProviderFormState {
  name: string;
  providerType: ProviderType;
  baseUrl: string;
  model: string;
  models: string[];
  modelSpecs: AiProviderModelSpec[];
  apiKey: string;
  isDefault: boolean;
}

type ProviderValidationError = "apiKey" | "fields" | null;
export type ProviderModelValidationError = "empty" | "duplicate" | "max" | null;
export type ProviderModelSpecField = "contextWindow" | "maxOutputTokens";
export type ProviderModelSpecValidationError =
  | { type: "invalidPositiveInteger"; modelId: string; field: ProviderModelSpecField }
  | { type: "outputNotLessThanContext"; modelId: string };

export interface ProviderModelSpecDraft {
  id: string;
  contextWindow?: number | string | null;
  maxOutputTokens?: number | string | null;
}

export const MAX_PROVIDER_MODELS = 32;
export const MAX_PROVIDER_MODEL_LIMIT = 4_294_967_295;

export interface ProviderModelSpecRenameTracker {
  lastModel: string;
  placementId: string;
}

export interface ProviderModelSpecRenameUpdate {
  specs: AiProviderModelSpec[];
  tracker: ProviderModelSpecRenameTracker | null;
  changed: boolean;
}

export interface ProviderModelSpecRenameResolution {
  specs: AiProviderModelSpec[];
  trackers: (ProviderModelSpecRenameTracker | null)[];
  changed: boolean;
}

const DEFAULT_TYPE: ProviderType = "openai-compatible";

function emptyForm(): ProviderFormState {
  return {
    name: "",
    providerType: DEFAULT_TYPE,
    baseUrl: providerOption(DEFAULT_TYPE).baseUrl,
    model: "",
    models: [],
    modelSpecs: [],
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

function isBlankSpecValue(value: unknown): boolean {
  return value === undefined
    || value === null
    || (typeof value === "string" && value.trim() === "");
}

function parsePositiveInteger(value: unknown): number | undefined {
  if (isBlankSpecValue(value)) return undefined;
  if (typeof value === "number") {
    return Number.isInteger(value) && value >= 1 && value <= MAX_PROVIDER_MODEL_LIMIT
      ? value
      : undefined;
  }
  if (typeof value === "string") {
    const parsed = Number(value.trim());
    return Number.isInteger(parsed) && parsed >= 1 && parsed <= MAX_PROVIDER_MODEL_LIMIT
      ? parsed
      : undefined;
  }
  return undefined;
}

export function advanceProviderModelSpecRename(
  specs: readonly AiProviderModelSpec[],
  tracker: ProviderModelSpecRenameTracker | null,
  previousModel: string,
  nextModel: string,
  occupiedModels: readonly string[] = [],
): ProviderModelSpecRenameUpdate {
  const previous = previousModel.trim();
  const next = nextModel.trim();
  const placementId = tracker && tracker.lastModel === previous
    ? tracker.placementId
    : previous;
  if (!placementId) {
    return { specs: [...specs], tracker: null, changed: false };
  }
  const sourceIndex = specs.findIndex((spec) => spec.id.trim() === placementId);
  if (sourceIndex < 0) {
    return { specs: [...specs], tracker: null, changed: false };
  }
  if (!next || next === placementId) {
    return {
      specs: [...specs],
      tracker: { lastModel: next, placementId },
      changed: false,
    };
  }
  const targetIndex = specs.findIndex((spec) => spec.id.trim() === next);
  const targetOccupied = occupiedModels.some((model) => model.trim() === next);
  if (targetOccupied || (targetIndex >= 0 && targetIndex !== sourceIndex)) {
    return {
      specs: [...specs],
      tracker: { lastModel: next, placementId },
      changed: false,
    };
  }
  return {
    specs: specs.map((spec, index) => (index === sourceIndex ? { ...spec, id: next } : spec)),
    tracker: { lastModel: next, placementId: next },
    changed: true,
  };
}

export function resolveProviderModelSpecRenames(
  specs: readonly AiProviderModelSpec[],
  trackers: readonly (ProviderModelSpecRenameTracker | null)[],
  models: readonly string[],
): ProviderModelSpecRenameResolution {
  let nextSpecs = specs.map((spec) => ({ ...spec }));
  const nextTrackers = models.map((_, index) => trackers[index] ?? null);
  let changed = false;
  const maxPasses = Math.max(1, models.length + 1);

  for (let pass = 0; pass < maxPasses; pass += 1) {
    let progressed = false;
    for (let rowIndex = 0; rowIndex < models.length; rowIndex += 1) {
      const tracker = nextTrackers[rowIndex];
      if (!tracker) continue;
      const target = models[rowIndex]?.trim() ?? "";
      if (!target) continue;
      const placementId = tracker.placementId.trim();
      if (!placementId || target === placementId) {
        nextTrackers[rowIndex] = null;
        progressed = true;
        continue;
      }
      const otherModels = models
        .filter((_, index) => index !== rowIndex)
        .map((model) => model.trim())
        .filter(Boolean);
      if (otherModels.includes(target)) continue;
      const sourceIndex = nextSpecs.findIndex((spec) => spec.id.trim() === placementId);
      if (sourceIndex < 0) {
        nextTrackers[rowIndex] = null;
        progressed = true;
        continue;
      }
      const targetIndex = nextSpecs.findIndex(
        (spec, index) => index !== sourceIndex && spec.id.trim() === target,
      );
      if (targetIndex >= 0) {
        const sourceShared = otherModels.includes(placementId)
          || nextTrackers.some(
            (other, index) => index !== rowIndex && other?.placementId.trim() === placementId,
          );
        if (!sourceShared) {
          nextSpecs.splice(sourceIndex, 1);
          changed = true;
        }
        nextTrackers[rowIndex] = null;
        progressed = true;
        continue;
      }
      nextSpecs = nextSpecs.map((spec, index) => (
        index === sourceIndex ? { ...spec, id: target } : spec
      ));
      nextTrackers[rowIndex] = null;
      changed = true;
      progressed = true;
    }
    if (!progressed) break;
  }

  return { specs: nextSpecs, trackers: nextTrackers, changed };
}

export function validateProviderModelSpecs(
  specs: readonly ProviderModelSpecDraft[],
): ProviderModelSpecValidationError | null {
  for (const spec of specs) {
    const modelId = typeof spec?.id === "string" ? spec.id.trim() : "";
    let contextWindow: number | undefined;
    if (!isBlankSpecValue(spec?.contextWindow)) {
      contextWindow = parsePositiveInteger(spec.contextWindow);
      if (contextWindow === undefined) {
        return { type: "invalidPositiveInteger", modelId, field: "contextWindow" };
      }
    }
    let maxOutputTokens: number | undefined;
    if (!isBlankSpecValue(spec?.maxOutputTokens)) {
      maxOutputTokens = parsePositiveInteger(spec.maxOutputTokens);
      if (maxOutputTokens === undefined) {
        return { type: "invalidPositiveInteger", modelId, field: "maxOutputTokens" };
      }
    }
    if (contextWindow !== undefined && maxOutputTokens !== undefined && maxOutputTokens >= contextWindow) {
      return { type: "outputNotLessThanContext", modelId };
    }
  }
  return null;
}

export function normalizeProviderModelSpecs(
  specs: readonly ProviderModelSpecDraft[] | undefined,
  allowedModels?: readonly string[],
): AiProviderModelSpec[] {
  const allowedOrder = allowedModels
    ? [...new Set(allowedModels.map((model) => model.trim()).filter(Boolean))]
    : null;
  const allowed = allowedOrder ? new Set(allowedOrder) : null;
  const byId = new Map<string, AiProviderModelSpec>();
  for (const spec of specs ?? []) {
    const id = typeof spec?.id === "string" ? spec.id.trim() : "";
    if (!id || (allowed && !allowed.has(id))) continue;
    const contextWindow = parsePositiveInteger(spec.contextWindow);
    const maxOutputTokens = parsePositiveInteger(spec.maxOutputTokens);
    if (contextWindow === undefined && maxOutputTokens === undefined) {
      byId.delete(id);
      continue;
    }
    const normalized: AiProviderModelSpec = { id };
    if (contextWindow !== undefined) normalized.contextWindow = contextWindow;
    if (maxOutputTokens !== undefined) normalized.maxOutputTokens = maxOutputTokens;
    byId.set(id, normalized);
  }
  if (!allowedOrder) return [...byId.values()];
  return allowedOrder.flatMap((id) => {
    const spec = byId.get(id);
    return spec ? [spec] : [];
  });
}

export function providerModelSpecsForModels(
  specs: readonly AiProviderModelSpec[] | undefined,
  defaultModel: string,
  extraModels: readonly string[] = [],
): AiProviderModelSpec[] {
  const modelKeys = new Set(
    [defaultModel, ...extraModels]
      .map((model) => model.trim())
      .filter(Boolean),
  );
  return (specs ?? []).filter((spec) => modelKeys.has(spec.id.trim()));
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
    const providerModels = provider
      ? normalizeModels([provider.model, ...(provider.models ?? [])])
      : [];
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
      modelSpecs: provider
        ? normalizeProviderModelSpecs(provider.modelSpecs ?? [], providerModels)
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
    if (typeChanged) {
      form.value.models = [];
      form.value.modelSpecs = [];
    }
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
    const models = normalizeModels([model, ...form.value.models]);
    const input: ProviderInput = {
      name: form.value.name.trim(),
      providerType: form.value.providerType,
      baseUrl: form.value.baseUrl.trim(),
      model,
      models,
      modelSpecs: normalizeProviderModelSpecs(form.value.modelSpecs, models),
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
