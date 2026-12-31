import { flushPromises, type VueWrapper } from "@vue/test-utils";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { reactive } from "vue";
import ProviderForm from "../../src/components/settings/ProviderForm.vue";
import { useProviderForm, type ProviderFormState } from "../../src/composables/useProviderForm";
import { providerOption } from "../../src/domain/providers";
import type { AiProvider } from "../../src/types/api";
import { mountWithI18n } from "./helpers";
import { translate as t } from "../../src/i18n";

const hoisted = vi.hoisted(() => ({
  discoverModels: null as any,
}));

vi.mock("../../src/services/aiproviders", () => ({
  discoverModelsApi: (...args: unknown[]) => hoisted.discoverModels(...args),
}));

beforeEach(() => {
  hoisted.discoverModels = vi.fn().mockResolvedValue({ models: [], truncated: false, total: 0 });
});

function makeForm(partial: Partial<ProviderFormState> = {}): ProviderFormState {
  return {
    name: "默认 Provider",
    providerType: "openai-compatible",
    baseUrl: "https://api.openai.com/v1",
    model: "gpt-4o-mini",
    models: [],
    modelSpecs: [],
    apiKey: "",
    isDefault: false,
    ...partial,
  };
}

function mountForm(props: Record<string, unknown> = {}, form: ProviderFormState = reactive(makeForm())) {
  const wrapper = mountWithI18n(ProviderForm, {
    props: { form, apiKeyInputId: "api-key-input", ...props },
  });
  return { wrapper, form };
}

async function expandAllModelRows(wrapper: VueWrapper<any>): Promise<void> {
  for (const toggle of wrapper.findAll(".ai-model-row__toggle")) {
    if (toggle.attributes("aria-expanded") === "false") await toggle.trigger("click");
  }
}

describe("ProviderForm", () => {
  it("renders settings variant fields with hints, values and auto-save events", async () => {
    const { wrapper, form } = mountForm({ variant: "settings" });
    expect(wrapper.find(".provider-grid").exists()).toBe(true);

    const labels = wrapper.findAll(".provider-grid label").map((el) => el.text());
    expect(labels[0]).toContain(t("settingsPage.ai.providerType"));
    expect(labels.some((label) => label.includes(t("settingsPage.ai.apiKey")))).toBe(true);
    const labels2 = wrapper.findAll("label");
    expect(labels2.some((el) => el.text().includes(t("settingsPage.ai.name")))).toBe(true);

    expect(wrapper.find(".ai-model-list").exists()).toBe(true);
    await expandAllModelRows(wrapper);
    const modelInput = wrapper.find(".ai-model-row__input");
    expect((modelInput.element as HTMLInputElement).value).toBe("gpt-4o-mini");
    expect(modelInput.attributes("placeholder")).toBe(providerOption("openai-compatible").modelHint);
    await modelInput.setValue("gpt-5");
    expect(form.model).toBe("gpt-5");
    expect(wrapper.emitted("changed")).toHaveLength(1);

    const nameInput = wrapper
      .findAll("input[type='text']")
      .find((input) => input.attributes("placeholder") === t("settingsPage.ai.namePlaceholder"));
    expect(nameInput).toBeDefined();
    if (!nameInput) throw new Error("missing provider name input");
    expect((nameInput.element as HTMLInputElement).value).toBe("默认 Provider");
    expect(nameInput.attributes("placeholder")).toBe(t("settingsPage.ai.namePlaceholder"));
    await nameInput.setValue("新名称");
    expect(form.name).toBe("新名称");
    expect(wrapper.emitted("changed")).toHaveLength(2);

    const details = wrapper.find("details.advanced-details");
    expect(details.exists()).toBe(true);
    expect(details.find("summary").text()).toBe(t("settingsPage.ai.advanced"));
    const baseUrlInput = details.find("input[type='text']");
    expect((baseUrlInput.element as HTMLInputElement).value).toBe("https://api.openai.com/v1");
    expect(baseUrlInput.attributes("placeholder")).toBe(providerOption("openai-compatible").baseUrl);
    await baseUrlInput.setValue("https://proxy.example/v1");
    expect(form.baseUrl).toBe("https://proxy.example/v1");
    expect(wrapper.emitted("changed")).toHaveLength(3);

    const defaultCheckbox = details.find("input[type='checkbox']");
    expect((defaultCheckbox.element as HTMLInputElement).checked).toBe(false);
    await defaultCheckbox.setValue(true);
    expect(form.isDefault).toBe(true);
    expect(wrapper.emitted("changed")).toHaveLength(4);
  });

  it("renders API key field, configured placeholder, save button and enter shortcut", async () => {
    const { wrapper, form } = mountForm({
      variant: "settings",
      apiKeyConfigured: true,
      apiKeySaving: false,
      canSaveApiKey: false,
    });
    const keyInput = wrapper.find<HTMLInputElement>("#api-key-input");
    expect(keyInput.attributes("type")).toBe("password");
    expect(keyInput.attributes("autocomplete")).toBe("off");
    expect(keyInput.attributes("placeholder")).toBe(t("settingsPage.ai.apiKeyConfiguredPlaceholder"));
    const save = wrapper.find<HTMLButtonElement>("#ai-save-key-btn");
    expect(save.exists()).toBe(true);
    expect(save.attributes("disabled")).toBeDefined();
    expect(save.text()).toBe(t("settingsPage.ai.saveApiKey"));

    await keyInput.setValue("sk-secret");
    expect(form.apiKey).toBe("sk-secret");
    expect(wrapper.emitted("changed")).toBeUndefined();
    await keyInput.trigger("keydown", { key: "Enter" });
    expect(wrapper.emitted("save-api-key")).toHaveLength(1);
    const enterEvent = new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true });
    keyInput.element.dispatchEvent(enterEvent);
    expect(enterEvent.defaultPrevented).toBe(true);

    save.element.click();
    expect(wrapper.emitted("save-api-key")).toHaveLength(2);
    await wrapper.setProps({ canSaveApiKey: true });
    save.element.click();
    expect(wrapper.emitted("save-api-key")).toHaveLength(3);
    await wrapper.setProps({ apiKeySaving: true });
    const updatedSave = wrapper.find<HTMLButtonElement>("#ai-save-key-btn");
    expect(updatedSave.attributes("disabled")).toBeUndefined();
    expect(updatedSave.text()).toBe(t("settingsPage.ai.savingApiKey"));
  });

  it("falls back to plain API Key placeholder when not configured", () => {
    const { wrapper } = mountForm({ variant: "settings", apiKeyConfigured: false });
    expect(wrapper.find("#api-key-input").attributes("placeholder")).toBe("API Key");
  });

  it("emits type-change from provider select", async () => {
    const { wrapper } = mountForm({ variant: "settings" });
    await wrapper.find("button.app-select__trigger").trigger("click");
    const options = [...document.body.querySelectorAll<HTMLButtonElement>(".app-select-option")];
    expect(options.map((el) => el.textContent?.trim())).toEqual([
      t("settingsPage.ai.providerTypeResponses"),
      t("settingsPage.ai.providerTypeCompletions"),
      t("providers.anthropic"),
      t("providers.gemini"),
    ]);
    options[2].click();
    expect(wrapper.emitted("type-change")).toEqual([["anthropic"]]);
  });

  it("emits advanced-toggle when details opens or closes", async () => {
    const { wrapper } = mountForm({ variant: "settings" });
    const details = wrapper.find("details").element as HTMLDetailsElement;
    const initial = wrapper.emitted("advanced-toggle")?.length ?? 0;
    details.open = true;
    await wrapper.vm.$nextTick();
    let events = wrapper.emitted("advanced-toggle") ?? [];
    if (events.length === initial) {
      details.dispatchEvent(new Event("toggle"));
      events = wrapper.emitted("advanced-toggle") ?? [];
    }
    expect(events.length).toBeGreaterThan(initial);
    expect(events[events.length - 1]).toEqual([true]);

    const afterOpen = events.length;
    details.open = false;
    await wrapper.vm.$nextTick();
    events = wrapper.emitted("advanced-toggle") ?? [];
    if (events.length === afterOpen) {
      details.dispatchEvent(new Event("toggle"));
      events = wrapper.emitted("advanced-toggle") ?? [];
    }
    expect(events.length).toBeGreaterThan(afterOpen);
    expect(events[events.length - 1]).toEqual([false]);
  });

  it("respects advancedOpen prop", async () => {
    const { wrapper } = mountForm({ variant: "settings", advancedOpen: true });
    expect((wrapper.find("details").element as HTMLDetailsElement).open).toBe(true);
    await wrapper.setProps({ advancedOpen: false });
    expect((wrapper.find("details").element as HTMLDetailsElement).open).toBe(false);
    await wrapper.setProps({ advancedOpen: undefined });
    expect(wrapper.find("details").attributes("open")).toBeUndefined();
  });

  it("renders onboarding variant without save button and keeps API key label hint", () => {
    const { wrapper, form } = mountForm({
      variant: "onboarding",
      apiKeyConfigured: true,
    });
    expect(wrapper.find("#ai-save-key-btn").exists()).toBe(false);
    expect(wrapper.find(".provider-field").exists()).toBe(false);
    const keyLabel = wrapper.find("label.onboarding-wide");
    expect(keyLabel.exists()).toBe(true);
    expect(keyLabel.text()).toContain("API Key");
    expect(keyLabel.text()).toContain(t("onboarding.apiKeyKeep"));
    const keyInput = keyLabel.find<HTMLInputElement>("#api-key-input");
    expect((keyInput.element as HTMLInputElement).value).toBe("");
    expect(keyInput.attributes("type")).toBe("password");

    // Onboarding name field lives inside advanced details only
    const details = wrapper.find("details.advanced-details");
    const nameInput = details.find("input[type='text']");
    expect(nameInput.attributes("placeholder")).toBe(t("onboarding.namePlaceholder"));
    expect((nameInput.element as HTMLInputElement).value).toBe(form.name);
    expect(wrapper.find("input[type='checkbox']").exists()).toBe(false);
    expect(details.findAll("input")).toHaveLength(2);
  });

  it("onboarding variant without configured key omits keep hint", () => {
    const { wrapper } = mountForm({ variant: "onboarding", apiKeyConfigured: false });
    const keyLabel = wrapper.find("label.onboarding-wide");
    expect(keyLabel.text().trim()).toBe("API Key");
  });

  it("updates the default model through the shared model list", async () => {
    const { wrapper, form } = mountForm({ variant: "onboarding" });
    await expandAllModelRows(wrapper);
    const modelInput = wrapper.find(".ai-model-row__input");
    await modelInput.setValue("deepseek-chat");
    expect(form.model).toBe("deepseek-chat");
    expect(wrapper.emitted("changed")).toHaveLength(1);
  });

  it("adds and edits additional models through the shared model list", async () => {
    const { wrapper, form } = mountForm({ variant: "settings" });
    await wrapper.find(".ai-model-add-btn").trigger("click");
    expect(form.models).toEqual([""]);
    const addedInput = wrapper.find(".ai-model-row__input");
    expect(addedInput.exists()).toBe(true);
    await addedInput.setValue("gpt-5");
    expect(form.models).toEqual(["gpt-5"]);
    expect(wrapper.emitted("changed")).toHaveLength(2);
  });

  it("edits default model limits, follows model renames and validates them", async () => {
    const { wrapper, form } = mountForm({ variant: "onboarding" }, reactive(makeForm({
      model: "gpt-4o-mini",
      modelSpecs: [{ id: "gpt-4o-mini", contextWindow: 128000, maxOutputTokens: 8192 }],
    })));
    await expandAllModelRows(wrapper);
    const contextInput = wrapper.find('[data-limit-field="contextWindow"]');
    const maxOutputInput = wrapper.find('[data-limit-field="maxOutputTokens"]');
    expect(contextInput.attributes("type")).toBe("number");
    expect((contextInput.element as HTMLInputElement).value).toBe("128000");
    expect((maxOutputInput.element as HTMLInputElement).value).toBe("8192");

    await contextInput.setValue("200000");
    expect(form.modelSpecs).toEqual([
      { id: "gpt-4o-mini", contextWindow: 200000, maxOutputTokens: 8192 },
    ]);
    await maxOutputInput.setValue("12000");
    expect(form.modelSpecs).toEqual([
      { id: "gpt-4o-mini", contextWindow: 200000, maxOutputTokens: 12000 },
    ]);

    const modelInput = wrapper.find(".ai-model-row__input");
    await modelInput.setValue("gpt-4o-next");
    expect(form.modelSpecs).toEqual([
      { id: "gpt-4o-next", contextWindow: 200000, maxOutputTokens: 12000 },
    ]);
    expect(wrapper.emitted("changed")).toHaveLength(4);

    await maxOutputInput.setValue("250000");
    expect(wrapper.find(".ai-model-error").text())
      .toBe(t("settingsPage.ai.modelSpecOutputLessThanContextError"));
    await maxOutputInput.setValue("12000");
    expect(wrapper.find(".ai-model-error").exists()).toBe(false);

    await contextInput.setValue("0");
    expect(wrapper.find(".ai-model-error").text()).toBe(
      t("settingsPage.ai.modelSpecPositiveIntegerError", { field: t("settingsPage.ai.contextWindow") }),
    );
    await contextInput.setValue("");
    await maxOutputInput.setValue("");
    expect(form.modelSpecs).toEqual([]);
  });

  it("opens an empty default model row for direct entry", async () => {
    const { wrapper, form } = mountForm({ variant: "onboarding" }, reactive(makeForm({
      model: "",
      modelSpecs: [{ id: "gpt-4o-mini", contextWindow: 128000 }],
    })));
    const modelInput = wrapper.find(".ai-model-row__input");
    expect(modelInput.exists()).toBe(true);

    await modelInput.setValue("gpt-4o-mini");
    expect(form.model).toBe("gpt-4o-mini");
    const contextInput = wrapper.find('[data-limit-field="contextWindow"]');
    expect((contextInput.element as HTMLInputElement).value).toBe("128000");
  });

  it("preserves both model specs when renaming through an existing model name", async () => {
    const { wrapper, form } = mountForm({ variant: "onboarding" }, reactive(makeForm({
      model: "gpt-4",
      models: ["gpt-4o"],
      modelSpecs: [
        { id: "gpt-4", contextWindow: 8192, maxOutputTokens: 2048 },
        { id: "gpt-4o", contextWindow: 128000, maxOutputTokens: 8192 },
      ],
    })));
    await expandAllModelRows(wrapper);
    const modelInput = wrapper.findAll(".ai-model-row__input")[0];

    await modelInput.setValue("gpt-4o");
    expect(form.model).toBe("gpt-4o");
    expect(form.modelSpecs).toEqual([
      { id: "gpt-4", contextWindow: 8192, maxOutputTokens: 2048 },
      { id: "gpt-4o", contextWindow: 128000, maxOutputTokens: 8192 },
    ]);

    await modelInput.setValue("gpt-4o-mini");
    expect(form.model).toBe("gpt-4o-mini");
    expect(form.modelSpecs).toEqual([
      { id: "gpt-4o-mini", contextWindow: 8192, maxOutputTokens: 2048 },
      { id: "gpt-4o", contextWindow: 128000, maxOutputTokens: 8192 },
    ]);
  });

  it("applies discovered model limits and preserves missing existing limits", async () => {
    const { wrapper, form } = mountForm({ variant: "onboarding" }, reactive(makeForm({
      model: "model-a",
      models: [],
      modelSpecs: [{ id: "model-a", contextWindow: 64000, maxOutputTokens: 4096 }],
      apiKey: "sk-test",
    })));
    hoisted.discoverModels.mockResolvedValueOnce({
      models: [{ id: "model-a", contextWindow: 128000 }],
      truncated: false,
      total: 1,
    });

    await wrapper.find('[data-action="discover-models"]').trigger("click");
    await flushPromises();
    const applyModels = document.body.querySelector<HTMLButtonElement>('[data-action="apply-models"]');
    expect(applyModels).not.toBeNull();
    applyModels!.click();
    await flushPromises();

    expect(form.model).toBe("model-a");
    expect(form.modelSpecs).toEqual([
      { id: "model-a", contextWindow: 128000, maxOutputTokens: 4096 },
    ]);
  });
});

function makeProvider(partial: Partial<AiProvider> = {}): AiProvider {
  return {
    id: "p1",
    name: "Claude",
    providerType: "anthropic",
    baseUrl: "https://api.anthropic.com",
    model: "claude-3",
    apiKeyHint: "sk-***",
    configured: true,
    isDefault: true,
    ...partial,
  };
}

describe("useProviderForm", () => {
  it("starts from empty defaults", () => {
    const api = useProviderForm(() => "默认名称");
    expect(api.form.value).toEqual({
      name: "",
      providerType: "openai-compatible",
      baseUrl: providerOption("openai-compatible").baseUrl,
      model: "",
      models: [],
      modelSpecs: [],
      apiKey: "",
      isDefault: false,
    });
    expect(api.editing.value).toBeNull();
    expect(api.fieldsComplete.value).toBe(false);
    expect(api.validationError(false)).toBe("fields");
  });

  it("resets for a new provider using default name and fallback", () => {
    const api = useProviderForm(() => "默认名称");

    api.reset(null);
    expect(api.form.value.name).toBe("默认名称");
    expect(api.form.value.providerType).toBe("openai-compatible");
    expect(api.form.value.baseUrl).toBe(providerOption("openai-compatible").baseUrl);
    expect(api.form.value.model).toBe("");
    expect(api.form.value.isDefault).toBe(true);
    expect(api.editing.value).toBeNull();

    const fallback = makeProvider({
      name: "Fallback",
      providerType: "gemini",
      baseUrl: "",
      isDefault: false,
    });
    api.reset(null, fallback);
    expect(api.form.value.name).toBe("Fallback");
    expect(api.form.value.providerType).toBe("gemini");
    expect(api.form.value.baseUrl).toBe(providerOption("gemini").baseUrl);
    expect(api.form.value.model).toBe("");
    expect(api.form.value.isDefault).toBe(false);

    const fallbackWithUrl = makeProvider({
      name: "Fallback",
      providerType: "gemini",
      baseUrl: "https://fallback.example",
      isDefault: true,
    });
    api.reset(null, fallbackWithUrl);
    expect(api.form.value.baseUrl).toBe("https://fallback.example");
    expect(api.form.value.isDefault).toBe(true);
  });

  it("hydrates when editing an existing provider and clears the API key", () => {
    const api = useProviderForm(() => "默认名称");
    const provider = makeProvider();
    api.reset(provider);
    expect(api.editing.value).toEqual(provider);
    expect(api.form.value).toEqual({
      name: "Claude",
      providerType: "anthropic",
      baseUrl: "https://api.anthropic.com",
      model: "claude-3",
      models: [],
      modelSpecs: [],
      apiKey: "",
      isDefault: true,
    });
  });

  it("changes provider type with endpoint/model defaults", () => {
    const api = useProviderForm(() => "默认名称");
    api.reset(null);
    api.form.value.model = "gpt-4o";
    api.changeType("anthropic");
    expect(api.form.value.providerType).toBe("anthropic");
    expect(api.form.value.baseUrl).toBe("https://api.anthropic.com");
    expect(api.form.value.model).toBe("");

    api.form.value.baseUrl = "https://proxy.example/v1";
    api.form.value.model = "custom-model";
    api.changeType("gemini");
    expect(api.form.value.baseUrl).toBe("https://proxy.example/v1");
    expect(api.form.value.model).toBe("");

    api.form.value.model = "gemini-2.5";
    api.changeType("gemini");
    expect(api.form.value.model).toBe("gemini-2.5");
    expect(api.form.value.baseUrl).toBe("https://proxy.example/v1");
  });

  it("clears and syncs editing state", () => {
    const api = useProviderForm(() => "默认名称");
    api.form.value.apiKey = "secret";
    api.clearApiKey();
    expect(api.form.value.apiKey).toBe("");
    const provider = makeProvider();
    api.syncEditing(provider);
    expect(api.editing.value).toEqual(provider);
    api.syncEditing(null);
    expect(api.editing.value).toBeNull();
  });

  it("validates fields and API key requirement", () => {
    const api = useProviderForm(() => "默认名称");
    api.reset(null);
    expect(api.validationError(true)).toBe("apiKey");
    api.form.value.apiKey = "  sk  ";
    expect(api.validationError(true)).toBe("fields");
    api.form.value.name = " P ";
    api.form.value.model = " M ";
    api.form.value.baseUrl = " U ";
    expect(api.fieldsComplete.value).toBe(true);
    expect(api.validationError(true)).toBeNull();
    api.form.value.apiKey = "";
    expect(api.validationError(false)).toBeNull();
  });

  it("builds trimmed input payload with API key and default overrides", () => {
    const api = useProviderForm(() => "默认名称");
    api.reset(null);
    api.form.value.name = "  Name ";
    api.form.value.providerType = "gemini";
    api.form.value.baseUrl = " https://g ";
    api.form.value.model = " m ";
    api.form.value.apiKey = " key ";
    api.form.value.isDefault = true;
    expect(api.buildInput()).toEqual({
      name: "Name",
      providerType: "gemini",
      baseUrl: "https://g",
      model: "m",
      models: ["m"],
      modelSpecs: [],
      apiKey: "key",
      isDefault: true,
    });
    expect(api.buildInput({ includeApiKey: false, isDefault: false })).toEqual({
      name: "Name",
      providerType: "gemini",
      baseUrl: "https://g",
      model: "m",
      models: ["m"],
      modelSpecs: [],
      apiKey: "",
      isDefault: false,
    });
  });
});
