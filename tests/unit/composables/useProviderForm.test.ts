import { describe, expect, it, vi } from "vitest";
import {
  advanceProviderModelSpecRename,
  MAX_PROVIDER_MODEL_LIMIT,
  MAX_PROVIDER_MODELS,
  normalizeProviderModelSpecs,
  providerModelSpecsForModels,
  resolveProviderModelSpecRenames,
  useProviderForm,
  validateProviderModelSpecs,
  validateProviderModels,
} from "../../../src/composables/useProviderForm";
import type { AiProvider } from "../../../src/types/api";

function provider(overrides: Partial<AiProvider> = {}): AiProvider {
  return {
    id: "prov-1",
    name: "My Provider",
    providerType: "anthropic",
    baseUrl: "https://api.anthropic.com",
    model: "claude-sonnet-4-5",
    apiKeyHint: "sk-...1234",
    configured: true,
    isDefault: true,
    ...overrides,
  };
}

describe("useProviderForm", () => {
  it("starts with an empty openai-compatible form", () => {
    const form = useProviderForm(() => "Default Provider");
    expect(form.form.value).toEqual({
      name: "",
      providerType: "openai-compatible",
      baseUrl: "https://api.openai.com/v1",
      model: "",
      models: [],
      modelSpecs: [],
      apiKey: "",
      isDefault: false,
    });
    expect(form.editing.value).toBeNull();
    expect(form.fieldsComplete.value).toBe(false);
  });

  it("resets to the default name for a new provider", () => {
    const form = useProviderForm(() => "Default Provider");
    form.reset(null);
    expect(form.form.value.name).toBe("Default Provider");
    expect(form.form.value.isDefault).toBe(true);
    expect(form.form.value.baseUrl).toBe("https://api.openai.com/v1");
    expect(form.editing.value).toBeNull();
  });

  it("hydrates the form when editing an existing provider", () => {
    const form = useProviderForm(() => "Default Provider");
    const existing = provider();
    form.reset(existing);
    expect(form.editing.value).toEqual(existing);
    expect(form.form.value).toEqual({
      name: "My Provider",
      providerType: "anthropic",
      baseUrl: "https://api.anthropic.com",
      model: "claude-sonnet-4-5",
      models: [],
      modelSpecs: [],
      apiKey: "",
      isDefault: true,
    });
    expect(form.form.value.apiKey).toBe("");
  });

  it("uses a fallback provider's identity when creating a new provider", () => {
    const form = useProviderForm(() => "Default Provider");
    const fallback = provider({
      id: "prov-2",
      name: "Fallback Name",
      providerType: "gemini",
      baseUrl: "https://generativelanguage.googleapis.com",
      isDefault: false,
    });
    form.reset(null, fallback);
    expect(form.editing.value).toBeNull();
    expect(form.form.value).toEqual({
      name: "Fallback Name",
      providerType: "gemini",
      baseUrl: "https://generativelanguage.googleapis.com",
      model: "",
      models: [],
      modelSpecs: [],
      apiKey: "",
      isDefault: false,
    });
  });

  it("keeps the fallback name when it is empty by falling back to the default name", () => {
    const form = useProviderForm(() => "Default Provider");
    form.reset(null, provider({ name: "", providerType: "openai-compatible", baseUrl: "" }));
    expect(form.form.value.name).toBe("Default Provider");
    expect(form.form.value.baseUrl).toBe("https://api.openai.com/v1");
  });

  it("switches provider type defaults and clears models when the type changes", () => {
    const form = useProviderForm(() => "Name");
    form.form.value.model = "gpt-4o-mini";
    form.form.value.models = ["gpt-4o", "gpt-4.1"];
    form.form.value.modelSpecs = [{ id: "gpt-4o-mini", contextWindow: 128000 }];
    form.changeType("anthropic");
    expect(form.form.value.providerType).toBe("anthropic");
    expect(form.form.value.baseUrl).toBe("https://api.anthropic.com");
    expect(form.form.value.model).toBe("");
    expect(form.form.value.models).toEqual([]);
    expect(form.form.value.modelSpecs).toEqual([]);

    form.form.value.model = "claude-sonnet-4-5";
    form.form.value.baseUrl = "https://proxy.example/v1";
    form.changeType("gemini");
    expect(form.form.value.baseUrl).toBe("https://proxy.example/v1");
    expect(form.form.value.model).toBe("");

    form.form.value.model = "gemini-2.0-flash";
    form.changeType("gemini");
    expect(form.form.value.model).toBe("gemini-2.0-flash");
  });

  it("replaces a known default base URL when switching types", () => {
    const form = useProviderForm(() => "Name");
    form.form.value.baseUrl = "https://api.openai.com/v1";
    form.changeType("gemini");
    expect(form.form.value.baseUrl).toBe("https://generativelanguage.googleapis.com");
  });

  it("tracks editing state and clears the API key independently", () => {
    const form = useProviderForm(() => "Name");
    form.form.value.apiKey = "sk-secret";
    form.syncEditing(provider());
    expect(form.editing.value?.id).toBe("prov-1");
    form.clearApiKey();
    expect(form.form.value.apiKey).toBe("");
    form.syncEditing(null);
    expect(form.editing.value).toBeNull();
  });

  it("validates required fields and optional API keys", () => {
    const form = useProviderForm(() => "Name");
    expect(form.validationError(false)).toBe("fields");
    expect(form.validationError(true)).toBe("apiKey");

    form.form.value.apiKey = "  sk-key  ";
    expect(form.validationError(true)).toBe("fields");
    expect(form.validationError(false)).toBe("fields");

    form.form.value.name = "  Provider  ";
    form.form.value.model = "  model  ";
    form.form.value.baseUrl = "  https://api.example/v1  ";
    expect(form.fieldsComplete.value).toBe(true);
    expect(form.validationError(false)).toBeNull();
    expect(form.validationError(true)).toBeNull();

    form.form.value.apiKey = "   ";
    expect(form.validationError(true)).toBe("apiKey");
  });

  it("builds trimmed provider input with optional API key and default overrides", () => {
    const form = useProviderForm(() => "Name");
    form.form.value.name = "  Provider  ";
    form.form.value.providerType = "anthropic";
    form.form.value.baseUrl = "  https://api.anthropic.com  ";
    form.form.value.model = "  claude  ";
    form.form.value.models = [" claude ", "claude-sonnet", "claude-sonnet", " "];
    form.form.value.apiKey = "  sk-key  ";
    form.form.value.isDefault = false;

    expect(form.buildInput()).toEqual({
      name: "Provider",
      providerType: "anthropic",
      baseUrl: "https://api.anthropic.com",
      model: "claude",
      models: ["claude", "claude-sonnet"],
      modelSpecs: [],
      apiKey: "sk-key",
      isDefault: false,
    });
    expect(form.buildInput({ includeApiKey: false, isDefault: true })).toEqual({
      name: "Provider",
      providerType: "anthropic",
      baseUrl: "https://api.anthropic.com",
      model: "claude",
      models: ["claude", "claude-sonnet"],
      modelSpecs: [],
      apiKey: "",
      isDefault: true,
    });
    expect(form.buildInput({ includeApiKey: false, clearApiKey: true })).toEqual({
      name: "Provider",
      providerType: "anthropic",
      baseUrl: "https://api.anthropic.com",
      model: "claude",
      models: ["claude", "claude-sonnet"],
      modelSpecs: [],
      apiKey: "",
      isDefault: false,
      clearApiKey: true,
    });
  });

  it("hydrates model specs in configured model order and drops unknown models", () => {
    const form = useProviderForm(() => "Name");
    form.reset(provider({
      model: "claude-sonnet-4-5",
      models: ["claude-haiku"],
      modelSpecs: [
        { id: "not-configured", contextWindow: 10000 },
        { id: "claude-haiku", contextWindow: 100000 },
        { id: "claude-sonnet-4-5", contextWindow: 200000, maxOutputTokens: 8192 },
        { id: "claude-haiku", contextWindow: 120000, maxOutputTokens: 4096 },
      ],
    }));
    expect(form.form.value.modelSpecs).toEqual([
      { id: "claude-sonnet-4-5", contextWindow: 200000, maxOutputTokens: 8192 },
      { id: "claude-haiku", contextWindow: 120000, maxOutputTokens: 4096 },
    ]);
  });

  it("builds model specs filtered to current models with positive integer limits", () => {
    const form = useProviderForm(() => "Name");
    form.form.value.model = "model-a";
    form.form.value.models = ["model-b", "model-b", " "];
    form.form.value.modelSpecs = [
      { id: "model-a", contextWindow: 128000, maxOutputTokens: 8192 },
      { id: "model-b", contextWindow: 0 },
      { id: "not-selected", contextWindow: 64000 },
      { id: " model-a ", contextWindow: 256000, maxOutputTokens: 16384 },
      { id: "model-b", maxOutputTokens: 2048 },
    ];

    expect(form.buildInput().modelSpecs).toEqual([
      { id: "model-a", contextWindow: 256000, maxOutputTokens: 16384 },
      { id: "model-b", maxOutputTokens: 2048 },
    ]);

    form.form.value.modelSpecs = [];
    expect(form.buildInput().modelSpecs).toEqual([]);
  });

  it("validates model spec positive integers and output/context ordering", () => {
    expect(validateProviderModelSpecs([])).toBeNull();
    expect(validateProviderModelSpecs([
      { id: "model-a", contextWindow: undefined, maxOutputTokens: null },
      { id: "model-b", contextWindow: "128000", maxOutputTokens: "8192" },
    ])).toBeNull();
    expect(validateProviderModelSpecs([
      { id: "model-a", contextWindow: 0 },
    ])).toEqual({ type: "invalidPositiveInteger", modelId: "model-a", field: "contextWindow" });
    expect(validateProviderModelSpecs([
      { id: "model-a", maxOutputTokens: 1.5 },
    ])).toEqual({ type: "invalidPositiveInteger", modelId: "model-a", field: "maxOutputTokens" });
    expect(validateProviderModelSpecs([
      { id: "model-a", contextWindow: "abc" },
    ])).toEqual({ type: "invalidPositiveInteger", modelId: "model-a", field: "contextWindow" });
    expect(validateProviderModelSpecs([
      { id: "model-a", contextWindow: 8192, maxOutputTokens: 8192 },
    ])).toEqual({ type: "outputNotLessThanContext", modelId: "model-a" });
    expect(validateProviderModelSpecs([
      { id: "model-a", contextWindow: 8192, maxOutputTokens: 9000 },
    ])).toEqual({ type: "outputNotLessThanContext", modelId: "model-a" });

    expect(validateProviderModelSpecs([
      { id: "model-a", contextWindow: MAX_PROVIDER_MODEL_LIMIT, maxOutputTokens: MAX_PROVIDER_MODEL_LIMIT - 1 },
      { id: "model-b", contextWindow: String(MAX_PROVIDER_MODEL_LIMIT) },
    ])).toBeNull();
    expect(validateProviderModelSpecs([
      { id: "model-a", contextWindow: MAX_PROVIDER_MODEL_LIMIT + 1 },
    ])).toEqual({ type: "invalidPositiveInteger", modelId: "model-a", field: "contextWindow" });
    expect(validateProviderModelSpecs([
      { id: "model-a", maxOutputTokens: MAX_PROVIDER_MODEL_LIMIT + 1 },
    ])).toEqual({ type: "invalidPositiveInteger", modelId: "model-a", field: "maxOutputTokens" });
    expect(validateProviderModelSpecs([
      { id: "model-a", contextWindow: Number.NaN },
    ])).toEqual({ type: "invalidPositiveInteger", modelId: "model-a", field: "contextWindow" });
  });

  it("normalizes model specs within the Rust u32 limit", () => {
    expect(normalizeProviderModelSpecs([
      { id: "model-a", contextWindow: MAX_PROVIDER_MODEL_LIMIT + 1, maxOutputTokens: 4096 },
      { id: "model-b", contextWindow: MAX_PROVIDER_MODEL_LIMIT, maxOutputTokens: MAX_PROVIDER_MODEL_LIMIT - 1 },
      { id: "model-c", maxOutputTokens: 0 },
    ], ["model-a", "model-b", "model-c"])).toEqual([
      { id: "model-a", maxOutputTokens: 4096 },
      { id: "model-b", contextWindow: MAX_PROVIDER_MODEL_LIMIT, maxOutputTokens: MAX_PROVIDER_MODEL_LIMIT - 1 },
    ]);
  });

  it("selects model specs for only the currently configured models", () => {
    const specs = [
      { id: "model-a", contextWindow: 128000 },
      { id: " model-b ", maxOutputTokens: 4096 },
      { id: "removed-model", contextWindow: 0 },
    ];
    expect(providerModelSpecsForModels(specs, "model-a", ["model-b", " "])).toEqual([
      { id: "model-a", contextWindow: 128000 },
      { id: " model-b ", maxOutputTokens: 4096 },
    ]);
  });

  it("migrates a renamed model spec across intermediate name collisions", () => {
    const specs = [
      { id: "gpt-4", contextWindow: 8192, maxOutputTokens: 2048 },
      { id: "gpt-4o", contextWindow: 128000, maxOutputTokens: 8192 },
    ];
    const collision = advanceProviderModelSpecRename(specs, null, "gpt-4", "gpt-4o");
    expect(collision.changed).toBe(false);
    expect(collision.specs).toEqual(specs);
    expect(collision.tracker).toEqual({ lastModel: "gpt-4o", placementId: "gpt-4" });

    const resolved = advanceProviderModelSpecRename(
      collision.specs,
      collision.tracker,
      "gpt-4o",
      "gpt-4o-mini",
    );
    expect(resolved.changed).toBe(true);
    expect(resolved.specs).toEqual([
      { id: "gpt-4o-mini", contextWindow: 8192, maxOutputTokens: 2048 },
      { id: "gpt-4o", contextWindow: 128000, maxOutputTokens: 8192 },
    ]);
    expect(resolved.tracker).toEqual({ lastModel: "gpt-4o-mini", placementId: "gpt-4o-mini" });
  });

  it("keeps a renamed model spec while the input is temporarily empty", () => {
    const specs = [{ id: "gpt-4", contextWindow: 8192 }];
    const cleared = advanceProviderModelSpecRename(specs, null, "gpt-4", "");
    expect(cleared.changed).toBe(false);
    expect(cleared.tracker).toEqual({ lastModel: "", placementId: "gpt-4" });

    const completed = advanceProviderModelSpecRename(cleared.specs, cleared.tracker, "", "gpt-4.1");
    expect(completed.changed).toBe(true);
    expect(completed.specs).toEqual([{ id: "gpt-4.1", contextWindow: 8192 }]);
    expect(completed.tracker).toEqual({ lastModel: "gpt-4.1", placementId: "gpt-4.1" });
  });

  it("defers migration while the target model name is occupied without a spec", () => {
    const specs = [{ id: "model-a", contextWindow: 8192 }];
    const collision = advanceProviderModelSpecRename(
      specs,
      null,
      "model-a",
      "model-b",
      ["model-b"],
    );
    expect(collision.changed).toBe(false);
    expect(collision.specs).toEqual(specs);
    expect(collision.tracker).toEqual({ lastModel: "model-b", placementId: "model-a" });

    const resolved = resolveProviderModelSpecRenames(
      collision.specs,
      [collision.tracker, null],
      ["model-b", "model-c"],
    );
    expect(resolved.changed).toBe(true);
    expect(resolved.specs).toEqual([{ id: "model-b", contextWindow: 8192 }]);
    expect(resolved.trackers).toEqual([null, null]);
  });

  it("keeps an existing target spec and drops the duplicate source after conflicts clear", () => {
    const specs = [
      { id: "model-a", contextWindow: 8192 },
      { id: "model-b", contextWindow: 128000 },
    ];
    const resolution = resolveProviderModelSpecRenames(
      specs,
      [{ lastModel: "model-b", placementId: "model-a" }, null],
      ["model-b", "model-c"],
    );
    expect(resolution.changed).toBe(true);
    expect(resolution.specs).toEqual([{ id: "model-b", contextWindow: 128000 }]);
    expect(resolution.trackers).toEqual([null, null]);
  });

  it("validates provider model lists for empty, duplicate and maximum counts", () => {
    expect(validateProviderModels("gpt-4o", [])).toBeNull();
    expect(validateProviderModels("gpt-4o", ["gpt-4o-mini", "  gpt-4.1  "])).toBeNull();
    expect(validateProviderModels("", [])).toBe("empty");
    expect(validateProviderModels("gpt-4o", [""])).toBe("empty");
    expect(validateProviderModels("gpt-4o", ["gpt-4o"])).toBe("duplicate");
    expect(validateProviderModels("gpt-4o", [" gpt-4o-mini ", "gpt-4o-mini"])).toBe("duplicate");
    const atLimit = Array.from({ length: MAX_PROVIDER_MODELS - 1 }, (_, index) => `model-${index}`);
    expect(validateProviderModels("default-model", atLimit)).toBeNull();
    expect(validateProviderModels("default-model", [...atLimit, "overflow"])).toBe("max");
  });
});

describe("useProviderForm integration with provider type changes", () => {
  it("does not mutate the provider passed to reset", () => {
    const onReset = vi.fn();
    const form = useProviderForm(() => "Name");
    const existing = provider();
    form.reset(existing);
    form.form.value.name = "Changed";
    form.form.value.model = "Changed model";
    expect(existing.name).toBe("My Provider");
    expect(existing.model).toBe("claude-sonnet-4-5");
    expect(onReset).not.toHaveBeenCalled();
  });
});
