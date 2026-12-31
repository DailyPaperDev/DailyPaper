import { flushPromises } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const hoisted = vi.hoisted(() => ({
  saveFeedback: null as any,
  archiveFeedback: null as any,
  restoreArchive: null as any,
  deleteArchive: null as any,
  getPreferences: null as any,
  fetchRecommendationPage: null as any,
  saveProfile: null as any,
  rebuildDaily: null as any,
  recommendation: null as any,
  pool: null as any,
  favorites: null as any,
  recommendationReload: null as any,
  poolReload: null as any,
  favoritesReload: null as any,
  markHiddenLocally: null as any,
}));

vi.mock("../../../src/services/feedback", () => ({
  saveFeedbackApi: (...args: unknown[]) => hoisted.saveFeedback(...args),
  archiveFeedbackApi: (...args: unknown[]) => hoisted.archiveFeedback(...args),
  restoreFeedbackArchiveApi: (...args: unknown[]) => hoisted.restoreArchive(...args),
  deleteFeedbackArchiveApi: (...args: unknown[]) => hoisted.deleteArchive(...args),
}));

vi.mock("../../../src/services/preferences", () => ({
  getPreferencesApi: (...args: unknown[]) => hoisted.getPreferences(...args),
}));

vi.mock("../../../src/services/recommendation", () => ({
  fetchRecommendationPageApi: (...args: unknown[]) => hoisted.fetchRecommendationPage(...args),
  saveRecommendationProfileApi: (...args: unknown[]) => hoisted.saveProfile(...args),
}));

vi.mock("../../../src/services/daily", () => ({
  rebuildDailyRecommendationApi: (...args: unknown[]) => hoisted.rebuildDaily(...args),
}));

vi.mock("../../../src/stores/recommendation", () => ({
  useRecommendationStore: () => hoisted.recommendation,
}));

vi.mock("../../../src/stores/pool", () => ({
  usePoolStore: () => hoisted.pool,
}));

vi.mock("../../../src/stores/favorites", () => ({
  useFavoritesStore: () => hoisted.favorites,
}));

import { translate as t } from "../../../src/i18n";
import { useContentStore } from "../../../src/stores/content";
import { usePreferencesStore } from "../../../src/stores/preferences";
import { useUiStore } from "../../../src/stores/ui";
import type { RatingArchive } from "../../../src/types/api";
import {
  deferred,
  makeBootstrap,
  makePreferencesResponse,
  makeRecommendationPageResponse,
} from "../helpers";

function archive(overrides: Partial<RatingArchive> = {}): RatingArchive {
  return {
    id: "archive-1",
    label: "Archive",
    source: "manual",
    createdAt: "2026-02-01T00:00:00Z",
    count: 2,
    stats: { positive: 1, negative: 1, neutral: 0 },
    ratings: { p1: 5, p2: 1 },
    ...overrides,
  };
}

function setup(options: { bootstrap?: boolean } = {}) {
  const content = useContentStore();
  if (options.bootstrap !== false) {
    content.applyBootstrap(makeBootstrap({
      aiConfigured: true,
      aiFeatures: {
        translation: true,
        insights: true,
        recommendation: true,
        agentFollowUps: true,
        agentMemory: true,
        agentAutoCompact: true,
      },
    }));
  }
  const ui = useUiStore();
  const preferences = usePreferencesStore();
  return { content, ui, preferences };
}

beforeEach(() => {
  window.localStorage.clear();
  setActivePinia(createPinia());
  hoisted.saveFeedback = vi.fn();
  hoisted.archiveFeedback = vi.fn();
  hoisted.restoreArchive = vi.fn();
  hoisted.deleteArchive = vi.fn();
  hoisted.getPreferences = vi.fn().mockResolvedValue(makePreferencesResponse());
  hoisted.fetchRecommendationPage = vi.fn();
  hoisted.saveProfile = vi.fn();
  hoisted.rebuildDaily = vi.fn();
  hoisted.recommendationReload = vi.fn().mockResolvedValue(undefined);
  hoisted.poolReload = vi.fn().mockResolvedValue(undefined);
  hoisted.favoritesReload = vi.fn().mockResolvedValue(undefined);
  hoisted.markHiddenLocally = vi.fn();
  hoisted.recommendation = {
    loaded: false,
    record: null,
    reload: (...args: unknown[]) => hoisted.recommendationReload(...args),
  };
  hoisted.pool = {
    loaded: false,
    reload: (...args: unknown[]) => hoisted.poolReload(...args),
  };
  hoisted.favorites = {
    loaded: false,
    reload: (...args: unknown[]) => hoisted.favoritesReload(...args),
    markHiddenLocally: (...args: unknown[]) => hoisted.markHiddenLocally(...args),
  };
});

afterEach(() => {
  vi.useRealTimers();
});

describe("usePreferencesStore refresh", () => {
  it("loads preferences into content, hidden count and profile", async () => {
    const response = makePreferencesResponse({
      hiddenCount: 4,
      recommendation: {
        hasSignal: true,
        stats: { rated: 3, positive: 2, negative: 1, neutral: 0 },
        positiveTags: ["genome"],
        negativeTags: ["noise"],
      },
      recommendationProfile: {
        keywords: ["genome"],
        description: "desc",
        aiEnabled: true,
        aiError: null,
        updatedAt: "2026-02-01",
      },
      archives: [archive()],
      aiConfigured: true,
      aiFeatures: {
        translation: false,
        insights: true,
        recommendation: true,
        agentFollowUps: true,
        agentMemory: true,
        agentAutoCompact: true,
      },
    });
    hoisted.getPreferences.mockResolvedValueOnce(response);
    const { preferences, content } = setup();

    await preferences.refresh();
    expect(preferences.loaded).toBe(true);
    expect(preferences.hiddenCount).toBe(4);
    expect(content.recommendationProfile?.keywords).toEqual(["genome"]);
    expect(content.archives).toHaveLength(1);
    expect(content.recommendation.hasSignal).toBe(true);
    expect(content.aiConfigured).toBe(true);
    expect(content.aiFeatures.translation).toBe(false);
  });

  it("reports refresh failures without marking itself loaded", async () => {
    hoisted.getPreferences.mockRejectedValueOnce(new Error("read failed"));
    const { preferences, ui } = setup();
    await preferences.refresh();
    expect(preferences.loaded).toBe(false);
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("stores.preferences.readFailed", { error: "read failed" }),
    });
  });
});

describe("usePreferencesStore submitRating", () => {
  it("saves a new rating and shows a saved toast", async () => {
    hoisted.saveFeedback.mockResolvedValueOnce({ ok: true, rating: 4 });
    const { preferences, content, ui } = setup();
    ui.currentPage = "pool";

    await preferences.submitRating("p1", 4);
    expect(hoisted.saveFeedback).toHaveBeenCalledWith("p1", 4);
    expect(content.ratingOf("p1")).toBe(4);
    expect(preferences.saving).toBe(false);
    expect(ui.toast).toMatchObject({ isError: false, message: t("stores.preferences.saved") });
  });

  it("clears the rating when clicking the active rating again", async () => {
    hoisted.saveFeedback.mockResolvedValueOnce({ ok: true, rating: null });
    const { preferences, content, ui } = setup();
    content.setRating("p1", 4);

    await preferences.submitRating("p1", 4);
    expect(hoisted.saveFeedback).toHaveBeenCalledWith("p1", null);
    expect(content.ratingOf("p1")).toBeNull();
    expect(ui.toast).toMatchObject({ isError: false, message: t("stores.preferences.ratingCleared") });
  });

  it("handles negative ratings on the pool without hiding globally", async () => {
    hoisted.saveFeedback.mockResolvedValueOnce({ ok: true, rating: 1 });
    const { preferences, content, ui } = setup();
    ui.currentPage = "pool";
    ui.showHidden = true;

    await preferences.submitRating("p1", 1);
    expect(content.ratingOf("p1")).toBe(1);
    expect(ui.showHidden).toBe(false);
    expect(hoisted.getPreferences).toHaveBeenCalled();
    expect(ui.toast).toMatchObject({
      isError: false,
      message: t("stores.preferences.markedNotInterested"),
    });
  });

  it("marks hidden items locally on the favorites page", async () => {
    hoisted.saveFeedback.mockResolvedValueOnce({ ok: true, rating: 1 });
    hoisted.favorites.loaded = true;
    const { preferences, ui } = setup();
    ui.currentPage = "favorites";
    ui.showHidden = true;

    await preferences.submitRating("p1", 1);
    await flushPromises();
    expect(ui.showHidden).toBe(false);
    expect(hoisted.markHiddenLocally).toHaveBeenCalledTimes(1);
    expect(ui.toast).toMatchObject({ isError: false, message: t("stores.preferences.hidden") });
  });

  it("reloads recommendations when a negative rating is submitted", async () => {
    hoisted.saveFeedback.mockResolvedValueOnce({ ok: true, rating: 1 });
    hoisted.recommendation.loaded = true;
    hoisted.recommendation.record = {
      date: "2026-02-01",
      recommendedIds: ["p1", "p2"],
      completed: false,
    };
    const { preferences, ui } = setup();
    ui.currentPage = "recommend";

    await preferences.submitRating("p1", 1);
    expect(hoisted.recommendationReload).toHaveBeenCalledTimes(1);
  });

  it("reloads recommendations when rating completion changes", async () => {
    hoisted.saveFeedback.mockResolvedValueOnce({ ok: true, rating: 4 });
    hoisted.recommendation.loaded = true;
    hoisted.recommendation.record = {
      date: "2026-02-01",
      recommendedIds: ["p1", "p2"],
      completed: false,
    };
    const { preferences, content, ui } = setup();
    content.setRating("p2", 5);
    ui.currentPage = "recommend";

    await preferences.submitRating("p1", 4);
    expect(hoisted.recommendationReload).toHaveBeenCalledTimes(1);
    expect(ui.toast).toMatchObject({ isError: false, message: t("stores.preferences.saved") });
  });

  it("does not reload recommendations when completion is unchanged", async () => {
    hoisted.saveFeedback.mockResolvedValueOnce({ ok: true, rating: 4 });
    hoisted.recommendation.loaded = true;
    hoisted.recommendation.record = {
      date: "2026-02-01",
      recommendedIds: ["p1", "p2"],
      completed: false,
    };
    const { preferences, ui } = setup();
    ui.currentPage = "recommend";

    await preferences.submitRating("p1", 4);
    expect(hoisted.recommendationReload).not.toHaveBeenCalled();
  });

  it("shows the saved toast on non-recommend pages", async () => {
    hoisted.saveFeedback.mockResolvedValueOnce({ ok: true, rating: 4 });
    const { preferences, ui } = setup();
    ui.currentPage = "favorites";

    await preferences.submitRating("p1", 4);
    expect(ui.toast).toMatchObject({ isError: false, message: t("stores.preferences.saved") });
  });

  it("reports save failures and ignores calls before content is ready", async () => {
    hoisted.saveFeedback.mockRejectedValueOnce(new Error("save failed"));
    const ready = setup();
    await ready.preferences.submitRating("p1", 4);
    expect(ready.ui.toast).toMatchObject({
      isError: true,
      message: t("stores.preferences.saveFailed", { error: "save failed" }),
    });
    expect(ready.content.ratingOf("p1")).toBeNull();

    hoisted.saveFeedback.mockClear();
    setActivePinia(createPinia());
    const notReady = setup({ bootstrap: false });
    await notReady.preferences.submitRating("p2", 5);
    expect(hoisted.saveFeedback).not.toHaveBeenCalled();
  });

  it("ignores concurrent submissions while saving", async () => {
    const pending = deferred<{ ok: boolean; rating: number }>();
    hoisted.saveFeedback.mockReturnValueOnce(pending.promise);
    const { preferences } = setup();
    const first = preferences.submitRating("p1", 5);
    await preferences.submitRating("p2", 4);
    expect(hoisted.saveFeedback).toHaveBeenCalledTimes(1);

    pending.resolve({ ok: true, rating: 5 });
    await first;
    expect(preferences.saving).toBe(false);
  });
});

describe("usePreferencesStore archives", () => {
  it("arms archive confirmation and resets after the timeout", async () => {
    vi.useFakeTimers();
    const { preferences } = setup();
    await preferences.archiveAllRatings();
    expect(preferences.archiveArmed).toBe(true);
    expect(hoisted.archiveFeedback).not.toHaveBeenCalled();

    await vi.advanceTimersByTimeAsync(3000);
    expect(preferences.archiveArmed).toBe(false);
  });

  it("archives all ratings once armed and reloads dependent stores", async () => {
    hoisted.archiveFeedback.mockResolvedValueOnce({ ok: true, archive: archive({ count: 3 }) });
    const { preferences, content, ui } = setup();
    content.setRating("p1", 5);
    ui.showHidden = true;
    preferences.archiveArmed = true;

    await preferences.archiveAllRatings();
    expect(hoisted.archiveFeedback).toHaveBeenCalledTimes(1);
    expect(content.ratingOf("p1")).toBeNull();
    expect(ui.showHidden).toBe(false);
    expect(hoisted.recommendationReload).toHaveBeenCalledTimes(1);
    expect(hoisted.poolReload).toHaveBeenCalledTimes(1);
    expect(hoisted.getPreferences).toHaveBeenCalledTimes(1);
    expect(preferences.archiveArmed).toBe(false);
    expect(preferences.saving).toBe(false);
    expect(ui.toast).toMatchObject({
      isError: false,
      message: t("stores.preferences.archived", { count: 3 }),
    });
  });

  it("reports archive failures and ignores archives while saving", async () => {
    hoisted.archiveFeedback.mockRejectedValueOnce(new Error("archive failed"));
    const { preferences, ui } = setup();
    preferences.archiveArmed = true;
    await preferences.archiveAllRatings();
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("stores.preferences.archiveFailed", { error: "archive failed" }),
    });

    preferences.saving = true;
    preferences.archiveArmed = false;
    await preferences.archiveAllRatings();
    expect(preferences.archiveArmed).toBe(false);
  });

  it("restores an archive and replaces ratings", async () => {
    hoisted.restoreArchive.mockResolvedValueOnce({
      ok: true,
      restoredArchive: archive({ ratings: { p2: 4 } }),
      archivedCurrent: archive(),
    });
    const { preferences, content, ui } = setup();
    content.setRating("old", 1);
    preferences.deleteArmedId = "other";

    await preferences.restoreArchive(archive());
    expect(preferences.deleteArmedId).toBeNull();
    expect(hoisted.restoreArchive).toHaveBeenCalledWith("archive-1");
    expect(content.ratingOf("old")).toBeNull();
    expect(content.ratingOf("p2")).toBe(4);
    expect(ui.showHidden).toBe(false);
    expect(hoisted.recommendationReload).toHaveBeenCalled();
    expect(hoisted.poolReload).toHaveBeenCalled();
    expect(hoisted.favoritesReload).toHaveBeenCalled();
    expect(hoisted.getPreferences).toHaveBeenCalled();
    expect(ui.toast).toMatchObject({
      isError: false,
      message: t("stores.preferences.restoredWithArchive"),
    });
  });

  it("uses the plain restored toast when no current archive existed", async () => {
    hoisted.restoreArchive.mockResolvedValueOnce({
      ok: true,
      restoredArchive: archive({ ratings: { p1: 5 } }),
      archivedCurrent: null,
    });
    const { preferences, ui } = setup();
    await preferences.restoreArchive(archive());
    expect(ui.toast).toMatchObject({
      isError: false,
      message: t("stores.preferences.restored"),
    });
  });

  it("reports restore failures", async () => {
    hoisted.restoreArchive.mockRejectedValueOnce(new Error("restore failed"));
    const { preferences, ui } = setup();
    await preferences.restoreArchive(archive());
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("stores.preferences.restoreFailed", { error: "restore failed" }),
    });
  });

  it("arms deletion per archive, resets on timeout and switches targets", async () => {
    vi.useFakeTimers();
    const { preferences } = setup();
    await preferences.deleteArchive(archive({ id: "a1" }));
    expect(preferences.deleteArmedId).toBe("a1");
    await preferences.deleteArchive(archive({ id: "a2" }));
    expect(preferences.deleteArmedId).toBe("a2");

    await vi.advanceTimersByTimeAsync(3000);
    expect(preferences.deleteArmedId).toBeNull();
  });

  it("deletes an armed archive and refreshes preferences", async () => {
    hoisted.deleteArchive.mockResolvedValueOnce({ ok: true });
    const { preferences, ui } = setup();
    preferences.deleteArmedId = "a1";

    await preferences.deleteArchive(archive({ id: "a1" }));
    expect(hoisted.deleteArchive).toHaveBeenCalledWith("a1");
    expect(preferences.deleteArmedId).toBeNull();
    expect(hoisted.getPreferences).toHaveBeenCalledTimes(1);
    expect(ui.toast).toMatchObject({
      isError: false,
      message: t("stores.preferences.archiveDeleted"),
    });
  });

  it("reports delete failures", async () => {
    hoisted.deleteArchive.mockRejectedValueOnce(new Error("delete failed"));
    const { preferences, ui } = setup();
    preferences.deleteArmedId = "a1";
    await preferences.deleteArchive(archive({ id: "a1" }));
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("stores.preferences.deleteFailed", { error: "delete failed" }),
    });
  });
});

describe("usePreferencesStore saveProfile", () => {
  const profile = {
    keywords: ["genome"],
    description: "desc",
    aiEnabled: true,
    aiError: null,
    updatedAt: "2026-02-01",
  };

  it("saves a profile, fetches the daily record and rebuilds when incomplete", async () => {
    hoisted.saveProfile.mockResolvedValueOnce({
      ok: true,
      profile,
      aiStatus: { applied: true, fallback: false },
    });
    hoisted.fetchRecommendationPage.mockResolvedValueOnce(makeRecommendationPageResponse([], {
      record: { date: "2026-02-01", recommendedIds: ["p1", "p2"], completed: false },
      complete: false,
    }));
    hoisted.rebuildDaily.mockResolvedValueOnce({
      ok: true,
      rebuilt: true,
      date: "2026-02-01",
      recommendedIds: ["p1", "p2"],
      completed: false,
    });
    hoisted.getPreferences.mockResolvedValueOnce(makePreferencesResponse({ recommendationProfile: profile }));
    const { preferences, content, ui } = setup();
    content.setRating("p1", 5);

    await preferences.saveProfile(["genome"], "desc", true);

    expect(hoisted.saveProfile).toHaveBeenCalledWith({
      keywords: ["genome"],
      description: "desc",
      aiEnabled: true,
    });
    expect(content.recommendationProfile).toEqual(profile);
    expect(hoisted.fetchRecommendationPage).toHaveBeenCalledWith({
      date: null,
      page: 1,
      pageSize: 1,
      showHidden: false,
    });
    expect(hoisted.rebuildDaily).toHaveBeenCalledWith("2026-02-01");
    expect(hoisted.recommendationReload).toHaveBeenCalled();
    expect(hoisted.poolReload).toHaveBeenCalled();
    expect(hoisted.getPreferences).toHaveBeenCalled();
    expect(preferences.profileSaving).toBe(false);
    expect(ui.toast).toMatchObject({
      isError: false,
      message: `${t("stores.preferences.profileAiUpdated")}${t("stores.preferences.suffixRebuilt")}`,
    });
  });

  it("skips rebuilding when the loaded record is already complete", async () => {
    hoisted.saveProfile.mockResolvedValueOnce({
      ok: true,
      profile,
      aiStatus: { applied: false, fallback: false },
    });
    hoisted.recommendation.loaded = true;
    hoisted.recommendation.record = {
      date: "2026-02-01",
      recommendedIds: ["p1"],
      completed: true,
    };
    const { preferences, content, ui } = setup();
    content.setRating("p1", 5);
    content.setAiFeatures({ recommendation: false });

    await preferences.saveProfile(["genome"], "desc", true);
    expect(hoisted.saveProfile).toHaveBeenCalledWith({
      keywords: ["genome"],
      description: "desc",
      aiEnabled: false,
    });
    expect(hoisted.fetchRecommendationPage).not.toHaveBeenCalled();
    expect(hoisted.rebuildDaily).not.toHaveBeenCalled();
    expect(ui.toast).toMatchObject({
      isError: false,
      message: `${t("stores.preferences.profileSaved")}${t("stores.preferences.suffixCompleted")}`,
    });
  });

  it("omits the suffix when no rebuild or completion happened", async () => {
    hoisted.saveProfile.mockResolvedValueOnce({
      ok: true,
      profile,
      aiStatus: { applied: true, fallback: false },
    });
    hoisted.recommendation.loaded = true;
    hoisted.recommendation.record = {
      date: "2026-02-01",
      recommendedIds: null,
      completed: false,
    };
    const { preferences, ui } = setup();
    await preferences.saveProfile(["genome"], "desc", false);
    expect(hoisted.rebuildDaily).not.toHaveBeenCalled();
    expect(hoisted.fetchRecommendationPage).not.toHaveBeenCalled();
    expect(ui.toast).toMatchObject({
      isError: false,
      message: t("stores.preferences.profileAiUpdated"),
    });
  });

  it("rebuilds when the loaded record is incomplete", async () => {
    hoisted.saveProfile.mockResolvedValueOnce({
      ok: true,
      profile,
      aiStatus: { applied: true, fallback: false },
    });
    hoisted.recommendation.loaded = true;
    hoisted.recommendation.record = {
      date: "2026-02-01",
      recommendedIds: ["p1"],
      completed: false,
    };
    hoisted.rebuildDaily.mockResolvedValueOnce({
      ok: true,
      rebuilt: true,
      date: "2026-02-01",
      recommendedIds: ["p1"],
      completed: false,
    });
    const { preferences } = setup();
    await preferences.saveProfile(["k"], "", true);
    expect(hoisted.rebuildDaily).toHaveBeenCalledWith("2026-02-01");
  });

  it("shows the fallback warning toast when AI profile processing falls back", async () => {
    hoisted.saveProfile.mockResolvedValueOnce({
      ok: true,
      profile,
      aiStatus: { applied: false, fallback: true },
    });
    hoisted.recommendation.loaded = true;
    hoisted.recommendation.record = {
      date: "2026-02-01",
      recommendedIds: null,
      completed: false,
    };
    const { preferences, ui } = setup();
    await preferences.saveProfile(["genome"], "desc", true);
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("stores.preferences.profileSavedFallback"),
    });
  });

  it("reports profile save failures and respects the quiet option", async () => {
    hoisted.saveProfile.mockRejectedValueOnce(new Error("invalid profile"));
    const { preferences, ui } = setup();
    await preferences.saveProfile(["k"], "d", true);
    expect(preferences.profileError).toBe("invalid profile");
    expect(preferences.profileSaving).toBe(false);
    expect(ui.toast).toMatchObject({
      isError: true,
      message: t("stores.preferences.saveFailed", { error: "invalid profile" }),
    });

    ui.hideToast();
    hoisted.saveProfile.mockRejectedValueOnce(new Error("quiet failure"));
    await preferences.saveProfile(["k"], "d", true, true);
    expect(preferences.profileError).toBe("quiet failure");
    expect(ui.toast.visible).toBe(false);
  });

  it("ignores concurrent profile saves while saving", async () => {
    const pending = deferred<{ ok: boolean; profile: typeof profile; aiStatus: null }>();
    hoisted.saveProfile.mockReturnValueOnce(pending.promise);
    hoisted.recommendation.loaded = true;
    hoisted.recommendation.record = {
      date: "2026-02-01",
      recommendedIds: null,
      completed: false,
    };
    const { preferences } = setup();
    const first = preferences.saveProfile(["a"], "", false);
    await preferences.saveProfile(["b"], "", false);
    expect(hoisted.saveProfile).toHaveBeenCalledTimes(1);

    pending.resolve({ ok: true, profile, aiStatus: null });
    await first;
    expect(preferences.profileSaving).toBe(false);
  });
});

describe("usePreferencesStore toggleHidden", () => {
  it("toggles hidden visibility and reloads recommendations and favorites", async () => {
    const { preferences, ui } = setup();
    preferences.toggleHidden();
    expect(ui.showHidden).toBe(true);
    await flushPromises();
    expect(hoisted.recommendationReload).toHaveBeenCalledTimes(1);
    expect(hoisted.favoritesReload).toHaveBeenCalledTimes(1);

    preferences.toggleHidden();
    expect(ui.showHidden).toBe(false);
    await flushPromises();
    expect(hoisted.recommendationReload).toHaveBeenCalledTimes(2);
    expect(hoisted.favoritesReload).toHaveBeenCalledTimes(2);
  });
});
