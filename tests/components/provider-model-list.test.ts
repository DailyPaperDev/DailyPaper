import { describe, expect, it } from "vitest";
import { defineComponent, h, reactive } from "vue";
import ProviderModelList from "../../src/components/settings/ProviderModelList.vue";
import type { AiProviderModelSpec } from "../../src/types/api";
import { translate as t } from "../../src/i18n";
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

async function expandAllRows(wrapper: ReturnType<typeof mountModelList>["wrapper"]): Promise<void> {
  for (const toggle of wrapper.findAll(".ai-model-row__toggle")) {
    if (toggle.attributes("aria-expanded") === "false") await toggle.trigger("click");
  }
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

    await expandAllRows(wrapper);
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

    await expandAllRows(wrapper);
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

    await expandAllRows(wrapper);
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

    await expandAllRows(wrapper);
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

    await expandAllRows(wrapper);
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

describe("ProviderModelList disclosure and ordering", () => {
  it("shows the actual non-empty model count without a fixed limit", async () => {
    const empty = mountModelList({ defaultModel: "", models: [], modelSpecs: [] });
    expect(empty.wrapper.find(".ai-model-list__count").text()).toBe("0");

    await empty.wrapper.find(".ai-model-row__input").setValue("gpt-4o");
    expect(empty.wrapper.find(".ai-model-list__count").text()).toBe("1");
    const many = Array.from({ length: 40 }, (_, index) => `model-${index}`);
    const full = mountModelList({
      defaultModel: "default-model",
      models: many,
      modelSpecs: [],
    });
    expect(full.wrapper.find(".ai-model-list__count").text()).toBe("41");
    expect(full.wrapper.find(".ai-model-add-btn").attributes("disabled")).toBeUndefined();
  });

  it("starts with collapsed model summaries and expands a row on demand", async () => {
    const { wrapper } = mountModelList({
      defaultModel: "gpt-4o-mini",
      models: ["gpt-4o"],
      modelSpecs: [
        { id: "gpt-4o-mini", contextWindow: 128000, maxOutputTokens: 8192 },
        { id: "gpt-4o", contextWindow: 1000000, maxOutputTokens: 32768 },
      ],
    });

    expect(wrapper.findAll(".ai-model-row__input")).toHaveLength(0);
    expect(wrapper.findAll(".ai-model-row__summary")).toHaveLength(2);
    expect(wrapper.findAll(".ai-model-row__summary-id").map((node) => node.text()))
      .toEqual(["gpt-4o-mini", "gpt-4o"]);
    expect(wrapper.findAll(".ai-model-row__summary-meta").map((node) => node.text()))
      .toEqual(["128K / 8.2K", "1M / 32.8K"]);

    await wrapper.findAll(".ai-model-row__toggle")[0].trigger("click");
    expect(wrapper.findAll(".ai-model-row__input")).toHaveLength(1);
    expect(wrapper.find(".ai-model-row__input").attributes("aria-label"))
      .toBe(t("settingsPage.ai.modelRowAria", { index: 1 }));
    expect(wrapper.findAll('[data-limit-field="contextWindow"]')).toHaveLength(1);
  });

  it("expands a newly added empty model row", async () => {
    const { wrapper, state } = mountModelList({
      defaultModel: "gpt-4o-mini",
      models: [],
      modelSpecs: [],
    });

    await wrapper.find(".ai-model-add-btn").trigger("click");
    expect(state.models).toEqual([""]);
    expect(wrapper.findAll(".ai-model-row__input")).toHaveLength(1);
    expect(wrapper.findAll(".ai-model-row")[1].attributes("data-expanded")).toBe("true");
  });

  it("reorders appended models with the keyboard and keeps specs attached", async () => {
    const { wrapper, state } = mountModelList({
      defaultModel: "default-model",
      models: ["model-a", "model-b"],
      modelSpecs: [
        { id: "default-model", contextWindow: 64000 },
        { id: "model-a", contextWindow: 128000 },
        { id: "model-b", contextWindow: 200000 },
      ],
    });

    const modelA = wrapper.findAll(".ai-model-row")[1];
    await modelA.trigger("keydown", { key: "ArrowDown" });
    expect(state.models).toEqual(["model-b", "model-a"]);
    expect(state.modelSpecs).toEqual([
      { id: "default-model", contextWindow: 64000 },
      { id: "model-a", contextWindow: 128000 },
      { id: "model-b", contextWindow: 200000 },
    ]);
  });
});
