import { flushPromises } from "@vue/test-utils";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { defineComponent, h, nextTick } from "vue";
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

function modalDialog(): HTMLElement {
  const dialog = document.body.querySelector<HTMLElement>(".provider-model-discovery__dialog");
  if (!dialog) throw new Error("discovery modal is not open");
  return dialog;
}

function modalQuery<T extends Element>(selector: string): T | null {
  return modalDialog().querySelector<T>(selector);
}

function modalQueryAll<T extends Element>(selector: string): T[] {
  return [...modalDialog().querySelectorAll<T>(selector)];
}

async function modalClick(action: string): Promise<void> {
  const button = modalQuery<HTMLButtonElement>(`[data-action="${action}"]`);
  if (!button) throw new Error(`missing modal action: ${action}`);
  button.click();
  await nextTick();
}

async function modalSetSearch(value: string): Promise<void> {
  const input = modalQuery<HTMLInputElement>(".provider-model-discovery__search");
  if (!input) throw new Error("missing discovery search");
  input.value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  await nextTick();
}

async function modalSetChecked(selector: string, checked: boolean): Promise<void> {
  const input = modalQuery<HTMLInputElement>(selector);
  if (!input) throw new Error(`missing discovery checkbox: ${selector}`);
  if (input.checked !== checked) {
    input.click();
    await nextTick();
  }
}

beforeEach(() => {
  hoisted.discoverModels = vi.fn().mockResolvedValue(response([]));
});

describe("ProviderModelDiscovery", () => {
  it("disables fetching without a key and allows a saved key when editing", async () => {
    const missing = mountDiscovery({ apiKey: "" });
    const disabledButton = missing.find('[data-action="discover-models"]');
    expect(disabledButton.attributes("disabled")).toBeDefined();
    expect(disabledButton.attributes("title")).toBe(t("settingsPage.ai.discoverModelsNeedKey"));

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
    expect(modalQueryAll(".ai-model-candidate")).toHaveLength(2);
    expect(modalQueryAll<HTMLInputElement>('.ai-model-candidate input[type="checkbox"]')
      .map((input) => input.checked)).toEqual([true, true]);

    await modalClick("clear-all");
    expect(modalQuery<HTMLButtonElement>('[data-action="apply-models"]')?.disabled).toBe(false);
    await modalSetChecked('.ai-model-candidate[data-model-id="model-a"] input', true);
    await modalClick("apply-models");

    expect(wrapper.emitted("apply")).toEqual([[{
      defaultModel: "model-a",
      models: [],
      modelSpecs: [],
    }]]);
    expect(document.body.querySelector(".provider-model-discovery__dialog")).toBeNull();
  });

  it("filters candidates by id or name without case sensitivity", async () => {
    hoisted.discoverModels.mockResolvedValueOnce(response([
      { id: "gpt-4o", name: "GPT Four Omni" },
      { id: "claude-sonnet", name: "Claude Sonnet" },
    ]));
    const wrapper = mountDiscovery();
    await fetchModels(wrapper);

    await modalSetSearch("SONNET");
    expect(modalQueryAll(".ai-model-candidate")).toHaveLength(1);
    expect(modalQuery(".ai-model-candidate")?.getAttribute("data-model-id")).toBe("claude-sonnet");

    await modalSetSearch("gpt-4o");
    expect(modalQueryAll(".ai-model-candidate")).toHaveLength(1);
    expect(modalQuery(".ai-model-candidate")?.getAttribute("data-model-id")).toBe("gpt-4o");

    await modalSetSearch("missing");
    expect(modalDialog().textContent).toContain(t("settingsPage.ai.discoverModelsNoMatches"));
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

    expect(modalQuery(".provider-model-discovery__preserved")?.textContent)
      .toContain("legacy-default");
    expect(modalQuery(".provider-model-discovery__preserved")?.textContent)
      .toContain("legacy-extra");
    expect(modalQueryAll<HTMLInputElement>('.ai-model-candidate input[type="checkbox"]')
      .map((input) => input.checked)).toEqual([false, false]);

    await modalSetChecked('.ai-model-candidate[data-model-id="model-b"] input', true);
    await modalClick("apply-models");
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
    await modalClick("apply-models");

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
    await modalClick("apply-models");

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

    expect(modalQuery<HTMLButtonElement>('[data-action="clear-all"]')?.disabled).toBe(true);
    expect(modalQuery<HTMLButtonElement>('[data-action="apply-models"]')?.disabled).toBe(true);
    await modalClick("apply-models");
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
    modalQuery(".provider-model-discovery__search")!.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(true);
  });

  it("selects all discovered models without a fixed limit and reports truncated discovery", async () => {
    hoisted.discoverModels.mockResolvedValueOnce(response(discoveredModels(35), {
      truncated: true,
      total: 100,
    }));
    const wrapper = mountDiscovery();
    await fetchModels(wrapper);

    expect(modalDialog().textContent).toContain(t("settingsPage.ai.discoverModelsTruncated", { total: 100 }));
    const checkboxes = modalQueryAll<HTMLInputElement>('.ai-model-candidate input[type="checkbox"]');
    expect(checkboxes).toHaveLength(35);
    expect(checkboxes.filter((input) => input.checked)).toHaveLength(35);
    expect(checkboxes.filter((input) => input.disabled)).toHaveLength(0);
    expect(modalDialog().textContent).toContain(t("settingsPage.ai.discoverModelsSelected", { selected: 35 }));

    await modalClick("apply-models");
    const payload = (wrapper.emitted("apply")?.[0]?.[0] as { defaultModel: string; models: string[] });
    expect(payload.defaultModel).toBe("model-01");
    expect(payload.models).toHaveLength(34);
  });

  it("supports clearing all selection and applying an empty model list", async () => {
    hoisted.discoverModels.mockResolvedValueOnce(response(discoveredModels(3)));
    const wrapper = mountDiscovery();
    await fetchModels(wrapper);

    await modalSetChecked('.ai-model-candidate[data-model-id="model-01"] input', false);
    await modalClick("clear-all");
    const checkboxes = modalQueryAll<HTMLInputElement>('.ai-model-candidate input[type="checkbox"]');
    expect(checkboxes.filter((input) => input.checked)).toHaveLength(0);
    expect(modalDialog().textContent).toContain(t("settingsPage.ai.discoverModelsSelected", { selected: 0 }));
    expect(modalQuery<HTMLButtonElement>('[data-action="apply-models"]')?.disabled).toBe(false);

    await modalClick("select-all");
    expect(checkboxes.filter((input) => input.checked)).toHaveLength(3);

    await modalClick("clear-all");
    await modalClick("apply-models");
    expect(wrapper.emitted("apply")).toEqual([[{ defaultModel: "", models: [], modelSpecs: [] }]]);
    expect(document.body.querySelector(".provider-model-discovery__dialog")).toBeNull();
  });

  it("does not block discovery selection when the existing model list is large", async () => {
    const existingExtras = Array.from({ length: 40 }, (_, index) => `existing-${index + 1}`);
    hoisted.discoverModels.mockResolvedValueOnce(response([{ id: "new-model" }]));
    const wrapper = mountDiscovery({
      defaultModel: "existing-default",
      models: existingExtras,
    });
    await fetchModels(wrapper);

    const checkbox = modalQuery<HTMLInputElement>('.ai-model-candidate[data-model-id="new-model"] input');
    expect(checkbox?.disabled).toBe(false);
    await modalSetChecked('.ai-model-candidate[data-model-id="new-model"] input', true);
    await modalClick("apply-models");
    expect(wrapper.emitted("apply")).toEqual([[{
      defaultModel: "existing-default",
      models: [...existingExtras, "new-model"],
      modelSpecs: [],
    }]]);
  });

  it("shows empty and failure states without blocking manual editing", async () => {
    hoisted.discoverModels.mockResolvedValueOnce(response([]));
    const empty = mountDiscovery();
    await fetchModels(empty);
    expect(modalDialog().textContent).toContain(t("settingsPage.ai.discoverModelsEmpty"));
    expect(modalQuery('[data-action="apply-models"]')).toBeNull();
    expect(empty.find('[data-action="discover-models"]').attributes("disabled")).toBeUndefined();
    await modalClick("close-discovery");
    expect(document.body.querySelector(".provider-model-discovery__dialog")).toBeNull();

    hoisted.discoverModels.mockRejectedValueOnce(new Error("upstream unavailable"));
    const failed = mountDiscovery();
    await fetchModels(failed);
    expect(modalDialog().textContent).toContain(t("settingsPage.ai.discoverModelsFailed", {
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
    expect(modalDialog().textContent).toContain(t("settingsPage.ai.discoverModelsLoading"));

    await wrapper.find('[data-action="discover-models"]').trigger("click");
    expect(hoisted.discoverModels).toHaveBeenCalledTimes(1);

    await modalClick("close-discovery");
    await wrapper.find('[data-action="discover-models"]').trigger("click");
    expect(hoisted.discoverModels).toHaveBeenCalledTimes(2);

    resolveFirst(response([{ id: "stale-model" }]));
    await flushPromises();
    expect(modalQuery('[data-model-id="stale-model"]')).toBeNull();
    expect(modalDialog().textContent).toContain(t("settingsPage.ai.discoverModelsLoading"));

    resolveSecond(response([{ id: "fresh-model" }]));
    await flushPromises();
    expect(modalQuery('[data-model-id="fresh-model"]')).not.toBeNull();
    expect(modalQuery('[data-model-id="stale-model"]')).toBeNull();
  });

  it("clears candidates when the reset key changes", async () => {
    hoisted.discoverModels.mockResolvedValueOnce(response([{ id: "model-a" }]));
    const wrapper = mountDiscovery();
    await fetchModels(wrapper);
    expect(modalDialog().textContent).toContain(t("settingsPage.ai.discoverModelsDescription"));

    await wrapper.setProps({ resetKey: 1 });
    expect(document.body.querySelector(".provider-model-discovery__dialog")).toBeNull();
  });
});
