/* 论文日报 · 本地数据库驱动的朴素前端（无外部依赖） */
(function () {
  "use strict";

  const app = document.getElementById("app");
  const RATE_BUTTON_LABELS = { 1: "不感兴趣", 2: "较少关注", 3: "一般", 4: "感兴趣", 5: "很感兴趣" };
  const AVAILABILITY = { verified: "已公开核实", partial: "部分公开", unverified: "未核实" };
  const HTML_ESCAPES = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" };

  const state = {
    data: null,
    date: null,
    scope: "day",
    query: "",
    journal: "all",
    availability: "all",
    sort: "interest",
    showHidden: false,
    tab: "recommend",
    recommendMessage: "",
    expandedAbstracts: new Set(),
    chineseView: new Set(),
    aiSettings: null,
    dailyDate: null,
  };

  let clearArmed = false;
  let clearTimer = null;
  let toastTimer = null;
  let saving = false;
  let updateCheckInFlight = false;
  let dataSignature = "";
  let dailyLoading = false;
  let favoriteBusy = false;
  let pendingTranslationPaperId = null;

  const esc = (value) => String(value ?? "").replace(/[&<>"']/g, (ch) => HTML_ESCAPES[ch]);

  function escapeRegExp(value) {
    return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  }

  function normalize(value) {
    return String(value ?? "").normalize("NFKC").toLowerCase();
  }

  function parseQuery(raw) {
    const tokens = [];
    const pattern = /"([^"]+)"|“([^”]+)”|(\S+)/g;
    let match;
    while ((match = pattern.exec(String(raw || ""))) !== null) {
      const token = (match[1] || match[2] || match[3] || "").trim();
      if (token) tokens.push(token);
    }
    return tokens;
  }

  function highlightText(text, tokens) {
    const source = String(text ?? "");
    const active = [...new Set(tokens.map((token) => token.trim()).filter(Boolean))].sort((a, b) => b.length - a.length);
    if (!active.length) return esc(source);
    const pattern = new RegExp("(" + active.map(escapeRegExp).join("|") + ")", "gi");
    return source.split(pattern).map((part, index) => index % 2 === 1 ? `<mark>${esc(part)}</mark>` : esc(part)).join("");
  }

  function ratingLabel(rating) {
    return state.data?.feedback?.ratingsLabels?.[String(rating)] || "";
  }

  function shortTitleOf(paper) {
    if (paper.shortTitle) return paper.shortTitle;
    return paper.title.length > 32 ? `${paper.title.slice(0, 30)}…` : paper.title;
  }

  function truncateText(text, limit = 680) {
    const value = String(text || "");
    if (value.length <= limit) return value;
    return value.slice(0, limit).replace(/\s+\S*$/, "") + "…";
  }

  function allJournals() {
    const groups = state.data?.journals || {};
    return [...new Set([...(groups.core || []), ...(groups.extended || []), ...(groups.flagship || [])])];
  }

  function paperText(paper) {
    return normalize([
      paper.title,
      paper.journal,
      paper.journalGroup === "core" ? "核心期刊" : "扩展期刊",
      paper.doi,
      `https://doi.org/${paper.doi}`,
      paper.published,
      paper.runDate,
      paper.method,
      paper.contribution,
      paper.dataCode,
      (paper.tags || []).join(" "),
      (paper.links || []).map((link) => `${link.label} ${link.url}`).join(" "),
      AVAILABILITY[paper.availability] || "",
    ].join(" "));
  }

  let searchIndex = new Map();

  function rebuildIndex() {
    searchIndex = new Map(state.data.papers.map((paper) => [paper.id, paperText(paper)]));
  }

  function matchesQuery(paper, tokens) {
    if (!tokens.length) return true;
    const haystack = searchIndex.get(paper.id) || "";
    return tokens.every((token) => haystack.includes(normalize(token)));
  }

  function runForDate(date) {
    return state.data.runs.find((run) => run.date === date) || state.data.runs[0];
  }

  function runPaperCount(date) {
    return state.data.papers.filter((paper) => !paper.poolOnly && paper.runDate === date).length;
  }

  function runRecordCount(run) {
    return (run.checkedJournals || []).reduce((sum, item) => sum + Number(item.records || 0), 0);
  }

  function fmtDateTime(value) {
    return String(value || "").slice(0, 16).replace("T", " ");
  }

  function currentUrl() {
    const base = `${location.origin}/${state.date}/`;
    return state.scope === "all" ? `${base}?scope=all` : base;
  }

  function replaceUrl() {
    try {
      history.replaceState(null, "", currentUrl());
    } catch (error) {
      // file:// 或受限环境无法改写历史时忽略，不影响使用。
    }
  }

  async function api(path, options = {}) {
    const response = await fetch(path, {
      cache: "no-store",
      headers: { "Content-Type": "application/json", ...(options.headers || {}) },
      ...options,
    });
    let payload = null;
    try {
      payload = await response.json();
    } catch (error) {
      throw new Error("本地服务返回了无法识别的内容");
    }
    if (!response.ok) throw new Error(payload?.error || `请求失败（HTTP ${response.status}）`);
    return payload;
  }

  function showToast(message, isError = false) {
    const toast = document.getElementById("toast");
    if (!toast) return;
    toast.textContent = message;
    toast.classList.toggle("is-error", isError);
    toast.classList.add("is-visible");
    window.clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => toast.classList.remove("is-visible"), 2600);
  }

  function renderFatal(error) {
    app.innerHTML = `
      <main class="page-width">
        <div id="app-state" role="alert">
          <strong>无法连接本地论文日报服务。</strong><br>
          ${esc(error?.message || error || "未知错误")}<br>
          请确认本地服务正在运行：双击项目根目录的 start.cmd，或在浏览器打开 <code>http://127.0.0.1:8765/</code>。
          ${location.protocol === "file:" ? "<br>当前是直接打开 HTML 文件；偏好需要写入本地 SQLite 数据库，请通过本地服务地址访问。" : ""}
          <br><button type="button" class="text-btn" id="retry-button">重新加载</button>
        </div>
      </main>`;
    document.getElementById("retry-button")?.addEventListener("click", () => window.location.reload());
  }

  function renderShell() {
    app.innerHTML = `
      <div class="sticky-bar" id="sticky-bar">
        <div class="page-width sticky-bar-inner">
          <nav class="view-tabs" aria-label="主要视图">
            <button type="button" class="view-tab" data-tab="recommend">每日推荐</button>
            <button type="button" class="view-tab" data-tab="favorites">收藏夹<span class="tab-count" id="favorites-count"></span></button>
            <button type="button" class="view-tab" data-tab="daily">日报归档</button>
            <button type="button" class="view-tab" data-tab="preferences">偏好</button>
            <button type="button" class="view-tab" data-tab="settings">设置</button>
          </nav>
        </div>
      </div>
      <main class="page-width">
        <section class="tab-view" id="recommend-view" aria-label="每日推荐">
          <div class="view-head">
            <div>
              <h2 class="section-title" id="recommend-title">每日推荐</h2>
              <p class="recommend-meta" id="recommend-meta"></p>
              <div class="view-tools">
                <label class="sr-only" for="daily-date-select">选择推荐日期</label>
                <select id="daily-date-select" class="control-select" aria-label="选择推荐日期"></select>
              </div>
            </div>
          </div>
          <div class="recommend-groups" id="recommend-list" aria-live="polite"></div>
          <div class="empty-state" id="recommend-empty" hidden></div>
        </section>

        <section class="tab-view" id="favorites-view" aria-label="收藏夹" hidden>
          <div class="view-head">
            <div>
              <h2 class="section-title">收藏夹</h2>
              <p class="recommend-meta" id="favorites-meta"></p>
            </div>
            <button type="button" class="text-btn" id="export-favorites-button">导出 Markdown</button>
          </div>
          <section class="paper-list" id="favorites-list" aria-live="polite"></section>
          <div class="empty-state" id="favorites-empty" hidden></div>
        </section>

        <section class="tab-view" id="daily-view" aria-label="日报归档" hidden>
          <section class="controls" aria-label="检索与筛选">
            <div class="control-row">
              <div class="search-wrap">
                <label class="sr-only" for="search-input">搜索论文</label>
                <input id="search-input" type="search" autocomplete="off" spellcheck="false"
                  placeholder="搜索标题、期刊、方法、贡献、标签或 DOI" aria-controls="paper-list">
              </div>
              <label class="sr-only" for="run-select">选择日报日期</label>
              <select id="run-select" class="control-select" aria-label="选择日报日期"></select>
              <label class="sr-only" for="scope-select">显示范围</label>
              <select id="scope-select" class="control-select" aria-label="显示范围">
                <option value="day">本期日报</option>
                <option value="all">全部历史</option>
              </select>
              <label class="sr-only" for="journal-select">筛选期刊</label>
              <select id="journal-select" class="control-select" aria-label="筛选期刊"></select>
              <label class="sr-only" for="sort-select">排序</label>
              <select id="sort-select" class="control-select" aria-label="排序">
                <option value="interest">兴趣程度（高→低）</option>
                <option value="curated">收录顺序</option>
                <option value="published">在线日期（新→旧）</option>
                <option value="journal">期刊名称（A→Z）</option>
              </select>
            </div>
          </section>

          <div class="summary-row">
            <p id="result-line" aria-live="polite"></p>
            <p id="run-line"></p>
          </div>

          <section class="paper-list" id="paper-list" aria-live="polite"></section>
        </section>

        <section class="tab-view" id="preferences-view" aria-label="偏好" hidden>
          <div class="preferences-panel" id="preferences-panel"></div>
        </section>

        <section class="tab-view" id="settings-view" aria-label="设置" hidden>
          <form id="ai-settings-form" class="settings-panel">
            <h2 class="section-title">设置</h2>
            <p class="settings-status" id="ai-settings-status"></p>
            <label for="ai-api-key-input">OpenCode Go API Key</label>
            <input id="ai-api-key-input" type="password" autocomplete="off" spellcheck="false" placeholder="输入 API Key">
            <div class="settings-actions">
              <button type="submit" class="primary-btn">保存</button>
              <button type="button" class="text-btn" id="ai-clear-key">清除 Key</button>
              <span class="settings-spacer"></span>
              <button type="button" class="text-btn" id="refresh-button">检查更新</button>
            </div>
          </form>
        </section>
      </main>
      <div class="toast" id="toast" role="status" aria-live="polite"></div>`;
  }

  function currentBasePapers() {
    const daily = state.data.papers.filter((paper) => !paper.poolOnly);
    if (state.scope === "all") return daily;
    return daily.filter((paper) => paper.runDate === state.date);
  }

  function paperById(paperId) {
    return state.data.papers.find((paper) => paper.id === paperId) || null;
  }

  function favoriteRecord(paperId) {
    return (state.data.favorites || []).find((item) => item.paperId === paperId) || null;
  }

  function allDailyRecommendations() {
    return Array.isArray(state.data.dailyRecommendations) ? state.data.dailyRecommendations : [];
  }

  function selectedDailyRecord() {
    const records = allDailyRecommendations();
    if (!records.length) return null;
    if (state.dailyDate) {
      const requested = records.find((record) => record.date === state.dailyDate);
      if (requested) return requested;
    }
    return records[0];
  }

  function isDailyRecordComplete(record) {
    return Boolean(
      record
      && Array.isArray(record.recommendedIds)
      && record.recommendedIds.every((paperId) => state.data.feedback.ratings[paperId] !== undefined)
    );
  }

  function favoritePapers() {
    return (state.data.favorites || []).map((item) => paperById(item.paperId)).filter(Boolean);
  }

  function hiddenCountIn(scopePapers) {
    const ratings = state.data.feedback.ratings;
    return scopePapers.filter((paper) => ratings[paper.id] === 1).length;
  }

  function eligibleScopePapers(scopePapers) {
    if (state.showHidden) return scopePapers;
    const ratings = state.data.feedback.ratings;
    return scopePapers.filter((paper) => ratings[paper.id] !== 1);
  }

  function renderControls(basePapers) {
    const { runs, papers } = state.data;
    const runSelect = document.getElementById("run-select");
    const scopeSelect = document.getElementById("scope-select");
    const journalSelect = document.getElementById("journal-select");
    const sortSelect = document.getElementById("sort-select");
    const searchInput = document.getElementById("search-input");

    if (!runs.some((run) => run.date === state.date)) state.date = state.data.meta.latestRun || runs[0]?.date;
    runSelect.innerHTML = runs.map((run) => `<option value="${esc(run.date)}">${esc(run.date)} · ${esc(run.label)}</option>`).join("");
    runSelect.value = state.date;
    runSelect.disabled = state.scope === "all";
    scopeSelect.value = state.scope;
    sortSelect.value = state.sort;
    if (document.activeElement !== searchInput) searchInput.value = state.query;

    const counts = new Map();
    for (const paper of basePapers) counts.set(paper.journal, (counts.get(paper.journal) || 0) + 1);
    const ordered = allJournals().filter((name) => counts.has(name)).concat([...counts.keys()].filter((name) => !allJournals().includes(name)).sort());
    if (state.journal !== "all" && !counts.has(state.journal)) state.journal = "all";
    journalSelect.innerHTML = `<option value="all">全部期刊（${basePapers.length}）</option>` + ordered.map((name) => `<option value="${esc(name)}">${esc(name)}（${counts.get(name)}）</option>`).join("");
    journalSelect.value = state.journal;

    // 未使用的 papers 引用保留给调试时检查数据量，不影响界面。
    void papers;
  }

  function renderSummary(basePapers, filtered, tokens) {
    const resultLine = document.getElementById("result-line");
    let html = `显示 <strong>${filtered.length}</strong> / ${basePapers.length} 篇`;
    if (tokens.length) html += ` · 关键词：${tokens.map((token) => `“${esc(token)}”`).join(" + ")}`;
    if (state.sort === "interest") html += " · 按兴趣程度排序";
    resultLine.innerHTML = html;

    const runLine = document.getElementById("run-line");
    if (state.scope === "all") {
      runLine.textContent = `全部历史 · ${state.data.runs.length} 期 · ${state.data.papers.length} 篇`;
    } else {
      const run = runForDate(state.date);
      runLine.textContent = `${state.date} ${run?.label || ""} · 核查 ${run?.checkedJournals?.length || 0} 本期刊 / ${runRecordCount(run)} 条记录`;
    }
  }

  function renderRunNote() {
    const run = runForDate(state.date);
    if (!run) return;
    document.getElementById("run-note-summary").textContent = `${run.date} ${run.label} · 检索说明`;
    const checked = run.checkedJournals || [];
    const core = checked.filter((item) => item.group === "core").length;
    const extended = checked.length - core;
    document.getElementById("run-note-body").innerHTML = `
      <p>${esc(run.summary)}</p>
      <p>${esc(run.conclusion)}</p>
      <p>检索窗口 ${esc(run.window.start)} 至 ${esc(run.window.end)}（${esc(run.window.label)}）；运行时间 ${esc(fmtDateTime(run.runAt))}；核查 ${checked.length} 本期刊（核心 ${core} / 扩展 ${extended}），共 ${runRecordCount(run)} 条记录。</p>
      <p>核查范围：${esc(checked.map((item) => item.name).join("、"))}</p>
      <p>${esc(run.sourcesNote || "")}</p>`;
  }

  function renderPreferencesView() {
    const rec = state.data.recommendation;
    const container = document.getElementById("preferences-panel");
    if (!container) return;
    const stats = rec.stats;
    let html = `<h2 class="section-title">偏好</h2>`;
    if (!stats.rated) {
      html += `<p class="pref-line">尚未评分</p>`;
      container.innerHTML = html;
      return;
    }
    html += `<p class="pref-line">已评 ${stats.rated} 篇</p>`;
    html += `<p class="pref-line">正向 ${stats.positive} · 负向 ${stats.negative}${stats.neutral ? ` · 中性 ${stats.neutral}` : ""}</p>`;
    if (rec.positiveTags.length) html += `<p class="pref-line">偏好：<span class="pos-text">${esc(rec.positiveTags.slice(0, 4).join("、"))}</span></p>`;
    if (rec.negativeTags.length) html += `<p class="pref-line">减少：<span class="neg-text">${esc(rec.negativeTags.slice(0, 3).join("、"))}</span></p>`;
    const hiddenCount = hiddenCountIn(state.data.papers);
    if (hiddenCount) {
      html += `<p class="pref-line">已隐藏 ${hiddenCount} 篇 <button type="button" id="toggle-hidden">${state.showHidden ? "收起" : "显示"}</button></p>`;
    }
    html += `<p class="pref-actions"><button type="button" id="clear-ratings" class="${clearArmed ? "is-armed" : ""}">${clearArmed ? "再次点击确认清空" : "清空评分"}</button></p>`;
    container.innerHTML = html;
  }

  function renderSettingsView() {
    const status = document.getElementById("ai-settings-status");
    const clear = document.getElementById("ai-clear-key");
    if (!status || !clear) return;
    const settings = state.aiSettings;
    if (state.data.aiConfigured) {
      const hint = settings?.apiKeyHint ? `（${settings.apiKeyHint}）` : "";
      status.textContent = `已配置${hint} · ${settings?.model || "deepseek-v4.1-flash"}`;
      clear.hidden = false;
    } else {
      status.textContent = "未配置";
      clear.hidden = true;
    }
  }

  function compareCurated(a, b) {
    return b.runDate.localeCompare(a.runDate) || a._order - b._order;
  }

  function interestTier(paper) {
    const rating = Number(state.data.feedback.ratings[paper.id] || 0);
    if (rating >= 1 && rating <= 5) return rating;
    // 未评分论文排在“感兴趣”之后、“一般”之前，内部按偏好匹配度排序。
    return 3.5;
  }

  function compareInterest(a, b) {
    const tierA = interestTier(a);
    const tierB = interestTier(b);
    if (tierA !== tierB) return tierB - tierA;
    if (tierA === 3.5 && state.data.recommendation.hasSignal) {
      const scoreA = state.data.recommendation.scores[a.id]?.score || 0;
      const scoreB = state.data.recommendation.scores[b.id]?.score || 0;
      const diff = scoreB - scoreA;
      if (Math.abs(diff) > 1e-12) return diff;
    }
    return compareCurated(a, b);
  }

  function sortByInterest(scopePapers) {
    const hasSignal = state.data.recommendation.hasSignal;
    return scopePapers
      .map((paper, index) => ({ ...paper, _order: index }))
      .sort((a, b) => {
        const tierA = interestTier(a);
        const tierB = interestTier(b);
        if (tierA !== tierB) return tierB - tierA;
        if (tierA === 3.5 && hasSignal) {
          const scoreA = state.data.recommendation.scores[a.id]?.score || 0;
          const scoreB = state.data.recommendation.scores[b.id]?.score || 0;
          const diff = scoreB - scoreA;
          if (Math.abs(diff) > 1e-12) return diff;
        }
        return a._order - b._order;
      });
  }

  function sortedAndFiltered(basePapers, tokens) {
    const rec = state.data.recommendation;
    const list = basePapers
      .map((paper, index) => ({ ...paper, _order: index }))
      .filter((paper) => matchesQuery(paper, tokens))
      .filter((paper) => state.journal === "all" || paper.journal === state.journal)
      .filter((paper) => state.availability === "all" || paper.availability === state.availability);

    if (state.sort === "interest") {
      return list.sort(compareInterest);
    }
    if (state.sort === "curated") return list.sort(compareCurated);
    if (state.sort === "published") return list.sort((a, b) => b.published.localeCompare(a.published) || a._order - b._order);
    return list.sort((a, b) => a.journal.localeCompare(b.journal, "en") || compareCurated(a, b));
  }

  function renderFit(paper, currentRating, tokens) {
    const rec = state.data.recommendation;
    const info = rec.scores[paper.id];
    if (!rec.hasSignal || currentRating || !info || !info.signal || info.tone === "neutral") return "";
    let reason = "";
    const nameOf = (id) => {
      const target = state.data.papers.find((item) => item.id === id);
      return target ? shortTitleOf(target) : "已评论文";
    };
    if (info.tone === "positive" && info.topPositive) {
      const source = info.topPositive;
      reason = `因为你将《${nameOf(source.paperId)}》评为“${ratingLabel(source.rating)}”（${source.rating} 档）`;
    } else if (info.tone === "negative" && info.topNegative) {
      const source = info.topNegative;
      reason = `因为你将《${nameOf(source.paperId)}》评为“${ratingLabel(source.rating)}”（${source.rating} 档），相似主题被下调`;
    } else {
      return "";
    }
    return `<p class="entry-fit is-${esc(info.tone)}"><span class="fit-score">偏好匹配 ${info.match}%</span><span class="fit-reason">${esc(reason)}</span></p>`;
  }

  function renderEntry(paper, tokens, ratings, options = {}) {
    const currentRating = ratings[paper.id] || null;
    const favorite = favoriteRecord(paper.id);
    const doiUrl = `https://doi.org/${paper.doi}`;
    const tags = (paper.tags || []).slice(0, 4);
    const links = (paper.links || []).map((link) => `<a href="${esc(link.url)}" target="_blank" rel="noopener noreferrer">${highlightText(link.label, tokens)}</a>`).join("");
    const ratingsHtml = [1, 2, 3, 4, 5].map((level) => `
      <button type="button" class="rate-btn rate-${level}" data-paper-id="${esc(paper.id)}" data-rating="${level}"
        aria-pressed="${currentRating === level}"
        aria-label="将《${esc(shortTitleOf(paper))}》的兴趣评为 ${level} 档：${esc(ratingLabel(level))}"
        title="${level} 档 · ${esc(ratingLabel(level))}${currentRating === level ? "（再次点击取消）" : ""}">${RATE_BUTTON_LABELS[level]}</button>`).join("");
    const originalAbstract = paper.abstract || paper.method || "";
    const showChinese = state.chineseView.has(paper.id) && Boolean(paper.abstractZh);
    const shownAbstract = showChinese ? paper.abstractZh : originalAbstract;
    const expandedAbstract = state.expandedAbstracts.has(paper.id);
    const longAbstract = originalAbstract.length > 360 || (paper.abstractZh || "").length > 360;
    const contentRows = paper.poolOnly
      ? `<div class="entry-line entry-abstract">
          <span class="entry-label is-method">摘要</span>
          <div class="entry-text">
            <span class="abstract-text${expandedAbstract ? " is-expanded" : ""}">${highlightText(shownAbstract, tokens)}</span>
            <div class="abstract-actions">
              ${longAbstract ? `<button type="button" class="text-btn" data-action="toggle-abstract" data-paper-id="${esc(paper.id)}" aria-expanded="${expandedAbstract}">${expandedAbstract ? "收起" : "显示全部"}</button>` : ""}
              <button type="button" class="text-btn" data-action="toggle-language" data-paper-id="${esc(paper.id)}">${showChinese ? "英文原文" : "中文"}</button>
            </div>
          </div>
        </div>`
      : `<p class="entry-line"><span class="entry-label is-method">方法</span><span class="entry-text">${highlightText(paper.method, tokens)}</span></p>
        <p class="entry-line"><span class="entry-label is-contribution">贡献</span><span class="entry-text">${highlightText(paper.contribution, tokens)}</span></p>`;
    const favoriteButton = `<button type="button" class="fav-btn${favorite ? " is-favorite" : ""}" data-favorite-id="${esc(paper.id)}"
      aria-pressed="${Boolean(favorite)}" title="${favorite ? "移出收藏夹" : "收藏"}">${favorite ? "★ 已收藏" : "☆ 收藏"}</button>`;
    return `
      <article class="paper-entry" data-paper-id="${esc(paper.id)}">
        <div class="entry-meta">
          <span class="entry-journal">${highlightText(paper.journal, tokens)}</span>
          <span class="entry-sep" aria-hidden="true">·</span>
          <span>在线发表 ${esc(paper.published)}</span>
        </div>
        <h2 class="entry-title"><a href="${esc(doiUrl)}" target="_blank" rel="noopener noreferrer">${highlightText(paper.title, tokens)}</a></h2>
        ${renderFit(paper, currentRating, tokens)}
        ${contentRows}
        <div class="entry-foot">
          <div class="entry-resources">
            ${links}
            <span class="doi-link">DOI：<a href="${esc(doiUrl)}" target="_blank" rel="noopener noreferrer">${highlightText(paper.doi, tokens)}</a></span>
          </div>
          ${tags.length ? `<div class="entry-tags">主题：<span>${tags.map((tag) => highlightText(tag, tokens)).join("、")}</span></div>` : ""}
        </div>
        <div class="entry-rate" role="group" aria-label="对《${esc(shortTitleOf(paper))}》的兴趣程度">
          ${ratingsHtml}
          ${favoriteButton}
        </div>
        ${options.favoriteTools ? renderFavoriteTools(paper, favorite) : ""}
      </article>`;
  }

  function renderFavoriteTools(paper, favorite) {
    if (!favorite) return "";
    let pdfAction = `<button type="button" class="text-btn" data-action="lookup-pdf" data-paper-id="${esc(paper.id)}">查找开放获取 PDF</button>`;
    if (paper.pdfUrl) {
      pdfAction = `<a class="pdf-link" href="${esc(paper.pdfUrl)}" target="_blank" rel="noopener noreferrer">打开 PDF ↗</a>`;
    } else if (paper.oaUrl) {
      pdfAction = `<a class="pdf-link" href="${esc(paper.oaUrl)}" target="_blank" rel="noopener noreferrer">开放获取全文 ↗</a>`;
    } else if (paper.pdfCheckedAt) {
      pdfAction = `<span class="pdf-missing">未找到开放获取 PDF</span>`;
    }
    const noteId = `favorite-note-${paper.id.replace(/[^a-zA-Z0-9_-]/g, "")}`;
    return `<div class="favorite-tools">
      <div class="favorite-tool-row">
        ${pdfAction}
        <button type="button" class="text-btn" data-action="copy-ai-prompt" data-paper-id="${esc(paper.id)}">复制解读提示词</button>
      </div>
      <label class="fav-note-label" for="${noteId}">笔记</label>
      <textarea id="${noteId}" class="favorite-note" data-note-for="${esc(paper.id)}" rows="3" placeholder="记下要精读的问题，或把 PDF 交给 AI 后得到的解读粘贴在这里…">${esc(favorite.note || "")}</textarea>
      <div class="favorite-note-actions">
        <button type="button" class="text-btn" data-action="save-note" data-paper-id="${esc(paper.id)}">保存笔记</button>
      </div>
    </div>`;
  }

  function renderTabs() {
    const count = (state.data.favorites || []).length;
    const countEl = document.getElementById("favorites-count");
    if (countEl) countEl.textContent = count ? ` ${count}` : "";
    document.querySelectorAll(".view-tab").forEach((button) => {
      const active = button.dataset.tab === state.tab;
      button.classList.toggle("is-active", active);
      button.setAttribute("aria-current", active ? "page" : "false");
    });
    document.getElementById("recommend-view").hidden = state.tab !== "recommend";
    document.getElementById("favorites-view").hidden = state.tab !== "favorites";
    document.getElementById("daily-view").hidden = state.tab !== "daily";
    document.getElementById("preferences-view").hidden = state.tab !== "preferences";
    document.getElementById("settings-view").hidden = state.tab !== "settings";
  }

  function renderRecommendationView() {
    const records = allDailyRecommendations();
    const record = selectedDailyRecord();
    const title = document.getElementById("recommend-title");
    const meta = document.getElementById("recommend-meta");
    const dateSelect = document.getElementById("daily-date-select");
    const list = document.getElementById("recommend-list");
    const empty = document.getElementById("recommend-empty");
    const ratings = state.data.feedback.ratings;
    if (dateSelect) {
      dateSelect.innerHTML = records.map((item) => `<option value="${esc(item.date)}">${esc(item.date)} · ${item.poolCount} 篇</option>`).join("");
      dateSelect.value = record ? record.date : "";
      dateSelect.disabled = records.length <= 1;
    }
    if (!record) {
      title.textContent = "每日推荐";
      meta.textContent = `论文池 ${state.data.papers.length} 篇`;
      list.hidden = true;
      list.innerHTML = "";
      empty.hidden = false;
      empty.innerHTML = `<p class="empty-title">${esc(state.recommendMessage || "暂时没有可推荐的论文。")}</p>`;
      return;
    }
    state.dailyDate = record.date;
    title.textContent = `每日推荐 · ${record.date}`;
    if (!Array.isArray(record.recommendedIds)) {
      meta.textContent = `当日收集 ${record.poolCount} 篇`;
      list.innerHTML = "";
      list.hidden = true;
      empty.hidden = false;
      empty.innerHTML = `<p class="empty-title">${esc(state.recommendMessage || "正在准备这一天的每日推荐…")}</p>`;
      return;
    }
    const recommended = record.recommendedIds.map((paperId) => paperById(paperId)).filter(Boolean);
    const complete = isDailyRecordComplete(record);
    if (!complete) {
      const shown = state.showHidden ? recommended : recommended.filter((paper) => ratings[paper.id] !== 1);
      meta.textContent = `今日推荐 ${shown.length} 篇 · 当日收集 ${record.poolCount} 篇`;
      list.hidden = shown.length === 0;
      empty.hidden = shown.length !== 0;
      if (!shown.length) {
        list.innerHTML = "";
        const hiddenCount = hiddenCountIn(recommended);
        empty.innerHTML = `<p class="empty-title">今日推荐的论文当前都已隐藏。</p>
          ${hiddenCount ? `<button type="button" class="text-btn" data-action="show-hidden">显示已隐藏的 ${hiddenCount} 篇</button>` : ""}`;
        return;
      }
      list.innerHTML = `<section class="paper-list">${shown.map((paper) => renderEntry(paper, [], ratings)).join("")}</section>`;
      return;
    }
    const recommendedShown = sortByInterest(
      state.showHidden ? recommended : recommended.filter((paper) => ratings[paper.id] !== 1)
    );
    const recommendedSet = new Set(record.recommendedIds);
    const others = sortByInterest(state.data.papers.filter((paper) => (
      !recommendedSet.has(paper.id)
      && (state.showHidden || ratings[paper.id] !== 1)
    )));
    const sections = [];
    if (recommendedShown.length) {
      sections.push(`<section class="recommend-group">
        <h3 class="rec-group-title">今日推荐</h3>
        <section class="paper-list">${recommendedShown.map((paper) => renderEntry(paper, [], ratings)).join("")}</section>
      </section>`);
    }
    if (others.length) {
      sections.push(`<section class="recommend-group">
        <h3 class="rec-group-title">其他论文 · 按感兴趣程度</h3>
        <section class="paper-list">${others.map((paper) => renderEntry(paper, [], ratings)).join("")}</section>
      </section>`);
    }
    meta.textContent = `当日收集 ${record.poolCount} 篇 · 今日推荐 ${recommendedShown.length} 篇 · 其他 ${others.length} 篇`;
    list.hidden = sections.length === 0;
    empty.hidden = sections.length !== 0;
    if (!sections.length) {
      list.innerHTML = "";
      const hiddenCount = hiddenCountIn(state.data.papers);
      empty.innerHTML = `<p class="empty-title">论文池中的论文当前都已隐藏。</p>
        ${hiddenCount ? `<button type="button" class="text-btn" data-action="show-hidden">显示已隐藏的 ${hiddenCount} 篇</button>` : ""}`;
      return;
    }
    list.innerHTML = sections.join("");
  }

  function renderFavoritesView() {
    const favorites = state.data.favorites || [];
    const meta = document.getElementById("favorites-meta");
    const exportButton = document.getElementById("export-favorites-button");
    const list = document.getElementById("favorites-list");
    const empty = document.getElementById("favorites-empty");
    const ratings = state.data.feedback.ratings;
    const all = favoritePapers();
    const eligible = state.showHidden ? all : all.filter((paper) => ratings[paper.id] !== 1);
    meta.textContent = favorites.length ? `已收藏 ${favorites.length} 篇` : "还没有收藏论文";
    exportButton.hidden = favorites.length === 0;
    list.hidden = eligible.length === 0;
    empty.hidden = eligible.length !== 0;
    if (!all.length) {
      list.innerHTML = "";
      empty.innerHTML = `<p class="empty-title">收藏夹还是空的。</p>
        <p>点“☆ 收藏”加入。</p>`;
      return;
    }
    if (!eligible.length) {
      list.innerHTML = "";
      empty.innerHTML = `<p class="empty-title">收藏的论文当前都被隐藏。</p>
        <button type="button" class="text-btn" data-action="show-hidden">显示已隐藏的 ${hiddenCountIn(all)} 篇</button>`;
      return;
    }
    list.innerHTML = eligible.map((paper) => renderEntry(paper, [], ratings, { favoriteTools: true })).join("");
  }

  function renderEmpty(scopePapers, eligiblePapers, filteredCount) {
    const hiddenCount = hiddenCountIn(scopePapers);
    if (!scopePapers.length) {
      return `<div class="empty-state">
        <p class="empty-title">本期没有新增论文。</p>
        <button type="button" class="text-btn" data-action="all-history">查看全部历史</button>
      </div>`;
    }
    if (!eligiblePapers.length && hiddenCount) {
      return `<div class="empty-state">
        <p class="empty-title">${state.scope === "all" ? "当前历史范围内的论文都已隐藏。" : "本期的论文都已隐藏。"}</p>
        <button type="button" class="text-btn" data-action="show-hidden">显示已隐藏的 ${hiddenCount} 篇</button>
      </div>`;
    }
    return `<div class="empty-state">
      <p class="empty-title">没有匹配的论文。</p>
      <button type="button" class="text-btn" data-action="reset-filters">重置搜索与筛选</button>
    </div>`;
  }

  function renderList() {
    const tokens = parseQuery(state.query);
    const scopePapers = currentBasePapers();
    const eligible = eligibleScopePapers(scopePapers);
    const filtered = sortedAndFiltered(eligible, tokens);
    const ratings = state.data.feedback.ratings;
    const list = document.getElementById("paper-list");
    list.innerHTML = filtered.length
      ? filtered.map((paper) => renderEntry(paper, tokens, ratings)).join("")
      : renderEmpty(scopePapers, eligible, filtered.length);
    renderSummary(eligible, filtered, tokens);
  }

  function disarmClear() {
    clearArmed = false;
    if (clearTimer) {
      window.clearTimeout(clearTimer);
      clearTimer = null;
    }
  }

  function renderAll() {
    disarmClear();
    rebuildIndex();
    dataSignature = contentSignature(state.data);
    renderTabs();
    renderPreferencesView();
    renderSettingsView();
    if (state.tab === "recommend") {
      renderRecommendationView();
    } else if (state.tab === "favorites") {
      renderFavoritesView();
    } else if (state.tab === "daily") {
      const scopePapers = currentBasePapers();
      const eligible = eligibleScopePapers(scopePapers);
      renderControls(eligible);
      renderList();
    }
    updateDocumentTitle();
  }

  function updateDocumentTitle() {
    if (state.tab === "recommend") {
      const record = selectedDailyRecord();
      document.title = record ? `每日推荐 · ${record.date} · 论文日报` : "每日推荐 · 论文日报";
    }
    else if (state.tab === "favorites") document.title = `收藏夹${(state.data.favorites || []).length ? `（${state.data.favorites.length}）` : ""} · 论文日报`;
    else if (state.tab === "daily") document.title = state.scope === "all"
      ? "全部历史 · 论文日报" : `${state.date} 日报归档 · 论文日报`;
    else if (state.tab === "preferences") document.title = "偏好 · 论文日报";
    else document.title = "设置 · 论文日报";
  }

  function updateUrl() {
    replaceUrl();
  }

  function updateDailySummaryAfterRating() {
    const domCount = document.querySelectorAll("#paper-list .paper-entry").length;
    if (domCount === 0) {
      renderList();
      return;
    }
    const base = currentBasePapers();
    renderSummary(eligibleScopePapers(base), new Array(domCount), parseQuery(state.query));
  }

  function updateEntryRatingDom(entry, paperId, nextRating, tokens = []) {
    const paper = state.data.papers.find((item) => item.id === paperId);
    if (!paper) return;
    entry.querySelectorAll(".rate-btn").forEach((button) => {
      const level = Number(button.dataset.rating);
      const pressed = level === nextRating;
      button.setAttribute("aria-pressed", String(pressed));
      button.title = `${level} 档 · ${ratingLabel(level)}${pressed ? "（再次点击取消）" : ""}`;
    });
    const existingFit = entry.querySelector(".entry-fit");
    if (nextRating) {
      if (existingFit) existingFit.remove();
    } else {
      const fitHtml = renderFit(paper, null, tokens);
      if (existingFit) {
        if (fitHtml) existingFit.outerHTML = fitHtml;
        else existingFit.remove();
      } else if (fitHtml) {
        entry.querySelector(".entry-title")?.insertAdjacentHTML("afterend", fitHtml);
      }
    }
  }

  // 日报归档中评分后只更新这张卡片的控件，不重排列表、不重建 DOM，避免阅读位置跳动。
  function updateDailyEntryInPlace(paperId, nextRating) {
    const entry = document.querySelector(`#paper-list .paper-entry[data-paper-id="${CSS.escape(paperId)}"]`);
    if (!entry) return;
    if (nextRating === 1) {
      entry.remove();
      updateDailySummaryAfterRating();
      return;
    }
    updateEntryRatingDom(entry, paperId, nextRating, parseQuery(state.query));
    updateDailySummaryAfterRating();
  }

  function updateRecommendEntryInPlace(paperId, nextRating, removeIfHidden) {
    const entry = document.querySelector(`#recommend-list .paper-entry[data-paper-id="${CSS.escape(paperId)}"]`);
    if (!entry) return;
    if (nextRating === 1 && removeIfHidden) {
      entry.remove();
      renderRecommendationView();
    } else {
      updateEntryRatingDom(entry, paperId, nextRating, []);
    }
    renderPreferencesView();
    renderTabs();
  }

  async function submitRating(paperId, clickedRating, anchorTop) {
    if (saving) return;
    saving = true;
    const current = state.data.feedback.ratings[paperId] || null;
    const nextRating = current === clickedRating ? null : clickedRating;
    const beforeDaily = state.tab === "recommend" ? selectedDailyRecord() : null;
    const wasDailyComplete = state.tab === "recommend" && isDailyRecordComplete(beforeDaily);
    try {
      const updated = await api("/api/feedback", {
        method: "POST",
        body: JSON.stringify({ paperId, rating: nextRating }),
      });
      state.data = updated;
      if (nextRating === 1) state.showHidden = false;
      state.lastRatedValue = clickedRating;
      if (state.tab === "daily") {
        rebuildIndex();
        dataSignature = contentSignature(state.data);
        updateDailyEntryInPlace(paperId, nextRating);
        renderPreferencesView();
        renderTabs();
      } else if (state.tab === "recommend") {
        const nowDailyComplete = isDailyRecordComplete(selectedDailyRecord());
        if (wasDailyComplete && nowDailyComplete) {
          rebuildIndex();
          dataSignature = contentSignature(state.data);
          updateRecommendEntryInPlace(paperId, nextRating, true);
        } else {
          renderAll();
          restorePaperAnchor(paperId, anchorTop);
        }
      } else {
        renderAll();
        restorePaperAnchor(paperId, anchorTop);
      }
      if (nextRating === null) showToast("已取消评分");
      else if (nextRating === 1) showToast("已隐藏");
      else showToast("已保存");
    } catch (error) {
      showToast(`保存失败：${error.message}`, true);
    } finally {
      saving = false;
    }
  }

  async function clearAllRatings() {
    if (saving) return;
    if (!clearArmed) {
      clearArmed = true;
      const button = document.getElementById("clear-ratings");
      if (button) {
        button.classList.add("is-armed");
        button.textContent = "再次点击确认清空";
      }
      clearTimer = window.setTimeout(() => {
        clearArmed = false;
        const currentButton = document.getElementById("clear-ratings");
        if (currentButton) {
          currentButton.classList.remove("is-armed");
          currentButton.textContent = "清空评分";
        }
      }, 3000);
      return;
    }
    disarmClear();
    saving = true;
    try {
      const updated = await api("/api/feedback/reset", { method: "POST", body: "{}" });
      state.data = updated;
      state.showHidden = false;
      renderAll();
      showToast("已清空评分");
    } catch (error) {
      renderPreferencesView();
      showToast(`清空失败：${error.message}`, true);
    } finally {
      saving = false;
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

  async function ensureDailyRecommendation() {
    const record = selectedDailyRecord();
    if (!record || Array.isArray(record.recommendedIds) || dailyLoading) return false;
    dailyLoading = true;
    try {
      const result = await api("/api/daily-recommendations/ensure", {
        method: "POST",
        body: JSON.stringify({ date: record.date }),
      });
      state.data = result;
      state.recommendMessage = "";
      return true;
    } catch (error) {
      state.recommendMessage = `生成每日推荐失败：${error.message}`;
      return false;
    } finally {
      dailyLoading = false;
    }
  }

  async function toggleFavorite(paperId, favorite) {
    if (favoriteBusy) return;
    favoriteBusy = true;
    const anchorTop = paperAnchorTop(paperId);
    try {
      const updated = await api("/api/favorites", {
        method: "POST",
        body: JSON.stringify({ paperId, favorite }),
      });
      state.data = updated;
      renderAll();
      restorePaperAnchor(paperId, anchorTop);
      showToast(favorite ? "已收藏" : "已取消收藏");
    } catch (error) {
      showToast(`收藏操作失败：${error.message}`, true);
    } finally {
      favoriteBusy = false;
    }
  }

  async function saveFavoriteNote(paperId) {
    if (favoriteBusy) return;
    const textarea = document.querySelector(`.favorite-note[data-note-for="${CSS.escape(paperId)}"]`);
    if (!textarea) return;
    favoriteBusy = true;
    const anchorTop = paperAnchorTop(paperId);
    try {
      const updated = await api("/api/favorites/note", {
        method: "POST",
        body: JSON.stringify({ paperId, note: textarea.value }),
      });
      state.data = updated;
      renderAll();
      restorePaperAnchor(paperId, anchorTop);
      showToast("笔记已保存");
    } catch (error) {
      showToast(`笔记保存失败：${error.message}`, true);
    } finally {
      favoriteBusy = false;
    }
  }

  async function lookupFavoritePdf(paperId, button = null) {
    if (favoriteBusy) return;
    favoriteBusy = true;
    const anchorTop = paperAnchorTop(paperId);
    if (button) {
      button.disabled = true;
      button.textContent = "查找中…";
    }
    let result = null;
    let failure = null;
    try {
      result = await api("/api/favorites/pdf", { method: "POST", body: JSON.stringify({ paperId }) });
      if (result && result.papers) state.data = result;
    } catch (error) {
      failure = error;
    }
    favoriteBusy = false;
    renderAll();
    restorePaperAnchor(paperId, anchorTop);
    if (failure) showToast(`PDF 查找失败：${failure.message}`, true);
    else if (result) showToast(result.message || (result.found ? "已找到开放获取资源" : "未找到开放获取 PDF"), false);
  }

  function buildAiPrompt(paper) {
    const content = paper.poolOnly
      ? `摘要：${paper.abstract || paper.method}`
      : `核心方法：${paper.method}\n方法学贡献：${paper.contribution}\n数据与代码：${paper.dataCode}`;
    return [
      "请用中文为下面这篇论文做一份面向基因组学方法研究者的精读解读。",
      `标题：${paper.title}`,
      `期刊与日期：${paper.journal}，${paper.published}；DOI：${paper.doi}`,
      content,
      `主题标签：${(paper.tags || []).join("、")}`,
      "如果我补充了 PDF 或全文，请优先依据原文；在只看到以上内容时要明确区分已知信息与推断，未核实的地方不要编造。",
      "请按以下结构输出：1）要解决的研究问题；2）核心方法与数据流程；3）关键结果与证据强度；4）局限性、假设与适用边界；5）与相邻方法的区别；6）是否值得精读及建议阅读顺序；7）关键术语解释。请提供具体 DOI/论文定位，不要编造实验或引用。",
    ].join("\n");
  }

  async function copyAiPrompt(paperId) {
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

  function updateAbstractDom(paperId) {
    const paper = paperById(paperId);
    const entry = document.querySelector(`.paper-entry[data-paper-id="${CSS.escape(paperId)}"] .entry-abstract`);
    if (!paper || !entry) return;
    const showChinese = state.chineseView.has(paperId) && Boolean(paper.abstractZh);
    const text = showChinese ? paper.abstractZh : (paper.abstract || paper.method || "");
    const textEl = entry.querySelector(".abstract-text");
    if (textEl) textEl.innerHTML = highlightText(text, state.tab === "daily" ? parseQuery(state.query) : []);
    const langButton = entry.querySelector('[data-action="toggle-language"]');
    if (langButton) {
      langButton.textContent = showChinese ? "英文原文" : "中文";
      langButton.disabled = false;
    }
  }

  // 只有读者点击“中文”且本地还没有缓存时，才请求模型翻译当前摘要。
  async function translateAbstract(paperId) {
    const paper = paperById(paperId);
    const entry = document.querySelector(`.paper-entry[data-paper-id="${CSS.escape(paperId)}"]`);
    if (!paper || !entry) return;
    const button = entry.querySelector('[data-action="toggle-language"]');
    if (state.chineseView.has(paperId)) {
      state.chineseView.delete(paperId);
      updateAbstractDom(paperId);
      return;
    }
    if (paper.abstractZh) {
      state.chineseView.add(paperId);
      updateAbstractDom(paperId);
      return;
    }
    if (!state.data.aiConfigured) {
      pendingTranslationPaperId = paperId;
      showToast("请先配置 API Key");
      await switchTab("settings");
      document.getElementById("ai-api-key-input")?.focus();
      return;
    }
    if (button) {
      button.disabled = true;
      button.textContent = "翻译中…";
    }
    try {
      const result = await api("/api/translate", { method: "POST", body: JSON.stringify({ paperId }) });
      if (!result.text) throw new Error("没有返回译文");
      paper.abstractZh = result.text;
      paper.translationModel = result.model || "";
      paper.translatedAt = new Date().toISOString();
      state.chineseView.add(paperId);
      updateAbstractDom(paperId);
      showToast(result.cached ? "已切换中文" : "已翻译");
    } catch (error) {
      if (button) {
        button.disabled = false;
        button.textContent = "中文";
      }
      showToast(`翻译失败：${error.message}`, true);
    }
  }

  async function refreshAiSettingsView() {
    try {
      const settings = await api("/api/ai/settings");
      state.aiSettings = settings;
      state.data.aiConfigured = Boolean(settings.configured);
      renderSettingsView();
    } catch (error) {
      showToast(`读取 AI 设置失败：${error.message}`, true);
    }
  }

  async function saveAiSettings(event) {
    event.preventDefault();
    const input = document.getElementById("ai-api-key-input");
    const key = input.value.trim();
    if (!key) {
      showToast("请输入 API Key", true);
      input.focus();
      return;
    }
    try {
      const settings = await api("/api/ai/settings", { method: "POST", body: JSON.stringify({ apiKey: key }) });
      state.aiSettings = settings;
      state.data.aiConfigured = Boolean(settings.configured);
      input.value = "";
      renderSettingsView();
      showToast("已保存");
      const pending = pendingTranslationPaperId;
      pendingTranslationPaperId = null;
      if (pending) {
        await switchTab("recommend");
        await translateAbstract(pending);
      }
    } catch (error) {
      showToast(`保存失败：${error.message}`, true);
    }
  }

  async function clearAiSettings() {
    if (!window.confirm("清除本机保存的 OpenCode Go API Key？")) return;
    try {
      const settings = await api("/api/ai/settings", { method: "POST", body: JSON.stringify({ clear: true }) });
      state.aiSettings = settings;
      state.data.aiConfigured = Boolean(settings.configured);
      renderSettingsView();
      showToast("已清除 API Key");
    } catch (error) {
      showToast(`清除失败：${error.message}`, true);
    }
  }

  function buildFavoritesMarkdown() {
    const favorites = state.data.favorites || [];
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
      lines.push(`- 评分：${rating ? `${ratingLabel(rating)}（${rating} 档）` : "未评"}`);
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

  function exportFavoritesMarkdown() {
    const markdown = buildFavoritesMarkdown();
    if (!markdown) return;
    const blob = new Blob([markdown], { type: "text/markdown;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const link = document.createElement("a");
    const date = new Date().toISOString().slice(0, 10);
    link.href = url;
    link.download = `论文收藏夹-${date}.md`;
    document.body.appendChild(link);
    link.click();
    link.remove();
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
    showToast(`已导出 ${state.data.favorites.length} 篇收藏为 Markdown`);
  }

  function contentSignature(data) {
    return [
      data.meta?.latestRun || "",
      data.meta?.updatedAt || "",
      data.meta?.lastSyncAt || "",
      data.runs?.length || 0,
      data.papers?.length || 0,
      data.feedback?.updatedAt || "",
      (data.dailyRecommendations || []).map((record) => (
        `${record.date}:${record.recommendedIds === null ? "-" : record.recommendedIds.length}:${record.completed ? 1 : 0}`
      )).join(","),
      data.favorites?.length || 0,
      (data.favorites || []).reduce((total, item) => total + (item.note || "").length, 0),
    ].join("|");
  }

  async function checkForUpdates(manual = false) {
    if (updateCheckInFlight) return;
    if (saving) {
      if (manual) showToast("正在保存，请稍后再检查更新");
      return;
    }
    updateCheckInFlight = true;
    try {
      const fresh = await api("/api/data");
      if (saving) return;
      const signature = contentSignature(fresh);
      if (signature === dataSignature) {
        if (manual) showToast(`已是最新 · 共 ${fresh.papers.length} 篇论文`);
        return;
      }
      const oldLatest = state.data.meta.latestRun || state.data.runs[0]?.date;
      const wasShowingLatestDay = state.scope === "day" && state.date === oldLatest;
      const oldDailyTop = allDailyRecommendations()[0]?.date || null;
      const oldCount = state.data.papers.length;
      state.data = fresh;
      dataSignature = signature;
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
      renderAll();
      const added = fresh.papers.length - oldCount;
      showToast(added > 0 ? `已载入更新：新增 ${added} 篇论文` : "日报内容已更新");
    } catch (error) {
      if (manual) showToast(`检查更新失败：${error.message}`, true);
    } finally {
      updateCheckInFlight = false;
    }
  }

  function resetFilters() {
    state.query = "";
    state.journal = "all";
    state.availability = "all";
    state.sort = "interest";
    renderAll();
  }

  async function switchTab(tab) {
    if (!["recommend", "favorites", "daily", "preferences", "settings"].includes(tab)) return;
    state.tab = tab;
    if (tab === "recommend") await ensureDailyRecommendation();
    if (tab === "settings") await refreshAiSettingsView();
    renderAll();
    window.scrollTo({ top: 0, behavior: "instant" });
  }

  function bindEvents() {
    document.getElementById("search-input").addEventListener("input", (event) => {
      state.query = event.target.value;
      renderList();
    });

    document.getElementById("run-select").addEventListener("change", (event) => {
      state.date = event.target.value;
      state.scope = "day";
      replaceUrl();
      renderAll();
    });
    document.getElementById("scope-select").addEventListener("change", (event) => {
      state.scope = event.target.value;
      replaceUrl();
      renderAll();
    });
    document.getElementById("journal-select").addEventListener("change", (event) => {
      state.journal = event.target.value;
      renderList();
    });
    document.getElementById("sort-select").addEventListener("change", (event) => {
      state.sort = event.target.value;
      renderList();
    });
    document.getElementById("refresh-button").addEventListener("click", () => checkForUpdates(true));
    document.getElementById("ai-settings-form").addEventListener("submit", saveAiSettings);
    document.getElementById("ai-clear-key").addEventListener("click", clearAiSettings);
    document.querySelector(".view-tabs").addEventListener("click", (event) => {
      const tabButton = event.target.closest(".view-tab");
      if (tabButton) switchTab(tabButton.dataset.tab);
    });
    document.getElementById("daily-date-select").addEventListener("change", async (event) => {
      state.dailyDate = event.target.value;
      await ensureDailyRecommendation();
      renderAll();
      window.scrollTo({ top: 0, behavior: "instant" });
    });
    document.getElementById("export-favorites-button").addEventListener("click", exportFavoritesMarkdown);

    app.addEventListener("click", (event) => {
      if (event.target.closest("#toggle-hidden")) {
        state.showHidden = !state.showHidden;
        renderAll();
        return;
      }
      if (event.target.closest("#clear-ratings")) {
        clearAllRatings();
        return;
      }
      const rateButton = event.target.closest(".rate-btn");
      if (rateButton) {
        const entry = rateButton.closest(".paper-entry");
        const anchorTop = entry ? entry.getBoundingClientRect().top : null;
        submitRating(rateButton.dataset.paperId, Number(rateButton.dataset.rating), anchorTop);
        return;
      }
      const favoriteButton = event.target.closest(".fav-btn");
      if (favoriteButton) {
        toggleFavorite(favoriteButton.dataset.favoriteId, favoriteButton.getAttribute("aria-pressed") !== "true");
        return;
      }
      const action = event.target.closest("[data-action]");
      if (!action) return;
      if (action.dataset.action === "toggle-abstract") {
        const paperId = action.dataset.paperId;
        const abstract = action.closest(".entry-abstract")?.querySelector(".abstract-text");
        if (abstract) {
          const expanded = !abstract.classList.contains("is-expanded");
          abstract.classList.toggle("is-expanded", expanded);
          action.textContent = expanded ? "收起" : "显示全部";
          action.setAttribute("aria-expanded", String(expanded));
          if (expanded) state.expandedAbstracts.add(paperId);
          else state.expandedAbstracts.delete(paperId);
        }
      } else if (action.dataset.action === "toggle-language") {
        translateAbstract(action.dataset.paperId);
      } else if (action.dataset.action === "all-history") {
        state.scope = "all";
        replaceUrl();
        renderAll();
      } else if (action.dataset.action === "reset-filters") {
        resetFilters();
      } else if (action.dataset.action === "show-hidden") {
        state.showHidden = true;
        renderAll();
      } else if (action.dataset.action === "lookup-pdf") {
        lookupFavoritePdf(action.dataset.paperId, action);
      } else if (action.dataset.action === "save-note") {
        saveFavoriteNote(action.dataset.paperId);
      } else if (action.dataset.action === "copy-ai-prompt") {
        copyAiPrompt(action.dataset.paperId);
      }
    });

    document.addEventListener("keydown", (event) => {
      const target = event.target;
      const typing = target instanceof Element && (target.matches("input, textarea, select") || target.isContentEditable);
      if (!typing && event.key === "/" && state.tab === "daily") {
        event.preventDefault();
        document.getElementById("search-input")?.focus();
      }
    });
  }

  async function init() {
    try {
      const data = await api("/api/data");
      state.data = data;
      const params = new URLSearchParams(location.search);
      const pathMatch = location.pathname.match(/^\/(\d{4}-\d{2}-\d{2})\/?$/);
      const requestedDate = pathMatch ? pathMatch[1] : (params.get("date") || null);
      state.date = requestedDate && data.runs.some((run) => run.date === requestedDate) ? requestedDate : (data.meta.latestRun || data.runs[0]?.date);
      state.scope = params.get("scope") === "all" ? "all" : "day";
      state.query = params.get("q") || "";
      const requestedTab = params.get("tab");
      state.tab = ["recommend", "favorites", "daily", "preferences", "settings"].includes(requestedTab) ? requestedTab : "recommend";
      if (state.tab === "recommend") await ensureDailyRecommendation();
      rebuildIndex();
      renderShell();
      bindEvents();
      dataSignature = contentSignature(state.data);
      renderAll();
      if (state.tab === "settings") await refreshAiSettingsView();
      window.setInterval(() => {
        if (!document.hidden) checkForUpdates(false);
      }, 30000);
      document.addEventListener("visibilitychange", () => {
        if (!document.hidden) checkForUpdates(false);
      });
      window.addEventListener("focus", () => checkForUpdates(false));
    } catch (error) {
      renderFatal(error);
    }
  }

  init();
})();
