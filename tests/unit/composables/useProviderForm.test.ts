import { describe, expect, it, vi } from "vitest";
import {
  MAX_PROVIDER_MODELS,
  useProviderForm,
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
    form.changeType("anthropic");
    expect(form.form.value.providerType).toBe("anthropic");
    expect(form.form.value.baseUrl).toBe("https://api.anthropic.com");
    expect(form.form.value.model).toBe("");
    expect(form.form.value.models).toEqual([]);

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
      apiKey: "sk-key",
      isDefault: false,
    });
    expect(form.buildInput({ includeApiKey: false, isDefault: true })).toEqual({
      name: "Provider",
      providerType: "anthropic",
      baseUrl: "https://api.anthropic.com",
      model: "claude",
      models: ["claude", "claude-sonnet"],
      apiKey: "",
      isDefault: true,
    });
    expect(form.buildInput({ includeApiKey: false, clearApiKey: true })).toEqual({
      name: "Provider",
      providerType: "anthropic",
      baseUrl: "https://api.anthropic.com",
      model: "claude",
      models: ["claude", "claude-sonnet"],
      apiKey: "",
      isDefault: false,
      clearApiKey: true,
    });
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
