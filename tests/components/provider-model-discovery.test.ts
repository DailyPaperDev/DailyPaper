import { flushPromises } from "@vue/test-utils";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { defineComponent, h } from "vue";
import ProviderModelDiscovery from "../../src/components/settings/ProviderModelDiscovery.vue";
import { translate as t } from "../../src/i18n";
import type { AiDiscoveredModel, AiModelDiscoveryResponse } from "../../src/types/api";
import { mountWithI18n } from "./helpers";

const hoisted = vi.hoisted(() => ({
  discoverModels: null as any,
}));

vi.mock("../../src/services/aiproviders", () => ({
  discoverModelsApi: (...args: unknown[]) => hoisted.discoverModels(...args),
}));

function discoveredModels(count: number): AiDiscoveredModel[] {
  return Array.from({ length: count }, (_, index) => ({
    id: `model-${String(index + 1).padStart(2, "0")}`,
    name: `Model ${index + 1}`,
  }));
}

function response(
  models: AiDiscoveredModel[],
  overrides: Partial<AiModelDiscoveryResponse> = {},
): AiModelDiscoveryResponse {
  return {
    models,
    truncated: false,
    total: models.length,
    ...overrides,
  };
}

function mountDiscovery(props: Record<string, unknown> = {}) {
  return mountWithI18n(ProviderModelDiscovery, {
    props: {
      providerType: "openai-completions",
      baseUrl: "https://api.example/v1",
      apiKey: "sk-test",
      defaultModel: "",
      models: [],
      ...props,
    },
  });
}

async function fetchModels(wrapper: ReturnType<typeof mountDiscovery>): Promise<void> {
  await wrapper.find('[data-action="discover-models"]').trigger("click");
  await flushPromises();
}

beforeEach(() => {
  hoisted.discoverModels = vi.fn().mockResolvedValue(response([]));
});

describe("ProviderModelDiscovery", () => {
  it("disables fetching without a key and allows a saved key when editing", async () => {
    const missing = mountDiscovery({ apiKey: "" });
    const disabledButton = missing.find('[data-action="discover-models"]');
    expect(disabledButton.attributes("disabled")).toBeDefined();
    expect(missing.text()).toContain(t("settingsPage.ai.discoverModelsNeedKey"));

    hoisted.discoverModels.mockResolvedValueOnce(response(discoveredModels(1)));
    const saved = mountDiscovery({
      apiKey: "",
      providerId: "provider-1",
      configured: true,
    });
    const enabledButton = saved.find('[data-action="discover-models"]');
    expect(enabledButton.attributes("disabled")).toBeUndefined();
    await fetchModels(saved);
    expect(hoisted.discoverModels).toHaveBeenLastCalledWith({
      providerType: "openai-completions",
      baseUrl: "https://api.example/v1",
      providerId: "provider-1",
    });
  });

  it("fetches models manually, deduplicates results and applies the selection", async () => {
    hoisted.discoverModels.mockResolvedValueOnce(response([
      { id: "model-b", name: "Model B" },
      { id: "model-a" },
      { id: "model-b", name: "Duplicate" },
    ]));
    const wrapper = mountDiscovery();

    await fetchModels(wrapper);
    expect(hoisted.discoverModels).toHaveBeenCalledTimes(1);
    expect(hoisted.discoverModels).toHaveBeenCalledWith({
      providerType: "openai-completions",
      baseUrl: "https://api.example/v1",
      apiKey: "sk-test",
    });
    expect(wrapper.findAll(".ai-model-candidate")).toHaveLength(2);
    expect(wrapper.findAll('.ai-model-candidate input[type="checkbox"]')
      .map((input) => (input.element as HTMLInputElement).checked)).toEqual([true, true]);

    await wrapper.find('[data-action="clear-all"]').trigger("click");
    expect(wrapper.find('[data-action="apply-models"]').attributes("disabled")).toBeDefined();
    const modelA = wrapper.find('.ai-model-candidate[data-model-id="model-a"] input');
    await modelA.setValue(true);
    await wrapper.find('[data-action="apply-models"]').trigger("click");

    expect(wrapper.emitted("apply")).toEqual([[{
      defaultModel: "model-a",
      models: [],
      modelSpecs: [],
    }]]);
    expect(wrapper.find(".provider-model-discovery__panel").exists()).toBe(false);
  });

  it("filters candidates by id or name without case sensitivity", async () => {
    hoisted.discoverModels.mockResolvedValueOnce(response([
      { id: "gpt-4o", name: "GPT Four Omni" },
      { id: "claude-sonnet", name: "Claude Sonnet" },
    ]));
    const wrapper = mountDiscovery();
    await fetchModels(wrapper);

    const search = wrapper.find(".provider-model-discovery__search");
    await search.setValue("SONNET");
    expect(wrapper.findAll(".ai-model-candidate")).toHaveLength(1);
    expect(wrapper.find(".ai-model-candidate").attributes("data-model-id")).toBe("claude-sonnet");

    await search.setValue("gpt-4o");
    expect(wrapper.findAll(".ai-model-candidate")).toHaveLength(1);
    expect(wrapper.find(".ai-model-candidate").attributes("data-model-id")).toBe("gpt-4o");

    await search.setValue("missing");
    expect(wrapper.text()).toContain(t("settingsPage.ai.discoverModelsNoMatches"));
  });

  it("keeps configured models that are absent from discovery", async () => {
    hoisted.discoverModels.mockResolvedValueOnce(response([
      { id: "model-a" },
      { id: "model-b" },
    ]));
    const wrapper = mountDiscovery({
      defaultModel: "legacy-default",
      models: ["legacy-extra"],
    });
    await fetchModels(wrapper);

    expect(wrapper.find(".provider-model-discovery__preserved").text())
      .toContain("legacy-default");
    expect(wrapper.find(".provider-model-discovery__preserved").text())
      .toContain("legacy-extra");
    expect(wrapper.findAll('.ai-model-candidate input[type="checkbox"]')
      .map((input) => (input.element as HTMLInputElement).checked)).toEqual([false, false]);

    await wrapper.find('.ai-model-candidate[data-model-id="model-b"] input').setValue(true);
    await wrapper.find('[data-action="apply-models"]').trigger("click");
    expect(wrapper.emitted("apply")).toEqual([[{
      defaultModel: "legacy-default",
      models: ["legacy-extra", "model-b"],
      modelSpecs: [],
    }]]);
  });

  it("applies discovered limits and preserves existing specs when discovery omits fields", async () => {
    hoisted.discoverModels.mockResolvedValueOnce(response([
      { id: "model-a", contextWindow: 128000, maxOutputTokens: 8192 },
      { id: "model-b", contextWindow: 200000 },
    ]));
    const wrapper = mountDiscovery({
      defaultModel: "legacy-default",
      models: ["legacy-extra", "model-a", "model-b"],
      modelSpecs: [
        { id: "legacy-default", contextWindow: 64000 },
        { id: "legacy-extra", maxOutputTokens: 2048 },
        { id: "model-a", contextWindow: 32000, maxOutputTokens: 4096 },
        { id: "model-b", maxOutputTokens: 4096 },
      ],
    });
    await fetchModels(wrapper);
    await wrapper.find('[data-action="apply-models"]').trigger("click");

    expect(wrapper.emitted("apply")).toEqual([[{
      defaultModel: "legacy-default",
      models: ["legacy-extra", "model-a", "model-b"],
      modelSpecs: [
        { id: "legacy-default", contextWindow: 64000 },
        { id: "legacy-extra", maxOutputTokens: 2048 },
        { id: "model-a", contextWindow: 128000, maxOutputTokens: 8192 },
        { id: "model-b", contextWindow: 200000, maxOutputTokens: 4096 },
      ],
    }]]);
  });

  it("keeps merged discovered limits valid when fields conflict", async () => {
    hoisted.discoverModels.mockResolvedValueOnce(response([
      { id: "model-a", contextWindow: 4096 },
      { id: "model-b", maxOutputTokens: 100000 },
    ]));
    const wrapper = mountDiscovery({
      defaultModel: "model-a",
      models: ["model-b"],
      modelSpecs: [
        { id: "model-a", contextWindow: 64000, maxOutputTokens: 8192 },
        { id: "model-b", contextWindow: 8192, maxOutputTokens: 2048 },
      ],
    });
    await fetchModels(wrapper);
    await wrapper.find('[data-action="apply-models"]').trigger("click");

    expect(wrapper.emitted("apply")).toEqual([[{
      defaultModel: "model-a",
      models: ["model-b"],
      modelSpecs: [
        { id: "model-a", contextWindow: 4096 },
        { id: "model-b", contextWindow: 8192, maxOutputTokens: 2048 },
      ],
    }]]);
  });

  it("disables discovery selection controls and apply while disabled", async () => {
    hoisted.discoverModels.mockResolvedValueOnce(response([{ id: "model-a" }]));
    const wrapper = mountDiscovery();
    await fetchModels(wrapper);
    await wrapper.setProps({ disabled: true });

    expect(wrapper.find('[data-action="select-all"]').attributes("disabled")).toBeDefined();
    expect(wrapper.find('[data-action="clear-all"]').attributes("disabled")).toBeDefined();
    expect(wrapper.find('[data-action="apply-models"]').attributes("disabled")).toBeDefined();
    await wrapper.find('[data-action="apply-models"]').trigger("click");
    expect(wrapper.emitted("apply")).toBeUndefined();
  });

  it("prevents Enter in the discovery search from submitting a parent form", async () => {
    hoisted.discoverModels.mockResolvedValueOnce(response([{ id: "model-a" }]));
    const Host = defineComponent({
      setup() {
        return () => h("form", [h(ProviderModelDiscovery, {
          providerType: "openai-completions",
          baseUrl: "https://api.example/v1",
          apiKey: "sk-test",
          defaultModel: "",
          models: [],
        })]);
      },
    });
    const wrapper = mountWithI18n(Host);
    await wrapper.find('[data-action="discover-models"]').trigger("click");
    await flushPromises();

    const event = new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true });
    wrapper.find(".provider-model-discovery__search").element.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(true);
  });

  it("caps selection at the model limit and reports truncated discovery", async () => {
    hoisted.discoverModels.mockResolvedValueOnce(response(discoveredModels(35), {
      truncated: true,
      total: 100,
    }));
    const wrapper = mountDiscovery();
    await fetchModels(wrapper);

    expect(wrapper.text()).toContain(t("settingsPage.ai.discoverModelsTruncated", {
      total: 100,
      max: 32,
    }));
    const checkboxes = wrapper.findAll('.ai-model-candidate input[type="checkbox"]');
    expect(checkboxes).toHaveLength(35);
    expect(checkboxes.filter((input) => (input.element as HTMLInputElement).checked)).toHaveLength(32);
    expect(checkboxes.filter((input) => (input.element as HTMLInputElement).disabled)).toHaveLength(3);
    expect(wrapper.text()).toContain(t("settingsPage.ai.discoverModelsLimitReached", { max: 32 }));

    await wrapper.find('[data-action="apply-models"]').trigger("click");
    const payload = (wrapper.emitted("apply")?.[0]?.[0] as { defaultModel: string; models: string[] });
    expect(payload.defaultModel).toBe("model-01");
    expect(payload.models).toHaveLength(31);
  });

  it("does not allow replacing an existing full model list with discovered models", async () => {
    const existingExtras = Array.from({ length: 31 }, (_, index) => `existing-${index + 1}`);
    hoisted.discoverModels.mockResolvedValueOnce(response([{ id: "new-model" }]));
    const wrapper = mountDiscovery({
      defaultModel: "existing-default",
      models: existingExtras,
    });
    await fetchModels(wrapper);

    const checkbox = wrapper.find('.ai-model-candidate[data-model-id="new-model"] input');
    expect(checkbox.attributes("disabled")).toBeDefined();
    await wrapper.find('[data-action="apply-models"]').trigger("click");
    expect(wrapper.emitted("apply")).toEqual([[{
      defaultModel: "existing-default",
      models: existingExtras,
      modelSpecs: [],
    }]]);
  });

  it("shows empty and failure states without blocking manual editing", async () => {
    hoisted.discoverModels.mockResolvedValueOnce(response([]));
    const empty = mountDiscovery();
    await fetchModels(empty);
    expect(empty.text()).toContain(t("settingsPage.ai.discoverModelsEmpty"));
    expect(empty.find('[data-action="apply-models"]').exists()).toBe(false);
    expect(empty.find('[data-action="discover-models"]').attributes("disabled")).toBeUndefined();

    hoisted.discoverModels.mockRejectedValueOnce(new Error("upstream unavailable"));
    const failed = mountDiscovery();
    await fetchModels(failed);
    expect(failed.text()).toContain(t("settingsPage.ai.discoverModelsFailed", {
      error: "upstream unavailable",
    }));
    expect(failed.find('[data-action="discover-models"]').attributes("disabled")).toBeUndefined();
  });

  it("prevents duplicate requests and ignores stale responses after cancelling", async () => {
    let resolveFirst: (value: AiModelDiscoveryResponse) => void = () => undefined;
    let resolveSecond: (value: AiModelDiscoveryResponse) => void = () => undefined;
    const first = new Promise<AiModelDiscoveryResponse>((resolve) => { resolveFirst = resolve; });
    const second = new Promise<AiModelDiscoveryResponse>((resolve) => { resolveSecond = resolve; });
    hoisted.discoverModels
      .mockReturnValueOnce(first)
      .mockReturnValueOnce(second);
    const wrapper = mountDiscovery();

    await wrapper.find('[data-action="discover-models"]').trigger("click");
    expect(hoisted.discoverModels).toHaveBeenCalledTimes(1);
    expect(wrapper.find('[data-action="discover-models"]').attributes("disabled")).toBeDefined();
    expect(wrapper.text()).toContain(t("settingsPage.ai.discoverModelsLoading"));

    await wrapper.find('[data-action="discover-models"]').trigger("click");
    expect(hoisted.discoverModels).toHaveBeenCalledTimes(1);

    await wrapper.find('[data-action="cancel-discovery"]').trigger("click");
    await wrapper.find('[data-action="discover-models"]').trigger("click");
    expect(hoisted.discoverModels).toHaveBeenCalledTimes(2);

    resolveFirst(response([{ id: "stale-model" }]));
    await flushPromises();
    expect(wrapper.find('[data-model-id="stale-model"]').exists()).toBe(false);
    expect(wrapper.text()).toContain(t("settingsPage.ai.discoverModelsLoading"));

    resolveSecond(response([{ id: "fresh-model" }]));
    await flushPromises();
    expect(wrapper.find('[data-model-id="fresh-model"]').exists()).toBe(true);
    expect(wrapper.find('[data-model-id="stale-model"]').exists()).toBe(false);
  });

  it("clears candidates when the reset key changes", async () => {
    hoisted.discoverModels.mockResolvedValueOnce(response([{ id: "model-a" }]));
    const wrapper = mountDiscovery();
    await fetchModels(wrapper);
    expect(wrapper.find(".provider-model-discovery__panel").exists()).toBe(true);

    await wrapper.setProps({ resetKey: 1 });
    expect(wrapper.find(".provider-model-discovery__panel").exists()).toBe(false);
    expect(wrapper.find('[data-action="apply-models"]').exists()).toBe(false);
  });
});
