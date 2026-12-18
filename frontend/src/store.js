import { nextTick, reactive } from "vue";
import { api } from "./api";
import {
  allJournals,
  buildAiPrompt,
  contentSignature,
  parseQuery,
  sortByInterest,
  sortedAndFiltered,
} from "./utils";

export const state = reactive({
  data: null,
  ready: false,
  fatalError: "",
  tab: "recommend",
  date: null,
  scope: "day",
  query: "",
  journal: "all",
  availability: "all",
  sort: "interest",
  showHidden: false,
  dailyDate: null,
  recommendMessage: "",
  expandedAbstracts: new Set(),
  chineseView: new Set(),
  translatingIds: new Set(),
  aiSettings: null,
  toast: { message: "", isError: false, visible: false },
  saving: false,
  dailyLoading: false,
  favoriteBusy: false,
  pdfLoadingIds: new Set(),
  clearArmed: false,
  updateCheckInFlight: false,
  pendingTranslationPaperId: null,
  recommendOrder: null,
  dailyOrderIds: [],
  dataSignature: "",
});

let toastTimer = null;
let clearTimer = null;
let pollingStarted = false;

export function showToast(message, isError = false) {
  state.toast.message = message;
  state.toast.isError = isError;
  state.toast.visible = true;
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    state.toast.visible = false;
  }, 2600);
}

export function paperById(paperId) {
  return state.data?.papers?.find((paper) => paper.id === paperId) || null;
}

export function favoriteRecord(paperId) {
  return (state.data?.favorites || []).find((item) => item.paperId === paperId) || null;
}

export function favoritePapers() {
  return (state.data?.favorites || []).map((item) => paperById(item.paperId)).filter(Boolean);
}

export function allDailyRecommendations() {
  return Array.isArray(state.data?.dailyRecommendations) ? state.data.dailyRecommendations : [];
}

export function selectedDailyRecord() {
  const records = allDailyRecommendations();
  if (!records.length) return null;
  if (state.dailyDate) {
    const requested = records.find((record) => record.date === state.dailyDate);
    if (requested) return requested;
  }
  return records[0];
}

export function isDailyRecordComplete(record) {
  return Boolean(
    record
    && Array.isArray(record.recommendedIds)
    && record.recommendedIds.every((paperId) => state.data.feedback.ratings[paperId] !== undefined)
  );
}

export function currentBasePapers() {
  const daily = state.data.papers.filter((paper) => !paper.poolOnly);
  if (state.scope === "all") return daily;
  return daily.filter((paper) => paper.runDate === state.date);
}

export function hiddenCountIn(scopePapers) {
  const ratings = state.data.feedback.ratings;
  return scopePapers.filter((paper) => ratings[paper.id] === 1).length;
}

export function eligibleScopePapers(scopePapers) {
  if (state.showHidden) return scopePapers;
  const ratings = state.data.feedback.ratings;
  return scopePapers.filter((paper) => ratings[paper.id] !== 1);
}

export function normalizeDailyState() {
  const { runs } = state.data;
  if (!runs.some((run) => run.date === state.date)) {
    state.date = state.data.meta.latestRun || runs[0]?.date;
  }
  const base = eligibleScopePapers(currentBasePapers());
  const names = new Set(base.map((paper) => paper.journal));
  if (state.journal !== "all" && !names.has(state.journal)) state.journal = "all";
}

export function rebuildDailyOrder() {
  if (!state.data) return;
  normalizeDailyState();
  const tokens = parseQuery(state.query);
  const filtered = sortedAndFiltered(eligibleScopePapers(currentBasePapers()), tokens, state);
  state.dailyOrderIds = filtered.map((paper) => paper.id);
}

export function buildRecommendOrder(record) {
  const ratings = state.data.feedback.ratings;
  const recommended = record.recommendedIds.map((paperId) => paperById(paperId)).filter(Boolean);
  const recommendedShown = sortByInterest(
    state.showHidden ? recommended : recommended.filter((paper) => ratings[paper.id] !== 1),
    state
  );
  const recommendedSet = new Set(record.recommendedIds);
  const others = sortByInterest(
    state.data.papers.filter((paper) => (
      !recommendedSet.has(paper.id) && (state.showHidden || ratings[paper.id] !== 1)
    )),
    state
  );
  return {
    date: record.date,
    todayIds: recommendedShown.map((paper) => paper.id),
    otherIds: others.map((paper) => paper.id),
  };
}

export function rebuildRecommendOrder() {
  const record = selectedDailyRecord();
  if (!record || !isDailyRecordComplete(record)) {
    state.recommendOrder = null;
    return;
  }
  state.recommendOrder = buildRecommendOrder(record);
}

export async function ensureDailyRecommendation() {
  const record = selectedDailyRecord();
  if (!record || Array.isArray(record.recommendedIds) || state.dailyLoading) return false;
  state.dailyLoading = true;
  try {
    const result = await api("/api/daily-recommendations/ensure", {
      method: "POST",
      body: JSON.stringify({ date: record.date }),
    });
    state.data = result;
    state.dataSignature = contentSignature(result);
    state.recommendMessage = "";
    rebuildDailyOrder();
    return true;
  } catch (error) {
    state.recommendMessage = `生成每日推荐失败：${error.message}`;
    return false;
  } finally {
    state.dailyLoading = false;
  }
}

function paperAnchorTop(paperId) {
  const entry = document.querySelector(`.paper-entry[data-paper-id="${CSS.escape(paperId)}"]`);
  return entry ? entry.getBoundingClientRect().top : null;
}

function restorePaperAnchor(paperId, anchorTop) {
  const entry = document.querySelector(`.paper-entry[data-paper-id="${CSS.escape(paperId)}"]`);
  if (entry && typeof anchorTop === "number") {
    window.scrollBy({ top: entry.getBoundingClientRect().top - anchorTop, left: 0, behavior: "instant" });
  }
}

export async function submitRating(paperId, clickedRating) {
  if (state.saving) return;
  state.saving = true;
  const current = state.data.feedback.ratings[paperId] || null;
  const nextRating = current === clickedRating ? null : clickedRating;
  const beforeDaily = state.tab === "recommend" ? selectedDailyRecord() : null;
  const wasDailyComplete = state.tab === "recommend" && isDailyRecordComplete(beforeDaily);
  const anchorTop = paperAnchorTop(paperId);
  try {
    const updated = await api("/api/feedback", {
      method: "POST",
      body: JSON.stringify({ paperId, rating: nextRating }),
    });
    state.data = updated;
    state.dataSignature = contentSignature(updated);
    if (nextRating === 1) state.showHidden = false;
    if (state.tab === "recommend") {
      const nowDailyComplete = isDailyRecordComplete(selectedDailyRecord());
      if (!(wasDailyComplete && nowDailyComplete)) {
        rebuildRecommendOrder();
        await nextTick();
        restorePaperAnchor(paperId, anchorTop);
      }
    } else if (state.tab === "daily") {
      // Daily archive order is frozen while reading; only current ratings change.
    } else {
      await nextTick();
      restorePaperAnchor(paperId, anchorTop);
    }
    if (nextRating === null) showToast("已取消评分");
    else if (nextRating === 1) showToast("已隐藏");
    else showToast("已保存");
  } catch (error) {
    showToast(`保存失败：${error.message}`, true);
  } finally {
    state.saving = false;
  }
}

export function disarmClear() {
  state.clearArmed = false;
  if (clearTimer) {
    window.clearTimeout(clearTimer);
    clearTimer = null;
  }
}

export async function clearAllRatings() {
  if (state.saving) return;
  if (!state.clearArmed) {
    state.clearArmed = true;
    clearTimer = window.setTimeout(() => {
      state.clearArmed = false;
      clearTimer = null;
    }, 3000);
    return;
  }
  disarmClear();
  state.saving = true;
  try {
    const updated = await api("/api/feedback/reset", { method: "POST", body: "{}" });
    state.data = updated;
    state.dataSignature = contentSignature(updated);
    state.showHidden = false;
    rebuildDailyOrder();
    rebuildRecommendOrder();
    showToast("已清空评分");
  } catch (error) {
    showToast(`清空失败：${error.message}`, true);
  } finally {
    state.saving = false;
  }
}

export function toggleHidden() {
  state.showHidden = !state.showHidden;
  rebuildDailyOrder();
  rebuildRecommendOrder();
}

export function toggleAbstract(paperId) {
  if (state.expandedAbstracts.has(paperId)) state.expandedAbstracts.delete(paperId);
  else state.expandedAbstracts.add(paperId);
}

export async function translateAbstract(paperId) {
  const paper = paperById(paperId);
  if (!paper) return;
  if (state.chineseView.has(paperId)) {
    state.chineseView.delete(paperId);
    return;
  }
  if (paper.abstractZh) {
    state.chineseView.add(paperId);
    return;
  }
  if (!state.data.aiConfigured) {
    state.pendingTranslationPaperId = paperId;
    showToast("请先配置 API Key");
    await switchTab("settings");
    await nextTick();
    document.getElementById("ai-api-key-input")?.focus();
    return;
  }
  if (state.translatingIds.has(paperId)) return;
  state.translatingIds.add(paperId);
  try {
    const result = await api("/api/translate", { method: "POST", body: JSON.stringify({ paperId }) });
    if (!result.text) throw new Error("没有返回译文");
    paper.abstractZh = result.text;
    paper.translationModel = result.model || "";
    paper.translatedAt = new Date().toISOString();
    state.chineseView.add(paperId);
    showToast(result.cached ? "已切换中文" : "已翻译");
  } catch (error) {
    showToast(`翻译失败：${error.message}`, true);
  } finally {
    state.translatingIds.delete(paperId);
  }
}

export async function refreshAiSettings() {
  try {
    const settings = await api("/api/ai/settings");
    state.aiSettings = settings;
    state.data.aiConfigured = Boolean(settings.configured);
  } catch (error) {
    showToast(`读取 AI 设置失败：${error.message}`, true);
  }
}

export async function saveAiSettings(key) {
  const trimmed = String(key || "").trim();
  if (!trimmed) {
    showToast("请输入 API Key", true);
    return false;
  }
  try {
    const settings = await api("/api/ai/settings", { method: "POST", body: JSON.stringify({ apiKey: trimmed }) });
    state.aiSettings = settings;
    state.data.aiConfigured = Boolean(settings.configured);
    showToast("已保存");
    const pending = state.pendingTranslationPaperId;
    state.pendingTranslationPaperId = null;
    if (pending) {
      await switchTab("recommend");
      await translateAbstract(pending);
    }
    return true;
  } catch (error) {
    showToast(`保存失败：${error.message}`, true);
    return false;
  }
}

export async function clearAiSettings() {
  if (!window.confirm("清除本机保存的 OpenCode Go API Key？")) return;
  try {
    const settings = await api("/api/ai/settings", { method: "POST", body: JSON.stringify({ clear: true }) });
    state.aiSettings = settings;
    state.data.aiConfigured = Boolean(settings.configured);
    showToast("已清除 API Key");
  } catch (error) {
    showToast(`清除失败：${error.message}`, true);
  }
}

export async function toggleFavorite(paperId, favorite) {
  if (state.favoriteBusy) return;
  state.favoriteBusy = true;
  const anchorTop = paperAnchorTop(paperId);
  try {
    const updated = await api("/api/favorites", {
      method: "POST",
      body: JSON.stringify({ paperId, favorite }),
    });
    state.data = updated;
    state.dataSignature = contentSignature(updated);
    await nextTick();
    restorePaperAnchor(paperId, anchorTop);
    showToast(favorite ? "已收藏" : "已取消收藏");
  } catch (error) {
    showToast(`收藏操作失败：${error.message}`, true);
  } finally {
    state.favoriteBusy = false;
  }
}

export async function saveFavoriteNote(paperId, note) {
  if (state.favoriteBusy) return;
  state.favoriteBusy = true;
  const anchorTop = paperAnchorTop(paperId);
  try {
    const updated = await api("/api/favorites/note", {
      method: "POST",
      body: JSON.stringify({ paperId, note }),
    });
    state.data = updated;
    state.dataSignature = contentSignature(updated);
    await nextTick();
    restorePaperAnchor(paperId, anchorTop);
    showToast("笔记已保存");
  } catch (error) {
    showToast(`笔记保存失败：${error.message}`, true);
  } finally {
    state.favoriteBusy = false;
  }
}

export async function lookupFavoritePdf(paperId) {
  if (state.pdfLoadingIds.has(paperId)) return;
  state.pdfLoadingIds.add(paperId);
  const anchorTop = paperAnchorTop(paperId);
  let result = null;
  let failure = null;
  try {
    result = await api("/api/favorites/pdf", { method: "POST", body: JSON.stringify({ paperId }) });
    if (result && result.papers) {
      state.data = result;
      state.dataSignature = contentSignature(result);
    }
  } catch (error) {
    failure = error;
  }
  state.pdfLoadingIds.delete(paperId);
  await nextTick();
  restorePaperAnchor(paperId, anchorTop);
  if (failure) showToast(`PDF 查找失败：${failure.message}`, true);
  else if (result) showToast(result.message || (result.found ? "已找到开放获取资源" : "未找到开放获取 PDF"), false);
}

export async function copyAiPrompt(paperId) {
  const paper = paperById(paperId);
  if (!paper) return;
  const text = buildAiPrompt(paper);
  let copied = false;
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      copied = true;
    }
  } catch (error) {
    copied = false;
  }
  if (!copied) {
    try {
      const helper = document.createElement("textarea");
      helper.value = text;
      helper.style.position = "fixed";
      helper.style.opacity = "0";
      document.body.appendChild(helper);
      helper.select();
      copied = document.execCommand("copy");
      helper.remove();
    } catch (error) {
      copied = false;
    }
  }
  showToast(copied ? "已复制解读提示词" : "复制失败", !copied);
}

function buildFavoritesMarkdown() {
  const favorites = state.data.favorites || [];
  const labels = state.data.feedback.ratingsLabels || {};
  const lines = [
    "# 论文收藏夹 · 待精读",
    "",
    `导出时间：${new Date().toLocaleString("zh-CN", { hour12: false })}`,
    "",
  ];
  favorites.forEach((favorite, index) => {
    const paper = paperById(favorite.paperId);
    if (!paper) return;
    const rating = state.data.feedback.ratings[paper.id];
    lines.push(`## ${index + 1}. ${paper.title}`, "");
    lines.push(`- 期刊：${paper.journal}｜在线发表：${paper.published}`);
    lines.push(`- DOI：[${paper.doi}](https://doi.org/${paper.doi})`);
    lines.push(`- 评分：${rating ? `${labels[String(rating)] || ""}（${rating} 档）` : "未评"}`);
    if (paper.tags?.length) lines.push(`- 主题：${paper.tags.join("、")}`);
    if (paper.poolOnly) {
      lines.push("", "### 摘要", "", paper.abstract || paper.method);
    } else {
      lines.push("", "### 核心方法", "", paper.method);
      lines.push("", "### 方法学贡献", "", paper.contribution);
      lines.push("", "### 数据与代码", "", paper.dataCode);
    }
    if (paper.links?.length) {
      lines.push("", "### 公开资源", "");
      paper.links.forEach((link) => lines.push(`- [${link.label}](${link.url})`));
    }
    lines.push("", "### 待读笔记 / AI 解读", "", favorite.note?.trim() || "（尚无笔记）");
    if (paper.pdfUrl) lines.push("", `PDF：${paper.pdfUrl}`);
    else if (paper.oaUrl) lines.push("", `开放获取全文：${paper.oaUrl}`);
    lines.push("", "---", "");
  });
  return lines.join("\n");
}

export function exportFavoritesMarkdown() {
  const markdown = buildFavoritesMarkdown();
  if (!markdown) return;
  const blob = new Blob([markdown], { type: "text/markdown;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  const date = new Date().toISOString().slice(0, 10);
  link.href = url;
  link.download = `DailyPaper-favorites-${date}.md`;
  document.body.appendChild(link);
  link.click();
  link.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
  showToast(`已导出 ${state.data.favorites.length} 篇收藏为 Markdown`);
}

function currentUrl() {
  const base = `${location.origin}/${state.date}/`;
  return state.scope === "all" ? `${base}?scope=all` : base;
}

export function replaceUrl() {
  try {
    history.replaceState(null, "", currentUrl());
  } catch (error) {
    // Ignore restricted history environments.
  }
}

export async function setDailyDate(date) {
  state.dailyDate = date;
  await ensureDailyRecommendation();
  rebuildRecommendOrder();
  window.scrollTo({ top: 0, behavior: "instant" });
}

export function setArchiveDate(date) {
  state.date = date;
  state.scope = "day";
  replaceUrl();
  rebuildDailyOrder();
}

export function setArchiveScope(scope) {
  state.scope = scope;
  replaceUrl();
  rebuildDailyOrder();
}

export function setArchiveQuery(query) {
  state.query = query;
  rebuildDailyOrder();
}

export function setArchiveJournal(journal) {
  state.journal = journal;
  rebuildDailyOrder();
}

export function setArchiveSort(sort) {
  state.sort = sort;
  rebuildDailyOrder();
}

export function resetFilters() {
  state.query = "";
  state.journal = "all";
  state.availability = "all";
  state.sort = "interest";
  rebuildDailyOrder();
}

export function showAllHistory() {
  state.scope = "all";
  replaceUrl();
  rebuildDailyOrder();
}

export async function checkForUpdates(manual = false) {
  if (state.updateCheckInFlight) return;
  if (state.saving) {
    if (manual) showToast("正在保存，请稍后再检查更新");
    return;
  }
  state.updateCheckInFlight = true;
  try {
    const fresh = await api("/api/data");
    if (state.saving) return;
    const signature = contentSignature(fresh);
    if (signature === state.dataSignature) {
      if (manual) showToast(`已是最新 · 共 ${fresh.papers.length} 篇论文`);
      return;
    }
    const oldLatest = state.data.meta.latestRun || state.data.runs[0]?.date;
    const wasShowingLatestDay = state.scope === "day" && state.date === oldLatest;
    const oldDailyTop = allDailyRecommendations()[0]?.date || null;
    const oldCount = state.data.papers.length;
    state.data = fresh;
    state.dataSignature = signature;
    if (!fresh.runs.some((run) => run.date === state.date)) {
      state.date = fresh.meta.latestRun || fresh.runs[0]?.date;
    } else if (wasShowingLatestDay && fresh.meta.latestRun && fresh.meta.latestRun !== oldLatest) {
      state.date = fresh.meta.latestRun;
    }
    const newDailyTop = allDailyRecommendations()[0]?.date || null;
    if (newDailyTop && newDailyTop !== oldDailyTop && (!state.dailyDate || state.dailyDate === oldDailyTop)) {
      state.dailyDate = newDailyTop;
    }
    if (state.tab === "recommend") await ensureDailyRecommendation();
    rebuildDailyOrder();
    rebuildRecommendOrder();
    const added = fresh.papers.length - oldCount;
    showToast(added > 0 ? `已载入更新：新增 ${added} 篇论文` : "日报内容已更新");
  } catch (error) {
    if (manual) showToast(`检查更新失败：${error.message}`, true);
  } finally {
    state.updateCheckInFlight = false;
  }
}

export function documentTitle() {
  if (!state.data) return "DailyPaper · 论文日报";
  if (state.tab === "recommend") {
    const record = selectedDailyRecord();
    return record ? `每日推荐 · ${record.date} · 论文日报` : "每日推荐 · 论文日报";
  }
  if (state.tab === "favorites") {
    const count = state.data.favorites?.length || 0;
    return `收藏夹${count ? `（${count}）` : ""} · 论文日报`;
  }
  if (state.tab === "daily") {
    return state.scope === "all" ? "全部历史 · 论文日报" : `${state.date} 日报归档 · 论文日报`;
  }
  if (state.tab === "preferences") return "偏好 · 论文日报";
  return "设置 · 论文日报";
}

export async function switchTab(tab) {
  if (!["recommend", "favorites", "daily", "preferences", "settings"].includes(tab)) return;
  state.tab = tab;
  disarmClear();
  if (tab === "recommend") {
    await ensureDailyRecommendation();
    rebuildRecommendOrder();
  }
  if (tab === "daily") rebuildDailyOrder();
  if (tab === "settings") await refreshAiSettings();
  window.scrollTo({ top: 0, behavior: "instant" });
}

function startPolling() {
  if (pollingStarted) return;
  pollingStarted = true;
  window.setInterval(() => {
    if (!document.hidden) checkForUpdates(false);
  }, 30000);
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) checkForUpdates(false);
  });
  window.addEventListener("focus", () => checkForUpdates(false));
}

export async function init() {
  if (state.ready) return;
  try {
    const data = await api("/api/data");
    state.data = data;
    const params = new URLSearchParams(location.search);
    const pathMatch = location.pathname.match(/^\/(\d{4}-\d{2}-\d{2})\/?$/);
    const requestedDate = pathMatch ? pathMatch[1] : (params.get("date") || null);
    state.date = requestedDate && data.runs.some((run) => run.date === requestedDate)
      ? requestedDate : (data.meta.latestRun || data.runs[0]?.date);
    state.scope = params.get("scope") === "all" ? "all" : "day";
    state.query = params.get("q") || "";
    const requestedTab = params.get("tab");
    state.tab = ["recommend", "favorites", "daily", "preferences", "settings"].includes(requestedTab)
      ? requestedTab : "recommend";
    if (state.tab === "recommend") await ensureDailyRecommendation();
    rebuildDailyOrder();
    rebuildRecommendOrder();
    state.dataSignature = contentSignature(state.data);
    state.ready = true;
    if (state.tab === "settings") await refreshAiSettings();
    startPolling();
  } catch (error) {
    state.fatalError = error?.message || String(error || "未知错误");
  }
}

export function allJournalNames() {
  return allJournals(state.data);
}
