import { describe, expect, it } from "vitest";
import { defineComponent, h, reactive } from "vue";
import ProviderModelList from "../../src/components/settings/ProviderModelList.vue";
import type { AiProviderModelSpec } from "../../src/types/api";
import { mountWithI18n } from "./helpers";

interface ListState {
  defaultModel: string;
  models: string[];
  modelSpecs: AiProviderModelSpec[];
}

function mountModelList(initial: ListState) {
  const state = reactive<ListState>({
    defaultModel: initial.defaultModel,
    models: [...initial.models],
    modelSpecs: initial.modelSpecs.map((spec) => ({ ...spec })),
  });
  const Host = defineComponent({
    setup() {
      return () => h(ProviderModelList, {
        defaultModel: state.defaultModel,
        models: state.models,
        modelSpecs: state.modelSpecs,
        "onUpdate:defaultModel": (value: string) => {
          state.defaultModel = value;
        },
        "onUpdate:models": (value: string[]) => {
          state.models = value;
        },
        "onUpdate:modelSpecs": (value: AiProviderModelSpec[]) => {
          state.modelSpecs = value;
        },
      });
    },
  });
  return { wrapper: mountWithI18n(Host), state };
}

describe("ProviderModelList model limit synchronization", () => {
  it("migrates the default model spec through an intermediate duplicate name", async () => {
    const { wrapper, state } = mountModelList({
      defaultModel: "gpt-4",
      models: ["gpt-4o"],
      modelSpecs: [
        { id: "gpt-4", contextWindow: 8192, maxOutputTokens: 2048 },
        { id: "gpt-4o", contextWindow: 128000, maxOutputTokens: 8192 },
      ],
    });

    await wrapper.findAll(".ai-model-row__input")[0].setValue("gpt-4o");
    expect(state.defaultModel).toBe("gpt-4o");
    expect(state.modelSpecs).toEqual([
      { id: "gpt-4", contextWindow: 8192, maxOutputTokens: 2048 },
      { id: "gpt-4o", contextWindow: 128000, maxOutputTokens: 8192 },
    ]);

    await wrapper.findAll(".ai-model-row__input")[0].setValue("gpt-4o-mini");
    expect(state.defaultModel).toBe("gpt-4o-mini");
    expect(state.modelSpecs).toEqual([
      { id: "gpt-4o-mini", contextWindow: 8192, maxOutputTokens: 2048 },
      { id: "gpt-4o", contextWindow: 128000, maxOutputTokens: 8192 },
    ]);
  });

  it("migrates an extra model spec without overwriting an existing target spec", async () => {
    const { wrapper, state } = mountModelList({
      defaultModel: "gpt-4o",
      models: ["gpt-4"],
      modelSpecs: [
        { id: "gpt-4o", contextWindow: 128000, maxOutputTokens: 8192 },
        { id: "gpt-4", contextWindow: 8192, maxOutputTokens: 2048 },
      ],
    });

    await wrapper.findAll(".ai-model-row__input")[1].setValue("gpt-4o");
    expect(state.models).toEqual(["gpt-4o"]);
    expect(state.modelSpecs).toEqual([
      { id: "gpt-4o", contextWindow: 128000, maxOutputTokens: 8192 },
      { id: "gpt-4", contextWindow: 8192, maxOutputTokens: 2048 },
    ]);

    await wrapper.findAll(".ai-model-row__input")[1].setValue("gpt-4o-mini");
    expect(state.models).toEqual(["gpt-4o-mini"]);
    expect(state.modelSpecs).toEqual([
      { id: "gpt-4o", contextWindow: 128000, maxOutputTokens: 8192 },
      { id: "gpt-4o-mini", contextWindow: 8192, maxOutputTokens: 2048 },
    ]);
  });

  it("resolves sibling rename collisions without losing either model spec", async () => {
    const { wrapper, state } = mountModelList({
      defaultModel: "gpt-4",
      models: ["gpt-4o"],
      modelSpecs: [
        { id: "gpt-4", contextWindow: 8192, maxOutputTokens: 2048 },
        { id: "gpt-4o", contextWindow: 128000, maxOutputTokens: 8192 },
      ],
    });

    await wrapper.findAll(".ai-model-row__input")[0].setValue("gpt-4o");
    expect(state.modelSpecs).toEqual([
      { id: "gpt-4", contextWindow: 8192, maxOutputTokens: 2048 },
      { id: "gpt-4o", contextWindow: 128000, maxOutputTokens: 8192 },
    ]);

    await wrapper.findAll(".ai-model-row__input")[1].setValue("gpt-4o-mini");
    expect(state.defaultModel).toBe("gpt-4o");
    expect(state.models).toEqual(["gpt-4o-mini"]);
    expect(state.modelSpecs).toEqual([
      { id: "gpt-4o", contextWindow: 8192, maxOutputTokens: 2048 },
      { id: "gpt-4o-mini", contextWindow: 128000, maxOutputTokens: 8192 },
    ]);
  });

  it("defers migration onto a target model that exists without a spec", async () => {
    const { wrapper, state } = mountModelList({
      defaultModel: "gpt-4",
      models: ["gpt-4o"],
      modelSpecs: [{ id: "gpt-4", contextWindow: 8192, maxOutputTokens: 2048 }],
    });

    await wrapper.findAll(".ai-model-row__input")[0].setValue("gpt-4o");
    expect(state.modelSpecs).toEqual([
      { id: "gpt-4", contextWindow: 8192, maxOutputTokens: 2048 },
    ]);

    await wrapper.findAll(".ai-model-row__input")[1].setValue("gpt-4o-mini");
    expect(state.defaultModel).toBe("gpt-4o");
    expect(state.models).toEqual(["gpt-4o-mini"]);
    expect(state.modelSpecs).toEqual([
      { id: "gpt-4o", contextWindow: 8192, maxOutputTokens: 2048 },
    ]);
  });

  it("keeps the remaining shared spec and drops orphans when removing a duplicate row", async () => {
    const { wrapper, state } = mountModelList({
      defaultModel: "gpt-4o",
      models: ["gpt-4"],
      modelSpecs: [
        { id: "gpt-4o", contextWindow: 128000, maxOutputTokens: 8192 },
        { id: "gpt-4", contextWindow: 8192, maxOutputTokens: 2048 },
      ],
    });

    await wrapper.findAll(".ai-model-row__input")[1].setValue("gpt-4o");
    expect(state.models).toEqual(["gpt-4o"]);
    expect(state.modelSpecs).toHaveLength(2);

    await wrapper.findAll(".ai-model-remove-btn")[1].trigger("click");
    expect(state.defaultModel).toBe("gpt-4o");
    expect(state.models).toEqual([]);
    expect(state.modelSpecs).toEqual([
      { id: "gpt-4o", contextWindow: 128000, maxOutputTokens: 8192 },
    ]);
  });
});
