import type { AppData } from "../types/api";

export function contentSignature(data: AppData): string {
  return [
    data.meta?.latestRun || "",
    data.meta?.updatedAt || "",
    data.meta?.lastSyncAt || "",
    data.runs?.length || 0,
    data.papers?.length || 0,
    data.feedback?.updatedAt || "",
    (data.feedback?.archives || []).map((archive) => `${archive.id}:${archive.createdAt}`).join(","),
    data.recommendationProfile?.updatedAt || "",
    data.recommendationProfile?.mode || "",
    (data.dailyRecommendations || []).map((record) => (
      `${record.date}:${record.recommendedIds === null ? "-" : record.recommendedIds.length}:${record.completed ? 1 : 0}`
    )).join(","),
    // AI configuration can change in another tab. Without it in the signature, polling
    // treats the fresh state as unchanged and an already-open tab stays "not configured".
    data.aiConfigured ? "ai:1" : "ai:0",
    data.favorites?.length || 0,
    (data.favorites || []).reduce((total, item) => total + (item.note || "").length, 0),
  ].join("|");
}
