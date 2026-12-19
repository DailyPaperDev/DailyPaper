"""Page-scoped API payloads: bootstrap, archive/recommend/favorites pages, preferences.

The full state payload is intentionally not returned by page endpoints. Each
page request loads only the papers, ratings, recommendation scores, favorites
and local PDF metadata needed by the current view (plus small filter metadata).
"""

from __future__ import annotations

import hashlib
import json
import math
import re
import unicodedata
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from sqlalchemy import func, select

from dailypaper import pdfstore, store
from dailypaper.db import (
    AppSetting,
    DailyRecommendation,
    Favorite,
    Feedback,
    Meta,
    Paper,
    RatingArchive,
    RecommendationProfile,
    Run,
    load_daily_recommendations,
    load_favorites,
    load_journals,
    load_papers,
    load_ratings,
    load_runs,
    open_session,
)
from dailypaper.recommend import RATING_LABELS, RecommendationModel, normalize as _rec_normalize

MAX_PAGE_SIZE = 100
DEFAULT_PAGE_SIZE = 10
DEFAULT_RECOMMENDATION_SIZE = 20
AVAILABILITY_LABELS = {
    "verified": "已公开核实",
    "partial": "部分公开",
    "unverified": "未核实",
}
POOL_SORTS = (
    "published",
    "published_asc",
    "collected",
    "interest",
    "curated",
    "journal",
)
DEFAULT_POOL_SORT = "published"
ARCHIVE_SORTS = POOL_SORTS
QUERY_PATTERN = re.compile(r'"([^"]+)"|“([^”]+)”|(\S+)')


def _utc_now() -> str:
    return datetime.now(timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z")


def _parse_page(page: Any, page_size: Any) -> tuple[int, int]:
    try:
        page_num = int(page)
    except (TypeError, ValueError) as exc:
        raise ValueError("page 必须是正整数") from exc
    try:
        size = int(page_size)
    except (TypeError, ValueError) as exc:
        raise ValueError("pageSize 必须是 1–100 的整数") from exc
    if isinstance(page, bool) or isinstance(page_size, bool):
        raise ValueError("分页参数必须是整数")
    if page_num < 1:
        raise ValueError("page 必须是正整数")
    if size < 1 or size > MAX_PAGE_SIZE:
        raise ValueError("pageSize 必须是 1–100 的整数")
    return page_num, size


def _clean_date(value: Any) -> str | None:
    if value is None:
        return None
    text = str(value).strip()
    if not text:
        return None
    if not re.fullmatch(r"\d{4}-\d{2}-\d{2}", text):
        raise ValueError("日期必须为 YYYY-MM-DD")
    return text


def _clean_optional_str(value: Any, name: str, max_len: int = 200) -> str:
    if value is None:
        return ""
    text = str(value).strip()
    if len(text) > max_len:
        raise ValueError(f"{name} 过长")
    return text


def _normalize(value: Any) -> str:
    return unicodedata.normalize("NFKC", str(value or "")).lower()


def parse_query(raw: str) -> list[str]:
    tokens: list[str] = []
    for match in QUERY_PATTERN.finditer(raw or ""):
        token = (match.group(1) or match.group(2) or match.group(3) or "").strip()
        if token:
            tokens.append(token)
    return tokens


def _paper_text(paper: dict[str, Any]) -> str:
    links = " ".join(f"{item.get('label', '')} {item.get('url', '')}" for item in paper.get("links") or [])
    parts = [
        paper.get("title"),
        paper.get("journal"),
        "核心期刊" if paper.get("journalGroup") == "core" else "扩展期刊",
        paper.get("doi"),
        f"https://doi.org/{paper.get('doi')}",
        paper.get("published"),
        paper.get("runDate"),
        paper.get("collectedDate"),
        paper.get("method"),
        paper.get("contribution"),
        paper.get("dataCode"),
        " ".join(paper.get("tags") or []),
        links,
        AVAILABILITY_LABELS.get(paper.get("availability"), ""),
    ]
    return _normalize(" ".join(str(part or "") for part in parts))


def _matches_query(paper: dict[str, Any], tokens: list[str], haystack: str | None = None) -> bool:
    if not tokens:
        return True
    text = haystack if haystack is not None else _paper_text(paper)
    return all(_normalize(token) in text for token in tokens)


def _interest_tier(paper: dict[str, Any], ratings: dict[str, int]) -> float:
    rating = ratings.get(paper["id"], 0)
    if 1 <= rating <= 5:
        return float(rating)
    return 3.5


class _Desc:
    """Sort helper for descending string values (stable and prefix-safe)."""

    __slots__ = ("value",)

    def __init__(self, value: str) -> None:
        self.value = value

    def __lt__(self, other: "_Desc") -> bool:
        return self.value > other.value

    def __eq__(self, other: object) -> bool:
        return isinstance(other, _Desc) and self.value == other.value


def _curated_key(pair: tuple[int, dict[str, Any]]) -> tuple[_Desc, int]:
    order, paper = pair
    # runDate desc, then source order asc
    return (_Desc(paper.get("runDate", "")), order)


def _sort_interest(
    pairs: list[tuple[int, dict[str, Any]]],
    ratings: dict[str, int],
    recommendation: dict[str, Any],
) -> list[dict[str, Any]]:
    has_signal = bool(recommendation.get("hasSignal"))
    scores = recommendation.get("scores") or {}

    def key(pair: tuple[int, dict[str, Any]]) -> tuple[Any, ...]:
        order, paper = pair
        tier = _interest_tier(paper, ratings)
        score = scores.get(paper["id"], {}).get("score", 0) if has_signal else 0
        # tier desc, score desc only within tier 3.5 when signal exists, then runDate desc, source order asc
        return (
            -tier,
            -(score if tier == 3.5 and has_signal else 0),
            _Desc(paper.get("runDate", "")),
            order,
        )

    return [paper for _, paper in sorted(pairs, key=key)]


def _slim_recommendation(
    result: dict[str, Any],
    paper_ids: list[str],
    papers_by_id: dict[str, dict[str, Any]],
) -> dict[str, Any]:
    wanted = set(paper_ids)
    scores: dict[str, Any] = {}
    for paper_id in paper_ids:
        raw = (result.get("scores") or {}).get(paper_id)
        if not raw:
            continue
        item = dict(raw)
        for field in ("topPositive", "topNegative"):
            source = item.get(field)
            if isinstance(source, dict):
                source = dict(source)
                source_paper = papers_by_id.get(source.get("paperId"))
                if source_paper:
                    source["title"] = source_paper.get("title", "")
                    source["shortTitle"] = source_paper.get("shortTitle") or source_paper.get("title", "")[:30]
                item[field] = source
        scores[paper_id] = item
    return {
        "hasSignal": bool(result.get("hasSignal")),
        "stats": result.get("stats") or {"rated": 0, "positive": 0, "negative": 0, "neutral": 0},
        "scores": scores if wanted else {},
        "positiveTags": result.get("positiveTags") or [],
        "negativeTags": result.get("negativeTags") or [],
        "signals": result.get("signals") or {},
    }


def _labels() -> dict[str, str]:
    return {str(key): value for key, value in RATING_LABELS.items()}


def _page_payload(
    *,
    page_items: list[dict[str, Any]],
    ratings_all: dict[str, int],
    recommendation_full: dict[str, Any],
    papers_by_id: dict[str, dict[str, Any]],
    favorite_records: list[dict[str, Any]] | None = None,
    db_path: str | Path | None = None,
    page: int,
    page_size: int,
    total: int,
    include_items: bool = True,
) -> dict[str, Any]:
    ids = [paper["id"] for paper in page_items]
    id_set = set(ids)
    local_pdfs = pdfstore.local_pdfs_state(db_path)
    favorites_page = favorite_records if favorite_records is not None else []
    if favorite_records is None:
        with open_session(db_path) as session:
            favorites_page = []
            for fav in load_favorites(session):
                if fav["paperId"] in id_set:
                    favorites_page.append(fav)
    payload: dict[str, Any] = {
        "ratings": {pid: ratings_all[pid] for pid in ids if pid in ratings_all},
        "ratingsLabels": _labels(),
        "recommendation": _slim_recommendation(recommendation_full, ids, papers_by_id),
        "favorites": favorites_page,
        "localPdfs": {pid: local_pdfs[pid] for pid in ids if pid in local_pdfs},
        "page": page,
        "pageSize": page_size,
        "total": total,
        "totalPages": max(1, math.ceil(total / page_size)) if total else 1,
    }
    if include_items:
        payload["items"] = page_items
    return payload


def _recommendation_for(
    papers: list[dict[str, Any]],
    ratings: dict[str, int],
    profile: dict[str, Any],
) -> dict[str, Any]:
    model = RecommendationModel(papers)
    return model.recommend(ratings, profile)


def _bootstrap_signature(session: Any, db_path: str | Path | None) -> str:
    meta = {row.key: row.value for row in session.scalars(select(Meta)).all()}
    runs_count = session.scalar(select(func.count()).select_from(Run)) or 0
    papers_count = session.scalar(select(func.count()).select_from(Paper)) or 0
    latest_paper = session.scalar(select(func.max(Paper.run_date))) or ""
    feedback_count = session.scalar(select(func.count()).select_from(Feedback)) or 0
    feedback_updated = session.scalar(select(func.max(Feedback.updated_at))) or ""
    favorites_count = session.scalar(select(func.count()).select_from(Favorite)) or 0
    favorites_updated = session.scalar(select(func.max(Favorite.updated_at))) or ""
    archives_count = session.scalar(select(func.count()).select_from(RatingArchive)) or 0
    archives_updated = session.scalar(select(func.max(RatingArchive.created_at))) or ""
    profile_updated = session.scalar(
        select(RecommendationProfile.updated_at).where(
            RecommendationProfile.id == store.RECOMMENDATION_PROFILE_ID
        )
    ) or ""
    daily_count = session.scalar(select(func.count()).select_from(DailyRecommendation)) or 0
    daily_updated = session.scalar(select(func.max(DailyRecommendation.created_at))) or ""
    setting = session.get(AppSetting, store.AI_SETTING_KEY)
    ai_configured = bool(setting and setting.value)
    ai_features = store._get_ai_features_session(session)
    raw = json.dumps(
        [
            meta.get("latestRun", latest_paper),
            meta.get("updatedAt", ""),
            runs_count,
            papers_count,
            feedback_count,
            feedback_updated,
            favorites_count,
            favorites_updated,
            archives_count,
            archives_updated,
            profile_updated,
            daily_count,
            daily_updated,
            ai_configured,
            ai_features.get("translation"),
            ai_features.get("insights"),
            ai_features.get("recommendation"),
        ],
        ensure_ascii=False,
    )
    return hashlib.sha1(raw.encode("utf-8")).hexdigest()


def get_bootstrap(db_path: str | Path | None = None) -> dict[str, Any]:
    """Lightweight app bootstrap: no papers, scores, ratings or full filters."""
    with open_session(db_path) as session:
        meta = {row.key: row.value for row in session.scalars(select(Meta)).all()}
        runs = load_runs(session)
        if runs:
            meta["latestRun"] = runs[0]["date"]
        journals = load_journals(session)
        papers_count = session.scalar(select(func.count()).select_from(Paper)) or 0
        pool_only_count = session.scalar(
            select(func.count()).select_from(Paper).where(Paper.pool_only.is_(True))
        ) or 0
        rating_count = session.scalar(select(func.count()).select_from(Feedback)) or 0
        favorite_count = session.scalar(select(func.count()).select_from(Favorite)) or 0
        setting = session.get(AppSetting, store.AI_SETTING_KEY)
        ai_configured = bool(setting and setting.value)
        ai_features = store._get_ai_features_session(session)
        signature = _bootstrap_signature(session, db_path)
        db = {
            "path": str(Path(db_path).expanduser().resolve()) if db_path else str(store.db_path_from(None)),
            "engine": "sqlite",
            "papers": papers_count,
            "dailyPapers": papers_count - pool_only_count,
            "poolOnly": pool_only_count,
            "runs": len(runs),
            "feedback": rating_count,
            "favorites": favorite_count,
        }
    return {
        "meta": meta,
        "journals": journals,
        "runs": runs,
        "aiConfigured": ai_configured,
        "aiFeatures": ai_features,
        "summary": {
            "paperCount": papers_count,
            "dailyCount": papers_count - pool_only_count,
            "poolOnlyCount": pool_only_count,
            "favoriteCount": favorite_count,
            "ratingCount": rating_count,
            "runCount": len(runs),
            "latestRun": runs[0]["date"] if runs else None,
        },
        "db": db,
        "signature": signature,
    }


def get_health(db_path: str | Path | None = None) -> dict[str, Any]:
    with open_session(db_path) as session:
        paper_count = session.scalar(select(func.count()).select_from(Paper)) or 0
        run_count = session.scalar(select(func.count()).select_from(Run)) or 0
        latest_run = session.scalar(select(func.max(Run.date)))
    return {
        "ok": True,
        "service": "paper-radar-local",
        "time": _utc_now(),
        "db": {
            "path": str(Path(db_path).expanduser().resolve()) if db_path else str(store.db_path_from(None)),
            "engine": "sqlite",
            "papers": paper_count,
            "runs": run_count,
        },
        "latestRun": latest_run,
    }


def _all_journals(groups: dict[str, list[str]]) -> list[str]:
    ordered: list[str] = []
    for key in ("core", "extended", "flagship"):
        ordered.extend(groups.get(key) or [])
    return list(dict.fromkeys(ordered))


def get_pool_page(
    *,
    scope: str | None = None,
    date: str | None = None,
    query: str = "",
    journal: str = "all",
    availability: str = "all",
    sort: str = DEFAULT_POOL_SORT,
    page: Any = 1,
    page_size: Any = DEFAULT_PAGE_SIZE,
    db_path: str | Path | None = None,
) -> dict[str, Any]:
    """Return the complete paper pool with server-side filters and pagination.

    The pool never excludes poolOnly papers or 1-star ("不感兴趣") papers. ``scope``
    is only kept for the legacy /api/archive entry point: ``all`` means all dates,
    ``day`` (or an explicit date) selects one collection day; without a scope (new
    /api/pool) the default is the whole pool across all days.
    """
    page_num, size = _parse_page(page, page_size)
    sort_value = sort if sort in POOL_SORTS else DEFAULT_POOL_SORT
    date_value = _clean_date(date)
    query_value = _clean_optional_str(query, "query", 500)
    journal_value = _clean_optional_str(journal, "journal", 200) or "all"
    availability_value = _clean_optional_str(availability, "availability", 40) or "all"
    tokens = parse_query(query_value)

    with open_session(db_path) as session:
        papers = load_papers(session)
        ratings_all, _ = load_ratings(session)
        profile = store._load_effective_profile(session)
        runs = load_runs(session)
        journals = load_journals(session)
        favorites = load_favorites(session)
        recommendation_full = _recommendation_for(papers, ratings_all, profile)

    papers_by_id = {paper["id"]: paper for paper in papers}
    all_dates = store.list_pool_days(papers)
    if scope == "all":
        selected_date = None
    elif scope == "day":
        selected_date = date_value or (all_dates[0] if all_dates else None)
    else:
        selected_date = date_value

    day_counts: dict[str, int] = {}
    for paper in papers:
        day = store.paper_pool_day(paper)
        if day:
            day_counts[day] = day_counts.get(day, 0) + 1
    date_options: list[dict[str, Any]] = [
        {"value": "", "label": f"全部日期（{len(papers)}）", "count": len(papers)}
    ]
    date_options.extend(
        {"value": day, "label": f"{day}（{day_counts.get(day, 0)}）", "count": day_counts.get(day, 0)}
        for day in all_dates
    )

    base_pairs: list[tuple[int, dict[str, Any]]] = []
    for index, paper in enumerate(papers):
        if selected_date and store.paper_pool_day(paper) != selected_date:
            continue
        base_pairs.append((index, paper))

    base_total = len(base_pairs)
    hidden_scope = sum(1 for _, paper in base_pairs if ratings_all.get(paper["id"]) == 1)
    # The pool is complete: every paper remains visible regardless of rating.
    eligible_pairs = base_pairs
    eligible_total = len(eligible_pairs)

    if journal_value != "all" and not any(
        paper.get("journal") == journal_value for _, paper in eligible_pairs
    ):
        journal_value = "all"

    # Journal options are computed over the date-scoped pool before query/availability filters.
    counts: dict[str, int] = {}
    for _, paper in eligible_pairs:
        name = paper.get("journal") or ""
        counts[name] = counts.get(name, 0) + 1
    known = _all_journals(journals)
    ordered_names = [name for name in known if name in counts]
    ordered_names.extend(sorted(name for name in counts if name not in known))
    journal_options = [{"value": "all", "label": f"全部期刊（{eligible_total}）"}]
    journal_options.extend(
        {"value": name, "label": f"{name}（{counts.get(name, 0)}）"} for name in ordered_names
    )

    filtered: list[tuple[int, dict[str, Any], str]] = []
    for index, paper in eligible_pairs:
        if journal_value != "all" and paper.get("journal") != journal_value:
            continue
        if availability_value != "all" and paper.get("availability") != availability_value:
            continue
        haystack = _paper_text(paper)
        if not _matches_query(paper, tokens, haystack):
            continue
        filtered.append((index, paper, haystack))

    pair_view = [(index, paper) for index, paper, _ in filtered]
    if sort_value == "interest":
        ordered = _sort_interest(pair_view, ratings_all, recommendation_full)
    elif sort_value == "curated":
        ordered = [paper for _, paper in sorted(pair_view, key=_curated_key)]
    elif sort_value == "collected":
        ordered = [
            paper for _, paper in sorted(
                pair_view,
                key=lambda item: (_Desc(store.paper_pool_day(item[1])), item[0]),
            )
        ]
    elif sort_value == "published":
        ordered = [
            paper for _, paper in sorted(
                pair_view,
                key=lambda item: (_Desc(str(item[1].get("published") or "")), item[0]),
            )
        ]
    elif sort_value == "published_asc":
        ordered = [
            paper for _, paper in sorted(
                pair_view,
                key=lambda item: (
                    0 if item[1].get("published") else 1,
                    str(item[1].get("published") or ""),
                    item[0],
                ),
            )
        ]
    else:
        ordered = [
            paper for _, paper in sorted(
                pair_view,
                key=lambda item: (
                    (item[1].get("journal") or "").lower(),
                    _Desc(store.paper_pool_day(item[1])),
                    item[0],
                ),
            )
        ]

    total = len(ordered)
    start = (page_num - 1) * size
    page_items = ordered[start:start + size]
    item_ids = {paper["id"] for paper in page_items}
    favorites_page = [fav for fav in favorites if fav["paperId"] in item_ids]

    payload = _page_payload(
        page_items=page_items,
        ratings_all=ratings_all,
        recommendation_full=recommendation_full,
        papers_by_id=papers_by_id,
        favorite_records=favorites_page,
        db_path=db_path,
        page=page_num,
        page_size=size,
        total=total,
    )

    if selected_date:
        run = next((item for item in runs if item["date"] == selected_date), None)
        if run:
            run_line = f"{selected_date} {run.get('label', '')} · 论文池 {base_total} 篇"
        else:
            run_line = f"{selected_date} · 论文池 {base_total} 篇"
    else:
        run_line = (
            f"全部论文池 · {len(papers)} 篇 · {len(all_dates)} 个采集日"
            if papers else "论文池为空"
        )

    return {
        "ok": True,
        "scope": "day" if selected_date else "all",
        "date": selected_date,
        "query": query_value,
        "tokens": tokens,
        "journal": journal_value,
        "availability": availability_value,
        "sort": sort_value,
        "showHidden": True,
        "baseTotal": base_total,
        "eligibleTotal": eligible_total,
        "poolTotal": len(papers),
        "hiddenScope": hidden_scope,
        "dateOptions": date_options,
        "journalOptions": journal_options,
        "runLine": run_line,
        "runs": runs,
        "journals": journals,
        **payload,
    }


def get_archive_page(
    *,
    scope: str = "day",
    date: str | None = None,
    query: str = "",
    journal: str = "all",
    availability: str = "all",
    sort: str = DEFAULT_POOL_SORT,
    page: Any = 1,
    page_size: Any = DEFAULT_PAGE_SIZE,
    show_hidden: bool = False,
    db_path: str | Path | None = None,
) -> dict[str, Any]:
    """Legacy alias for the paper pool; ``show_hidden`` is accepted but ignored."""
    _ = show_hidden
    return get_pool_page(
        scope=scope,
        date=date,
        query=query,
        journal=journal,
        availability=availability,
        sort=sort,
        page=page,
        page_size=page_size,
        db_path=db_path,
    )

def get_recommendations_page(
    *,
    date: str | None = None,
    page: Any = 1,
    page_size: Any = DEFAULT_PAGE_SIZE,
    show_hidden: bool = False,
    db_path: str | Path | None = None,
) -> dict[str, Any]:
    page_num, size = _parse_page(page, page_size)
    requested_date = _clean_date(date)

    with open_session(db_path) as session:
        papers = load_papers(session)
        ratings_all, _ = load_ratings(session)
        profile = store._load_effective_profile(session)
        daily_saved = load_daily_recommendations(session)
        favorites = load_favorites(session)
        runs = load_runs(session)
        papers_by_id = {paper["id"]: paper for paper in papers}

        pool_ids: dict[str, list[str]] = {}
        for paper in papers:
            pool_ids.setdefault(store.paper_pool_day(paper), []).append(paper["id"])

    dates = sorted(pool_ids, reverse=True)
    records: list[dict[str, Any]] = []
    daily_lookup: dict[str, dict[str, Any]] = {}
    for day in dates:
        saved = daily_saved.get(day)
        recommended_ids = saved["recommendedIds"] if saved else None
        completed = bool(
            recommended_ids is not None
            and all(pid in ratings_all for pid in recommended_ids)
        )
        record = {
            "date": day,
            "poolCount": len(pool_ids[day]),
            "poolIds": pool_ids[day],
            "recommendedIds": recommended_ids,
            "createdAt": saved["createdAt"] if saved else None,
            "completed": completed,
        }
        daily_lookup[day] = record
        records.append({
            "date": day,
            "poolCount": len(pool_ids[day]),
            "recommendedIds": recommended_ids,
            "createdAt": record["createdAt"],
            "completed": completed,
        })

    selected_date = requested_date
    if not selected_date or selected_date not in daily_lookup:
        if requested_date and requested_date in pool_ids:
            selected_date = requested_date
        else:
            selected_date = dates[0] if dates else requested_date
    record = daily_lookup.get(selected_date) if selected_date else None
    if record is None and selected_date:
        record = {
            "date": selected_date,
            "poolCount": len(pool_ids.get(selected_date, [])),
            "poolIds": pool_ids.get(selected_date, []),
            "recommendedIds": None,
            "createdAt": None,
            "completed": False,
        }

    recommendation_full = _recommendation_for(papers, ratings_all, profile)
    has_recommended = bool(record and isinstance(record.get("recommendedIds"), list))
    recommended_ids = record["recommendedIds"] if has_recommended else []
    complete = bool(has_recommended and all(pid in ratings_all for pid in recommended_ids))

    def visible(paper: dict[str, Any]) -> bool:
        return show_hidden or ratings_all.get(paper["id"]) != 1

    flat: list[tuple[str, str, dict[str, Any]]] = []
    if has_recommended and not complete:
        for pid in recommended_ids:
            paper = papers_by_id.get(pid)
            if paper and visible(paper):
                flat.append(("incomplete", "", paper))
    elif has_recommended and complete:
        recommended_pairs = [
            (index, papers_by_id[pid])
            for index, pid in enumerate(recommended_ids)
            if pid in papers_by_id
        ]
        recommended_shown_pairs = [
            (index, paper) for index, paper in recommended_pairs if visible(paper)
        ]
        today_sorted = _sort_interest(recommended_shown_pairs, ratings_all, recommendation_full)
        for paper in today_sorted:
            flat.append(("today", "今日推荐", paper))
        recommended_set = set(recommended_ids)
        other_pairs = [
            (index, paper)
            for index, paper in enumerate(papers)
            if paper["id"] not in recommended_set and visible(paper)
        ]
        others_sorted = _sort_interest(other_pairs, ratings_all, recommendation_full)
        for paper in others_sorted:
            flat.append(("others", "其他论文 · 按感兴趣程度", paper))

    total = len(flat)
    start = (page_num - 1) * size
    sliced = flat[start:start + size]
    page_items = [paper for _, _, paper in sliced]

    sections: list[dict[str, Any]] = []
    for key, title, paper in sliced:
        if not sections or sections[-1]["key"] != key:
            sections.append({"key": key, "title": title, "items": []})
        sections[-1]["items"].append(paper)

    item_ids = {paper["id"] for paper in page_items}
    favorites_page = [fav for fav in favorites if fav["paperId"] in item_ids]
    payload = _page_payload(
        page_items=page_items,
        ratings_all=ratings_all,
        recommendation_full=recommendation_full,
        papers_by_id=papers_by_id,
        favorite_records=favorites_page,
        db_path=db_path,
        page=page_num,
        page_size=size,
        total=total,
        include_items=False,
    )

    today_visible = sum(1 for key, _, _ in flat if key == "today") + sum(
        1 for key, _, _ in flat if key == "incomplete"
    )
    others_visible = sum(1 for key, _, _ in flat if key == "others")
    hidden_recommended = sum(
        1 for pid in recommended_ids if ratings_all.get(pid) == 1
    )
    hidden_all = sum(1 for paper in papers if ratings_all.get(paper["id"]) == 1)
    pool_count = record["poolCount"] if record else 0
    recommended_visible = sum(1 for pid in recommended_ids if pid in papers_by_id and visible(papers_by_id[pid]))

    if len(papers) == 0:
        empty_kind = "no-papers"
        meta = f"论文池 0 篇"
    elif record is None:
        empty_kind = "no-record"
        meta = "暂无日报数据"
    elif not has_recommended:
        empty_kind = "pending"
        meta = f"当日收集 {pool_count} 篇"
    elif not complete:
        empty_kind = "incomplete-hidden" if total == 0 else ""
        meta = f"今日推荐 {recommended_visible} 篇 · 当日收集 {pool_count} 篇"
    else:
        empty_kind = "complete-hidden" if total == 0 else ""
        meta = f"当日收集 {pool_count} 篇 · 今日推荐 {recommended_visible} 篇 · 其他 {others_visible} 篇"

    return {
        "ok": True,
        "date": selected_date,
        "records": records,
        "record": record,
        "complete": complete,
        "hasRecommended": has_recommended,
        "hasGroups": total > 0,
        "showEmpty": total == 0,
        "emptyKind": empty_kind,
        "meta": meta,
        "sections": sections,
        "todayVisible": today_visible,
        "othersVisible": others_visible,
        "recommendedVisible": recommended_visible,
        "hiddenRecommended": hidden_recommended,
        "hiddenAll": hidden_all,
        "paperCount": len(papers),
        "poolCount": pool_count,
        "showHidden": show_hidden,
        **payload,
    }


def get_favorites_page(
    *,
    page: Any = 1,
    page_size: Any = DEFAULT_PAGE_SIZE,
    show_hidden: bool = False,
    db_path: str | Path | None = None,
) -> dict[str, Any]:
    page_num, size = _parse_page(page, page_size)
    with open_session(db_path) as session:
        papers = load_papers(session)
        ratings_all, _ = load_ratings(session)
        profile = store._load_effective_profile(session)
        favorites = load_favorites(session)
    papers_by_id = {paper["id"]: paper for paper in papers}
    recommendation_full = _recommendation_for(papers, ratings_all, profile)

    pairs: list[tuple[dict[str, Any], dict[str, Any]]] = []
    for fav in favorites:
        paper = papers_by_id.get(fav["paperId"])
        if paper is not None:
            pairs.append((fav, paper))
    total_favorites = len(pairs)
    hidden_count = sum(1 for _, paper in pairs if ratings_all.get(paper["id"]) == 1)
    visible_pairs = [
        (fav, paper) for fav, paper in pairs
        if show_hidden or ratings_all.get(paper["id"]) != 1
    ]
    total = len(visible_pairs)
    start = (page_num - 1) * size
    sliced = visible_pairs[start:start + size]
    page_items = [paper for _, paper in sliced]
    favorite_page = [fav for fav, _ in sliced]
    payload = _page_payload(
        page_items=page_items,
        ratings_all=ratings_all,
        recommendation_full=recommendation_full,
        papers_by_id=papers_by_id,
        favorite_records=favorite_page,
        db_path=db_path,
        page=page_num,
        page_size=size,
        total=total,
    )
    payload.update({
        "ok": True,
        "totalFavorites": total_favorites,
        "hiddenCount": hidden_count,
        "showHidden": show_hidden,
    })
    return payload


def get_preferences(db_path: str | Path | None = None) -> dict[str, Any]:
    with open_session(db_path) as session:
        papers = load_papers(session)
        ratings_all, _ = load_ratings(session)
        profile = store._load_recommendation_profile(session)
        archives = store._load_archives(session)
        setting = session.get(AppSetting, store.AI_SETTING_KEY)
        ai_configured = bool(setting and setting.value)
        ai_features = store._get_ai_features_session(session)
    effective = store.effective_profile(profile, ai_features)
    recommendation = _recommendation_for(papers, ratings_all, effective)
    hidden_count = sum(1 for paper in papers if ratings_all.get(paper["id"]) == 1)
    return {
        "ok": True,
        "recommendation": {
            "hasSignal": bool(recommendation.get("hasSignal")),
            "stats": recommendation.get("stats") or {"rated": 0, "positive": 0, "negative": 0, "neutral": 0},
            "positiveTags": recommendation.get("positiveTags") or [],
            "negativeTags": recommendation.get("negativeTags") or [],
        },
        "hiddenCount": hidden_count,
        "recommendationProfile": profile,
        "archives": archives,
        "aiConfigured": ai_configured,
        "aiFeatures": ai_features,
    }


def favorites_markdown(db_path: str | Path | None = None) -> str:
    with open_session(db_path) as session:
        papers = load_papers(session)
        ratings_all, _ = load_ratings(session)
        favorites = load_favorites(session)
    papers_by_id = {paper["id"]: paper for paper in papers}
    labels = _labels()
    # Portable zero-padded local timestamp (Unix "%-m"/"%-d" flags fail on Windows).
    now = datetime.now().strftime("%Y/%m/%d %H:%M:%S")
    lines = ["# 论文收藏夹 · 待精读", "", f"导出时间：{now}", ""]
    for index, favorite in enumerate(favorites, 1):
        paper = papers_by_id.get(favorite["paperId"])
        if not paper:
            continue
        rating = ratings_all.get(paper["id"])
        lines.append(f"## {index}. {paper['title']}")
        lines.append("")
        lines.append(f"- 期刊：{paper['journal']}｜在线发表：{paper['published']}")
        lines.append(f"- DOI：[{paper['doi']}](https://doi.org/{paper['doi']})")
        rating_text = f"{labels.get(str(rating), '')}（{rating} 档）" if rating else "未评"
        lines.append(f"- 评分：{rating_text}")
        if paper.get("tags"):
            lines.append(f"- 主题：{'、'.join(paper['tags'])}")
        if paper.get("poolOnly"):
            lines.extend(["", "### 摘要", "", paper.get("abstract") or paper.get("method") or ""])
        else:
            lines.extend(["", "### 核心方法", "", paper.get("method") or ""])
            lines.extend(["", "### 方法学贡献", "", paper.get("contribution") or ""])
            lines.extend(["", "### 数据与代码", "", paper.get("dataCode") or ""])
        if paper.get("links"):
            lines.extend(["", "### 公开资源", ""])
            for link in paper["links"]:
                lines.append(f"- [{link.get('label', '')}]({link.get('url', '')})")
        lines.extend(["", "### 待读笔记 / AI 解读", "", (favorite.get("note") or "").strip() or "（尚无笔记）"])
        if paper.get("pdfUrl"):
            lines.extend(["", f"PDF：{paper['pdfUrl']}"])
        elif paper.get("oaUrl"):
            lines.extend(["", f"开放获取全文：{paper['oaUrl']}"])
        lines.extend(["", "---", ""])
    return "\n".join(lines)
