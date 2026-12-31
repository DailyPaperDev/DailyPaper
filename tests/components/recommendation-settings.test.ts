import { afterEach, describe, expect, it, vi } from "vitest";
import { nextTick } from "vue";
import RecommendationSettings from "../../src/components/preferences/RecommendationSettings.vue";
import { useContentStore } from "../../src/stores/content";
import { usePreferencesStore } from "../../src/stores/preferences";
import { useUiStore } from "../../src/stores/ui";
import type { BootstrapData, RatingArchive } from "../../src/types/api";
import { createTestPinia, mountWithI18n } from "./helpers";
import { translate as t } from "../../src/i18n";

function configureAi(
  content: ReturnType<typeof useContentStore>,
  options: { configured?: boolean; recommendation?: boolean } = {},
): void {
  content.applyBootstrap({
    aiConfigured: options.configured ?? true,
    aiFeatures: {
      translation: true,
      insights: true,
      recommendation: options.recommendation ?? true,
      agentFollowUps: true,
      agentMemory: true,
      agentAutoCompact: true,
    },
    summary: { favoriteCount: 0 },
    signature: "",
  } as unknown as BootstrapData);
}

function setup(options: {
  configured?: boolean;
  recommendation?: boolean;
  profile?: {
    keywords?: string[];
    description?: string;
    aiEnabled?: boolean;
    aiError?: string | null;
  };
  archives?: RatingArchive[];
} = {}) {
  const pinia = createTestPinia();
  const content = useContentStore();
  const preferences = usePreferencesStore();
  const ui = useUiStore();
  const refresh = vi.spyOn(preferences, "refresh").mockResolvedValue();
  const saveProfile = vi.spyOn(preferences, "saveProfile").mockResolvedValue();
  const toggleHidden = vi.spyOn(preferences, "toggleHidden").mockImplementation(() => {});
  const archiveAllRatings = vi.spyOn(preferences, "archiveAllRatings").mockResolvedValue();
  const restoreArchive = vi.spyOn(preferences, "restoreArchive").mockResolvedValue();
  const deleteArchive = vi.spyOn(preferences, "deleteArchive").mockResolvedValue();

  configureAi(content, {
    configured: options.configured,
    recommendation: options.recommendation,
  });
  if (options.profile) {
    content.setProfile({
      keywords: options.profile.keywords ?? [],
      description: options.profile.description ?? "",
      aiEnabled: options.profile.aiEnabled ?? false,
      aiError: options.profile.aiError ?? null,
      updatedAt: "2024-01-01T00:00:00Z",
    });
  }
  if (options.archives) content.archives = options.archives;

  const wrapper = mountWithI18n(RecommendationSettings, {
    global: { plugins: [pinia] },
  });
  return {
    wrapper,
    pinia,
    content,
    preferences,
    ui,
    spies: {
      refresh,
      saveProfile,
      toggleHidden,
      archiveAllRatings,
      restoreArchive,
      deleteArchive,
    },
  };
}

async function settle(): Promise<void> {
  await nextTick();
  await nextTick();
  await nextTick();
}

const ARCHIVES: RatingArchive[] = [
  {
    id: "a1",
    label: "档案一",
    source: "auto",
    createdAt: "2024-03-05T08:30:00Z",
    count: 5,
    stats: { positive: 3, negative: 1, neutral: 1 },
    ratings: {},
  },
  {
    id: "a2",
    label: "档案二",
    source: "reset",
    createdAt: "not-a-date",
    count: 2,
    stats: { positive: 1, negative: 1, neutral: 0 },
    ratings: {},
  },
  {
    id: "a3",
    label: "档案三",
    source: "manual",
    createdAt: "2024-03-07T10:00:00Z",
    count: 1,
    stats: { positive: 1, negative: 0, neutral: 0 },
    ratings: {},
  },
];

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe("RecommendationSettings", () => {
  it("refreshes on mount and renders empty rating stats", async () => {
    const { wrapper, spies } = setup();
    await settle();
    expect(spies.refresh).toHaveBeenCalledTimes(1);
    const summary = wrapper.find("#preferences-summary");
    expect(summary.find(".settings-card-title").text()).toBe(t("recommendationSettings.statsTitle"));
    expect(summary.findAll(".pref-line").map((p) => p.text())).toEqual([t("recommendationSettings.noRatings")]);
    expect(wrapper.find("#clear-ratings").exists()).toBe(false);
    expect(wrapper.find("#recommendation-prefs").exists()).toBe(true);
    expect(wrapper.find("#rating-archives").exists()).toBe(false);
  });

  it("renders rating stats, tags, hidden toggle and archive arming state", async () => {
    const { wrapper, content, preferences, ui, spies } = setup();
    content.recommendation.stats = { rated: 9, positive: 5, negative: 2, neutral: 2 };
    content.recommendation.positiveTags = ["alpha", "beta", "gamma", "delta", "epsilon"];
    content.recommendation.negativeTags = ["neg1", "neg2", "neg3", "neg4"];
    preferences.hiddenCount = 3;
    await settle();

    const lines = wrapper.find("#preferences-summary").findAll(".pref-line").map((p) => p.text());
    expect(lines).toContain(t("recommendationSettings.ratedCount", { count: 9 }));
    expect(lines).toContain(
      t("recommendationSettings.positiveNegative", { positive: 5, negative: 2 })
      + t("recommendationSettings.neutralSuffix", { neutral: 2 }),
    );
    expect(wrapper.find(".pos-text").text()).toBe("alpha、beta、gamma、delta");
    expect(wrapper.find(".neg-text").text()).toBe("neg1、neg2、neg3");
    const hiddenLine = wrapper.find("#toggle-hidden");
    expect(hiddenLine.exists()).toBe(true);
    expect(hiddenLine.text()).toBe(t("common.show"));
    await hiddenLine.trigger("click");
    expect(spies.toggleHidden).toHaveBeenCalledTimes(1);
    ui.showHidden = true;
    await nextTick();
    expect(wrapper.find("#toggle-hidden").text()).toBe(t("common.hide"));

    const clear = wrapper.find("#clear-ratings");
    expect(clear.text()).toBe(t("recommendationSettings.archiveButton"));
    expect(clear.classes()).not.toContain("is-armed");
    await clear.trigger("click");
    expect(spies.archiveAllRatings).toHaveBeenCalledTimes(1);
    preferences.archiveArmed = true;
    await nextTick();
    expect(wrapper.find("#clear-ratings").text()).toBe(t("recommendationSettings.archiveConfirm"));
    expect(wrapper.find("#clear-ratings").classes()).toContain("is-armed");
  });

  it("renders profile inputs, AI controls, errors and emits configure-ai", async () => {
    const { wrapper, content, preferences } = setup({
      configured: true,
      profile: {
        keywords: ["llm", "agent"],
        description: "关注大模型推理",
        aiEnabled: true,
        aiError: "AI 生成失败",
      },
    });
    preferences.profileError = "读取偏好失败";
    await settle();

    const keywords = wrapper.find<HTMLInputElement>("#recommend-keywords-input");
    expect(keywords.element.value).toBe("llm，agent");
    expect(keywords.attributes("maxlength")).toBe("500");
    expect(keywords.attributes("placeholder")).toBe(t("recommendationSettings.keywordsPlaceholder"));
    const description = wrapper.find<HTMLTextAreaElement>("#recommend-description-input");
    expect(description.element.value).toBe("关注大模型推理");
    expect(description.attributes("rows")).toBe("2");
    expect(description.attributes("maxlength")).toBe("1000");

    const toggle = wrapper.find<HTMLInputElement>("#recommend-ai-toggle");
    expect(toggle.exists()).toBe(true);
    expect(toggle.element.checked).toBe(true);
    expect(toggle.attributes("disabled")).toBeUndefined();
    expect(wrapper.find("#recommend-ai-settings-link").exists()).toBe(false);
    const alerts = wrapper.findAll(".pref-error[role='alert']");
    expect(alerts.map((a) => a.text())).toEqual(["AI 生成失败", "读取偏好失败"]);

    preferences.profileSaving = true;
    await nextTick();
    expect(wrapper.find("#recommend-keywords-input").attributes("disabled")).toBeUndefined();
    expect(wrapper.find("#recommend-description-input").attributes("disabled")).toBeUndefined();
    expect(wrapper.find("#recommend-ai-toggle").attributes("disabled")).toBeUndefined();
    preferences.profileSaving = false;
    await nextTick();

    // AI unavailable: toggle disabled, configure link shown and emits
    content.setAiConfigured(false);
    await settle();
    expect(wrapper.find("#recommend-ai-toggle").attributes("disabled")).toBeDefined();
    const link = wrapper.find("#recommend-ai-settings-link");
    expect(link.exists()).toBe(true);
    expect(link.text()).toBe(t("recommendationSettings.configureAi"));
    await link.trigger("click");
    expect(wrapper.emitted("configure-ai")).toHaveLength(1);

    // AI feature disabled: row is removed entirely and aiError hidden
    content.setAiFeatures({ recommendation: false });
    await settle();
    expect(wrapper.find(".pref-ai-row").exists()).toBe(false);
    expect(wrapper.findAll(".pref-error[role='alert']").map((a) => a.text())).toEqual(["读取偏好失败"]);
  });

  it("auto-saves a valid AI toggle immediately and clears error state", async () => {
    const { wrapper, spies } = setup({
      configured: true,
      profile: { keywords: ["llm"], description: "desc", aiEnabled: false },
    });
    await settle();
    const toggle = wrapper.find<HTMLInputElement>("#recommend-ai-toggle");
    expect(toggle.element.checked).toBe(false);

    await toggle.setValue(true);
    await settle();
    expect(spies.saveProfile).toHaveBeenCalledTimes(1);
    expect(spies.saveProfile).toHaveBeenLastCalledWith(["llm"], "desc", true, true);
    expect(wrapper.find(".pref-error").exists()).toBe(false);

    await toggle.setValue(false);
    await settle();
    expect(spies.saveProfile).toHaveBeenCalledTimes(2);
    expect(spies.saveProfile).toHaveBeenLastCalledWith(["llm"], "desc", false, true);
  });

  it("blocks AI autosave without keywords/description and recovers after disabling AI", async () => {
    const { wrapper, spies } = setup({
      configured: true,
      profile: { keywords: [], description: "", aiEnabled: false },
    });
    await settle();
    const toggle = wrapper.find<HTMLInputElement>("#recommend-ai-toggle");

    await toggle.setValue(true);
    await settle();
    expect(spies.saveProfile).not.toHaveBeenCalled();
    expect(wrapper.find(".pref-error").text()).toBe(t("recommendationSettings.needKeywords"));

    await toggle.setValue(false);
    await settle();
    expect(spies.saveProfile).toHaveBeenCalledTimes(1);
    expect(spies.saveProfile).toHaveBeenLastCalledWith([], "", false, true);
    expect(wrapper.find(".pref-error").exists()).toBe(false);
  });

  it("saves keyword and description only when leaving the field, deduplicating and trimming", async () => {
    vi.useFakeTimers();
    const { wrapper, spies } = setup({
      configured: true,
      profile: {
        keywords: [],
        description: "",
        aiEnabled: true,
        aiError: null,
      },
    });
    await settle();
    const keywords = wrapper.find("#recommend-keywords-input");
    const description = wrapper.find("#recommend-description-input");
    (keywords.element as HTMLInputElement).value = "LLM，agent; llm、搜索、 ";
    await keywords.trigger("input");
    (description.element as HTMLTextAreaElement).value = "  关注推理  ";
    await description.trigger("input");
    vi.advanceTimersByTime(5000);
    await settle();
    expect(spies.saveProfile).not.toHaveBeenCalled();

    await keywords.trigger("change");
    await settle();
    expect(spies.saveProfile).toHaveBeenCalledTimes(1);
    expect(spies.saveProfile).toHaveBeenLastCalledWith(
      ["LLM", "agent", "搜索"],
      "关注推理",
      true,
      true,
    );
  });

  it("queues a blur save without dropping later edits while a save is in flight", async () => {
    let resolveFirst: () => void = () => {};
    const firstSave = new Promise<void>((resolve) => {
      resolveFirst = resolve;
    });
    const { wrapper, spies } = setup({
      configured: true,
      profile: { keywords: [], description: "", aiEnabled: true },
    });
    spies.saveProfile.mockReturnValueOnce(firstSave);
    await settle();

    const keywords = wrapper.find("#recommend-keywords-input");
    const description = wrapper.find("#recommend-description-input");
    (keywords.element as HTMLInputElement).value = "first";
    await keywords.trigger("input");
    await keywords.trigger("change");
    expect(spies.saveProfile).toHaveBeenCalledTimes(1);

    (description.element as HTMLTextAreaElement).value = "second";
    await description.trigger("input");
    await description.trigger("change");
    expect(spies.saveProfile).toHaveBeenCalledTimes(1);

    resolveFirst();
    await settle();
    expect(spies.saveProfile).toHaveBeenCalledTimes(2);
    expect(spies.saveProfile).toHaveBeenLastCalledWith(["first"], "second", true, true);
  });

  it("shows local error after leaving an invalid field when AI is not configured", async () => {
    const { wrapper, spies } = setup({
      configured: false,
      profile: {
        keywords: ["existing"],
        description: "",
        aiEnabled: true,
        aiError: null,
      },
    });
    await settle();
    const keywords = wrapper.find("#recommend-keywords-input");
    expect((keywords.element as HTMLInputElement).value).toBe("existing");
    (keywords.element as HTMLInputElement).value = "existing, next";
    await keywords.trigger("input");
    await settle();
    expect(spies.saveProfile).not.toHaveBeenCalled();
    expect(wrapper.find(".pref-error").exists()).toBe(false);
    await keywords.trigger("change");
    await settle();
    expect(spies.saveProfile).not.toHaveBeenCalled();
    expect(wrapper.find(".pref-error").text()).toBe(t("recommendationSettings.needAiConfig"));
  });

  it("renders archives with restore/delete actions and armed delete state", async () => {
    const { wrapper, preferences, spies } = setup({ archives: ARCHIVES });
    await settle();
    const section = wrapper.find("#rating-archives");
    expect(section.exists()).toBe(true);
    expect(section.find(".settings-card-title").text()).toBe(
      t("recommendationSettings.archivesTitle"),
    );
    const items = section.findAll(".archive-item");
    expect(items).toHaveLength(3);
    expect(items.map((item) => item.find(".archive-title").text())).toEqual([
      "档案一", "档案二", "档案三",
    ]);
    const metas = items.map((item) => item.find(".archive-meta").text());
    expect(metas[0]).toContain("自动归档");
    expect(metas[0]).toContain("5 条");
    expect(metas[0]).toContain("+3 / -1");
    expect(metas[1]).toContain("not-a-date");
    expect(metas[1]).toContain("重置归档");
    expect(metas[2]).toContain("手动归档");

    const restore0 = items[0].find("button.archive-restore");
    const delete0 = items[0].find("button.archive-delete");
    expect(restore0.attributes("data-restore-archive")).toBe("a1");
    expect(delete0.attributes("data-delete-archive")).toBe("a1");
    expect(delete0.text()).toBe(t("recommendationSettings.delete"));
    expect(delete0.classes()).not.toContain("is-armed");
    expect(restore0.attributes("disabled")).toBeUndefined();

    await restore0.trigger("click");
    expect(spies.restoreArchive).toHaveBeenCalledWith(ARCHIVES[0]);
    await delete0.trigger("click");
    expect(spies.deleteArchive).toHaveBeenCalledWith(ARCHIVES[0]);

    preferences.deleteArmedId = "a2";
    await nextTick();
    expect(wrapper.find("button[data-delete-archive='a1']").classes()).not.toContain("is-armed");
    const armed = wrapper.find("button[data-delete-archive='a2']");
    expect(armed.classes()).toContain("is-armed");
    expect(armed.text()).toBe(t("recommendationSettings.deleteConfirm"));

    preferences.saving = true;
    await nextTick();
    wrapper.findAll("button.archive-restore, button.archive-delete").forEach((button) => {
      expect(button.attributes("disabled")).toBeDefined();
    });
  });
});
