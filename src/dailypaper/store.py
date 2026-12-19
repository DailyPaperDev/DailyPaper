"""Application store built on SQLAlchemy ORM sessions.

The module owns the application state: content rows, daily recommendation
snapshots and private reader data. All database access goes through ORM
models and session queries; no SQL strings are assembled here.
"""

from __future__ import annotations

import datetime as dt
import json
import re
import uuid
from pathlib import Path
from typing import Any

from sqlalchemy import delete, or_, select

from dailypaper import pdfstore
from dailypaper.config import AI_BASE_URL, AI_MODEL
from dailypaper.db import (
    AppSetting,
    DailyRecommendation,
    Favorite,
    Feedback,
    Meta,
    Paper,
    PaperInsight,
    RatingArchive,
    RecommendationProfile,
    Run,
    load_daily_recommendations,
    load_favorites,
    load_journals,
    load_papers,
    load_ratings,
    load_runs,
    db_path_from,
    open_session,
    utc_now,
)
from dailypaper.recommend import (
    MAX_DESCRIPTION_LENGTH,
    MAX_KEYWORD_LENGTH,
    MAX_PROFILE_KEYWORDS,
    RATING_LABELS,
    RecommendationModel,
    clean_profile_keywords,
    normalize,
)

AI_SETTING_KEY = "opencode_go_api_key"
AI_FEATURES_KEY = "ai_features"
AI_FEATURE_KEYS = ("translation", "insights", "recommendation")
RECOMMENDATION_PROFILE_ID = "default"
ARCHIVE_SOURCES = ("manual", "reset", "auto")


def _default_ai_features() -> dict[str, bool]:
    return {key: True for key in AI_FEATURE_KEYS}


def _parse_ai_features(raw: str | None) -> dict[str, bool]:
    features = _default_ai_features()
    if not raw:
        return features
    try:
        data = json.loads(raw)
    except (TypeError, ValueError):
        return features
    if isinstance(data, dict):
        for key in AI_FEATURE_KEYS:
            value = data.get(key)
            if isinstance(value, bool):
                features[key] = value
    return features


def _get_ai_features_session(session: Any) -> dict[str, bool]:
    row = session.get(AppSetting, AI_FEATURES_KEY)
    return _parse_ai_features(row.value if row is not None else None)


def get_ai_features(db_path: str | Path | None = None) -> dict[str, bool]:
    """Return per-feature AI switches; defaults are all enabled."""
    with open_session(db_path) as session:
        return _get_ai_features_session(session)


def set_ai_features(values: Any, db_path: str | Path | None = None) -> dict[str, bool]:
    """Persist a partial or full update of AI feature switches."""
    if not isinstance(values, dict):
        raise ValueError("AI 功能设置必须是对象")
    updates: dict[str, bool] = {}
    for key, value in values.items():
        if key not in AI_FEATURE_KEYS:
            raise ValueError(f"不支持的 AI 功能：{key}")
        if not isinstance(value, bool):
            raise ValueError("AI 功能开关必须是布尔值")
        updates[key] = value
    with open_session(db_path) as session:
        features = _get_ai_features_session(session)
        features.update(updates)
        row = session.get(AppSetting, AI_FEATURES_KEY)
        raw = json.dumps(features, ensure_ascii=False)
        if row is None:
            session.add(AppSetting(key=AI_FEATURES_KEY, value=raw))
        else:
            row.value = raw
        session.commit()
    return features


def effective_profile(profile: dict[str, Any], features: dict[str, bool] | None = None) -> dict[str, Any]:
    """Return the profile used for recommendation scoring with AI switched off when disabled."""
    if features is None:
        features = _default_ai_features()
    if features.get("recommendation", True):
        return profile
    gated = dict(profile)
    keywords = list(gated.get("keywords") or [])
    description = str(gated.get("description") or "")
    gated.update({
        "aiEnabled": False,
        "aiKeywords": [],
        "aiSummary": "",
        "aiModel": None,
        "aiUpdatedAt": None,
        "aiError": None,
        "hasIntent": bool(keywords or description),
        "mode": "keyword" if (keywords or description) else "off",
    })
    return gated


def _profile_defaults() -> dict[str, Any]:
    return {
        "keywords": [],
        "description": "",
        "aiEnabled": False,
        "aiKeywords": [],
        "aiSummary": "",
        "aiModel": None,
        "aiUpdatedAt": None,
        "aiError": None,
        "hasIntent": False,
        "mode": "off",
        "updatedAt": None,
    }


def _profile_from_row(row: RecommendationProfile | None) -> dict[str, Any]:
    if row is None:
        return _profile_defaults()
    try:
        keywords_raw = json.loads(row.keywords_json or "[]")
    except (TypeError, ValueError):
        keywords_raw = []
    try:
        ai_raw = json.loads(row.ai_keywords_json or "[]")
    except (TypeError, ValueError):
        ai_raw = []
    keywords = clean_profile_keywords(keywords_raw)
    ai_enabled = bool(row.ai_enabled)
    ai_keywords = clean_profile_keywords(ai_raw) if ai_enabled else []
    description = str(row.description or "").strip()
    has_intent = bool(keywords or description or ai_keywords)
    mode = "ai" if (ai_enabled and ai_keywords) else ("keyword" if (keywords or description) else "off")
    return {
        "keywords": keywords,
        "description": description,
        "aiEnabled": ai_enabled,
        "aiKeywords": ai_keywords,
        "aiSummary": str(row.ai_summary or "").strip(),
        "aiModel": row.ai_model,
        "aiUpdatedAt": row.ai_updated_at,
        "aiError": row.ai_error,
        "hasIntent": has_intent,
        "mode": mode,
        "updatedAt": row.updated_at,
    }


def _load_recommendation_profile(session: Any) -> dict[str, Any]:
    return _profile_from_row(session.get(RecommendationProfile, RECOMMENDATION_PROFILE_ID))


def _load_effective_profile(session: Any) -> dict[str, Any]:
    return effective_profile(
        _load_recommendation_profile(session),
        _get_ai_features_session(session),
    )


def _validate_profile_input(
    keywords: Any,
    description: Any,
    ai_enabled: Any,
) -> tuple[list[str], str, bool]:
    if keywords is None:
        raw_keywords: list[Any] = []
    elif isinstance(keywords, list):
        raw_keywords = keywords
    else:
        raise ValueError("keywords 必须是字符串列表")
    cleaned: list[str] = []
    seen: set[str] = set()
    for raw in raw_keywords:
        if not isinstance(raw, str):
            raise ValueError("关键词必须是文本")
        text = " ".join(raw.split()).strip()
        if not text:
            continue
        if len(text) > MAX_KEYWORD_LENGTH:
            raise ValueError(f"单个关键词不能超过 {MAX_KEYWORD_LENGTH} 个字符")
        key = normalize(text)
        if key in seen:
            continue
        seen.add(key)
        cleaned.append(text)
    if len(cleaned) > MAX_PROFILE_KEYWORDS:
        raise ValueError(f"关键词最多 {MAX_PROFILE_KEYWORDS} 个")
    if not isinstance(description, str):
        raise ValueError("描述必须是文本")
    desc = description.strip()
    if len(desc) > MAX_DESCRIPTION_LENGTH:
        raise ValueError(f"描述不能超过 {MAX_DESCRIPTION_LENGTH} 个字符")
    enabled = bool(ai_enabled)
    if enabled and not cleaned and not desc:
        raise ValueError("启用 AI 辅助推荐前请填写关键词或描述")
    return cleaned, desc, enabled


def _archive_public(row: RatingArchive) -> dict[str, Any]:
    try:
        raw = json.loads(row.ratings_json or "{}")
    except (TypeError, ValueError):
        raw = {}
    ratings: dict[str, int] = {}
    if isinstance(raw, dict):
        for paper_id, value in raw.items():
            if isinstance(paper_id, str) and isinstance(value, int) and not isinstance(value, bool) and 1 <= value <= 5:
                ratings[paper_id] = value
    values = list(ratings.values())
    return {
        "id": row.id,
        "label": row.label,
        "source": row.source,
        "createdAt": row.created_at,
        "count": len(values) if values else int(row.count or 0),
        "stats": {
            "positive": sum(1 for value in values if value >= 4),
            "negative": sum(1 for value in values if value <= 2),
            "neutral": sum(1 for value in values if value == 3),
        },
        "ratings": ratings,
    }


def _load_archives(session: Any) -> list[dict[str, Any]]:
    rows = session.scalars(
        select(RatingArchive).order_by(RatingArchive.created_at.desc(), RatingArchive.id.desc())
    ).all()
    return [_archive_public(row) for row in rows]


def _archive_label(label: Any) -> str:
    if label is None:
        label = ""
    if not isinstance(label, str):
        raise ValueError("档案名称必须是文本")
    text = " ".join(label.split()).strip()
    if len(text) > 80:
        raise ValueError("档案名称不能超过 80 个字符")
    if text:
        return text
    local_now = dt.datetime.now(dt.timezone(dt.timedelta(hours=8)))
    return "评分档案 " + local_now.strftime("%Y-%m-%d %H:%M")


def _create_archive_row(
    session: Any,
    ratings: dict[str, int],
    *,
    label: Any = None,
    source: str = "manual",
) -> RatingArchive:
    if source not in ARCHIVE_SOURCES:
        raise ValueError("不支持的归档来源")
    clean = {
        paper_id: int(rating)
        for paper_id, rating in ratings.items()
        if isinstance(paper_id, str)
        and isinstance(rating, int)
        and not isinstance(rating, bool)
        and 1 <= rating <= 5
    }
    if not clean:
        raise ValueError("当前没有可归档的评分")
    row = RatingArchive(
        id="arch-" + uuid.uuid4().hex[:12],
        label=_archive_label(label),
        source=source,
        count=len(clean),
        created_at=utc_now(),
        ratings_json=json.dumps(clean, ensure_ascii=False),
    )
    session.add(row)
    return row


def paper_pool_day(paper: dict[str, Any]) -> str:
    """Canonical pool day for a paper (same day used by the paper pool and daily picks)."""
    return str(paper.get("collectedDate") or paper.get("runDate") or "")


def papers_for_pool_day(papers: list[dict[str, Any]], day: str) -> list[dict[str, Any]]:
    """Every paper in the paper pool for one day, regardless of poolOnly or rating."""
    return [paper for paper in papers if paper_pool_day(paper) == day]


def list_pool_days(papers: list[dict[str, Any]]) -> list[str]:
    return sorted({paper_pool_day(paper) for paper in papers if paper_pool_day(paper)}, reverse=True)


def _select_daily_ids(
    papers: list[dict[str, Any]],
    pool: list[dict[str, Any]],
    ratings: dict[str, int],
    profile: dict[str, Any],
    size: int,
) -> list[str]:
    model = RecommendationModel(papers)
    scores = model.recommend(ratings, profile).get("scores", {})
    order = {paper["id"]: index for index, paper in enumerate(papers)}
    selected = sorted(
        pool,
        key=lambda paper: (
            -(scores.get(paper["id"], {}).get("score") or 0.0),
            order.get(paper["id"], 0),
        ),
    )
    return [paper["id"] for paper in selected[:size]]


def get_state(db_path: str | Path | None = None) -> dict[str, Any]:
    """Return the complete state consumed by the API and frontend."""
    with open_session(db_path) as session:
        meta = {row.key: row.value for row in session.scalars(select(Meta)).all()}
        runs = load_runs(session)
        if runs:
            meta["latestRun"] = runs[0]["date"]
        journals = load_journals(session)
        papers = load_papers(session)
        ratings, feedback_updated = load_ratings(session)

        profile = _load_recommendation_profile(session)
        features = _get_ai_features_session(session)
        effective = effective_profile(profile, features)
        model = RecommendationModel(papers)
        recommendation = model.recommend(ratings, effective)
        hints = model.collection_hints(ratings, effective)

        daily_saved = load_daily_recommendations(session)
        daily_pool_ids: dict[str, list[str]] = {}
        for paper in papers:
            daily_pool_ids.setdefault(paper_pool_day(paper), []).append(paper["id"])
        daily_recommendations: list[dict[str, Any]] = []
        for day in sorted(daily_pool_ids, reverse=True):
            saved = daily_saved.get(day)
            recommended_ids = saved["recommendedIds"] if saved else None
            daily_recommendations.append({
                "date": day,
                "poolCount": len(daily_pool_ids[day]),
                "poolIds": daily_pool_ids[day],
                "recommendedIds": recommended_ids,
                "createdAt": saved["createdAt"] if saved else None,
                "completed": bool(
                    recommended_ids is not None
                    and all(paper_id in ratings for paper_id in recommended_ids)
                ),
            })

        favorites = load_favorites(session)
        favorite_ids = {item["paperId"] for item in favorites}
        unseen_count = sum(
            1 for paper in papers
            if paper["id"] not in ratings and paper["id"] not in favorite_ids
        )
        setting = session.get(AppSetting, AI_SETTING_KEY)
        ai_configured = bool(setting and setting.value)
        return {
            "meta": meta,
            "journals": journals,
            "runs": runs,
            "papers": papers,
            "feedback": {
                "ratings": ratings,
                "updatedAt": feedback_updated,
                "ratingsLabels": {str(k): v for k, v in RATING_LABELS.items()},
                "archives": _load_archives(session),
            },
            "recommendation": recommendation,
            "recommendationProfile": profile,
            "aiFeatures": features,
            "hints": hints,
            "dailyRecommendations": daily_recommendations,
            "favorites": favorites,
            "aiConfigured": ai_configured,
            "localPdfs": pdfstore.local_pdfs_state(db_path),
            "pool": {
                "total": len(papers),
                "daily": sum(1 for paper in papers if not paper.get("poolOnly")),
                "expanded": sum(1 for paper in papers if paper.get("poolOnly")),
                "unseen": unseen_count,
                "favorites": len(favorites),
            },
            "db": {
                "path": str(db_path_from(db_path)),
                "engine": "sqlite",
                "papers": len(papers),
                "dailyPapers": sum(1 for paper in papers if not paper.get("poolOnly")),
                "poolOnly": sum(1 for paper in papers if paper.get("poolOnly")),
                "runs": len(runs),
                "feedback": len(ratings),
                "favorites": len(favorites),
            },
        }

def ensure_daily_recommendation(
    recommend_date: str,
    size: int = 20,
    db_path: str | Path | None = None,
    *,
    full_state: bool = True,
) -> dict[str, Any]:
    """Create a daily recommendation snapshot once; existing rows are reused."""
    if not isinstance(recommend_date, str) or not re.fullmatch(r"\d{4}-\d{2}-\d{2}", recommend_date):
        raise ValueError("推荐日期必须为 YYYY-MM-DD")
    if isinstance(size, bool) or not isinstance(size, int) or not (1 <= size <= 100):
        raise ValueError("每日推荐数量必须是 1–100 的整数")
    with open_session(db_path) as session:
        papers = load_papers(session)
        pool = papers_for_pool_day(papers, recommend_date)
        if not pool:
            raise ValueError("该日期没有采集到论文")
        existing = session.get(DailyRecommendation, recommend_date)
        if existing is not None:
            existing_ids = json.loads(existing.recommended_json)
            if full_state:
                state = get_state(db_path)
                state.update({
                    "created": False,
                    "date": recommend_date,
                    "recommendedIds": existing_ids,
                })
                return state
            ratings, _ = load_ratings(session)
            return {
                "created": False,
                "date": recommend_date,
                "recommendedIds": existing_ids,
                "completed": bool(existing_ids) and all(pid in ratings for pid in existing_ids),
            }
        ratings, _ = load_ratings(session)
        profile = _load_effective_profile(session)
        selected_ids = _select_daily_ids(papers, pool, ratings, profile, size)
        session.add(DailyRecommendation(
            recommend_date=recommend_date,
            created_at=utc_now(),
            pool_count=len(pool),
            target_size=len(selected_ids),
            recommended_json=json.dumps(selected_ids, ensure_ascii=False),
        ))
        session.commit()
        if not full_state:
            return {
                "created": True,
                "date": recommend_date,
                "recommendedIds": selected_ids,
                "completed": False,
            }
        state = get_state(db_path)
        state.update({
            "created": True,
            "date": recommend_date,
            "recommendedIds": selected_ids,
        })
        return state


def rebuild_daily_recommendation(
    recommend_date: str,
    size: int = 20,
    db_path: str | Path | None = None,
    *,
    full_state: bool = True,
) -> dict[str, Any]:
    """Refresh a not-yet-completed snapshot with the latest preferences.

    Completed snapshots are frozen: the reader has already rated the whole
    list and its grouping/order must not change.
    """
    if not isinstance(recommend_date, str) or not re.fullmatch(r"\d{4}-\d{2}-\d{2}", recommend_date):
        raise ValueError("推荐日期必须为 YYYY-MM-DD")
    if isinstance(size, bool) or not isinstance(size, int) or not (1 <= size <= 100):
        raise ValueError("每日推荐数量必须是 1–100 的整数")
    with open_session(db_path) as session:
        papers = load_papers(session)
        pool = papers_for_pool_day(papers, recommend_date)
        if not pool:
            raise ValueError("该日期没有采集到论文")
        ratings, _ = load_ratings(session)
        existing = session.get(DailyRecommendation, recommend_date)
        if existing is not None:
            existing_ids = json.loads(existing.recommended_json)
            if existing_ids and all(paper_id in ratings for paper_id in existing_ids):
                if not full_state:
                    return {
                        "created": False,
                        "rebuilt": False,
                        "date": recommend_date,
                        "recommendedIds": existing_ids,
                        "completed": True,
                    }
                state = get_state(db_path)
                state.update({
                    "created": False,
                    "rebuilt": False,
                    "date": recommend_date,
                    "recommendedIds": existing_ids,
                })
                return state
            session.delete(existing)
            session.flush()
        profile = _load_effective_profile(session)
        selected_ids = _select_daily_ids(papers, pool, ratings, profile, size)
        session.add(DailyRecommendation(
            recommend_date=recommend_date,
            created_at=utc_now(),
            pool_count=len(pool),
            target_size=len(selected_ids),
            recommended_json=json.dumps(selected_ids, ensure_ascii=False),
        ))
        session.commit()
        if not full_state:
            return {
                "created": True,
                "rebuilt": True,
                "date": recommend_date,
                "recommendedIds": selected_ids,
                "completed": False,
            }
        state = get_state(db_path)
        state.update({
            "created": True,
            "rebuilt": True,
            "date": recommend_date,
            "recommendedIds": selected_ids,
        })
        return state


def set_feedback(
    paper_id: str,
    rating: int | None,
    db_path: str | Path | None = None,
    *,
    full_state: bool = True,
) -> dict[str, Any]:
    """Save or cancel one paper's rating (``None`` removes it)."""
    saved_rating: int | None = None
    with open_session(db_path) as session:
        if session.get(Paper, paper_id) is None:
            raise ValueError(f"未知的论文 id：{paper_id!r}")
        feedback = session.get(Feedback, paper_id)
        if rating is None:
            if feedback is not None:
                session.delete(feedback)
        else:
            if isinstance(rating, bool):
                raise ValueError("rating 必须是 1–5 的整数")
            try:
                numeric = int(rating)
            except (TypeError, ValueError) as exc:
                raise ValueError("rating 必须是 1–5 的整数") from exc
            if numeric != rating and str(numeric) != str(rating):
                raise ValueError("rating 必须是 1–5 的整数")
            if numeric < 1 or numeric > 5:
                raise ValueError("rating 必须是 1–5 的整数")
            now = utc_now()
            if feedback is None:
                session.add(Feedback(paper_id=paper_id, rating=numeric, updated_at=now))
            else:
                feedback.rating = numeric
                feedback.updated_at = now
            saved_rating = numeric
        session.commit()
    if not full_state:
        return {"paperId": paper_id, "rating": saved_rating}
    return get_state(db_path)


def set_feedback_many(
    ratings: dict[str, Any],
    db_path: str | Path | None = None,
    replace: bool = True,
    *,
    full_state: bool = True,
) -> dict[str, Any]:
    """Import many ratings (API bulk restore). Invalid entries are skipped."""
    if not isinstance(ratings, dict):
        raise ValueError("ratings 必须是对象")
    with open_session(db_path) as session:
        known = set(session.scalars(select(Paper.id)).all())
        clean: dict[str, int] = {}
        for paper_id, raw in ratings.items():
            if paper_id not in known or isinstance(raw, bool):
                continue
            try:
                numeric = int(raw)
            except (TypeError, ValueError):
                continue
            if (numeric != raw and str(numeric) != str(raw)) or not (1 <= numeric <= 5):
                continue
            clean[paper_id] = numeric
        now = utc_now()
        if replace:
            session.execute(delete(Feedback))
        for paper_id, rating in clean.items():
            feedback = session.get(Feedback, paper_id)
            if feedback is None:
                session.add(Feedback(paper_id=paper_id, rating=rating, updated_at=now))
            else:
                feedback.rating = rating
                feedback.updated_at = now
        session.commit()
    if not full_state:
        return {"updated": len(clean)}
    return get_state(db_path)


def clear_feedback(
    db_path: str | Path | None = None,
    *,
    full_state: bool = True,
) -> dict[str, Any]:
    """Clear active ratings only after archiving them (no silent history loss)."""
    archived_public: dict[str, Any] | None = None
    with open_session(db_path) as session:
        ratings, _ = load_ratings(session)
        if ratings:
            row = _create_archive_row(session, ratings, source="reset")
            session.flush()
            archived_public = _archive_public(row)
        session.execute(delete(Feedback))
        session.commit()
    if not full_state:
        return {"archive": archived_public}
    state = get_state(db_path)
    if archived_public is not None:
        state["archive"] = archived_public
    return state


def archive_feedback(
    label: Any = None,
    db_path: str | Path | None = None,
    *,
    clear: bool = True,
    source: str = "manual",
    full_state: bool = True,
) -> dict[str, Any]:
    """Snapshot current ratings into a restorable archive (optionally clearing active ones)."""
    with open_session(db_path) as session:
        ratings, _ = load_ratings(session)
        if not ratings:
            raise ValueError("当前没有可归档的评分")
        row = _create_archive_row(session, ratings, label=label, source=source)
        session.flush()
        public = _archive_public(row)
        if clear:
            session.execute(delete(Feedback))
        session.commit()
    if not full_state:
        return {"archive": public}
    state = get_state(db_path)
    state["archive"] = public
    return state


def list_feedback_archives(db_path: str | Path | None = None) -> list[dict[str, Any]]:
    with open_session(db_path) as session:
        return _load_archives(session)


def restore_feedback_archive(
    archive_id: str,
    db_path: str | Path | None = None,
    *,
    full_state: bool = True,
) -> dict[str, Any]:
    """Re-enable an archive's ratings; any different active ratings are archived first."""
    if not isinstance(archive_id, str) or not archive_id.strip():
        raise ValueError("缺少评分档案 id")
    with open_session(db_path) as session:
        row = session.get(RatingArchive, archive_id.strip())
        if row is None:
            raise ValueError("评分档案不存在")
        try:
            stored = json.loads(row.ratings_json or "{}")
        except (TypeError, ValueError):
            stored = {}
        known_ids = set(session.scalars(select(Paper.id)).all())
        clean: dict[str, int] = {}
        if isinstance(stored, dict):
            for paper_id, value in stored.items():
                if paper_id not in known_ids or isinstance(value, bool):
                    continue
                if isinstance(value, int) and 1 <= value <= 5:
                    clean[paper_id] = value
        if not clean:
            raise ValueError("该评分档案没有可恢复的有效评分")
        restored_public = _archive_public(row)
        current, _ = load_ratings(session)
        archived_current_public: dict[str, Any] | None = None
        if current and current != clean:
            auto_row = _create_archive_row(
                session, current, label="启用前自动归档", source="auto",
            )
            session.flush()
            archived_current_public = _archive_public(auto_row)
        if current != clean:
            session.execute(delete(Feedback))
            now = utc_now()
            for paper_id, rating in clean.items():
                session.add(Feedback(paper_id=paper_id, rating=rating, updated_at=now))
        session.commit()
    if not full_state:
        return {
            "restoredArchive": restored_public,
            "archivedCurrent": archived_current_public,
        }
    state = get_state(db_path)
    state["restoredArchive"] = restored_public
    state["archivedCurrent"] = archived_current_public
    return state


def delete_feedback_archive(
    archive_id: str,
    db_path: str | Path | None = None,
    *,
    full_state: bool = True,
) -> dict[str, Any]:
    if not isinstance(archive_id, str) or not archive_id.strip():
        raise ValueError("缺少评分档案 id")
    with open_session(db_path) as session:
        row = session.get(RatingArchive, archive_id.strip())
        if row is None:
            raise ValueError("评分档案不存在")
        session.delete(row)
        session.commit()
    if not full_state:
        return {"deletedId": archive_id.strip()}
    return get_state(db_path)


def get_recommendation_profile(db_path: str | Path | None = None) -> dict[str, Any]:
    with open_session(db_path) as session:
        return _load_recommendation_profile(session)


def set_recommendation_profile(
    keywords: Any,
    description: Any,
    ai_enabled: Any,
    db_path: str | Path | None = None,
) -> dict[str, Any]:
    cleaned, desc, enabled = _validate_profile_input(keywords, description, ai_enabled)
    now = utc_now()
    with open_session(db_path) as session:
        row = session.get(RecommendationProfile, RECOMMENDATION_PROFILE_ID)
        if row is None:
            row = RecommendationProfile(id=RECOMMENDATION_PROFILE_ID)
            session.add(row)
        row.keywords_json = json.dumps(cleaned, ensure_ascii=False)
        row.description = desc
        row.ai_enabled = enabled
        # Derived AI terms are cleared until a fresh analysis succeeds (never stale).
        row.ai_keywords_json = "[]"
        row.ai_summary = ""
        row.ai_model = None
        row.ai_updated_at = None
        row.ai_error = None
        row.updated_at = now
        session.commit()
    return get_recommendation_profile(db_path)


def set_recommendation_profile_ai(
    ai_keywords: Any,
    summary: Any,
    model: Any,
    db_path: str | Path | None = None,
) -> dict[str, Any]:
    keywords = clean_profile_keywords(ai_keywords)
    summary_text = str(summary or "").strip()[:300]
    model_name = str(model or "").strip()[:200] or None
    now = utc_now()
    with open_session(db_path) as session:
        row = session.get(RecommendationProfile, RECOMMENDATION_PROFILE_ID)
        if row is None:
            row = RecommendationProfile(id=RECOMMENDATION_PROFILE_ID)
            session.add(row)
        row.ai_keywords_json = json.dumps(keywords, ensure_ascii=False)
        row.ai_summary = summary_text
        row.ai_model = model_name
        row.ai_updated_at = now
        row.ai_error = None
        row.updated_at = now
        session.commit()
    return get_recommendation_profile(db_path)


def set_recommendation_profile_ai_error(
    message: str,
    db_path: str | Path | None = None,
) -> dict[str, Any]:
    safe_message = str(message or "AI 解析失败").strip()[:300]
    now = utc_now()
    with open_session(db_path) as session:
        row = session.get(RecommendationProfile, RECOMMENDATION_PROFILE_ID)
        if row is None:
            row = RecommendationProfile(id=RECOMMENDATION_PROFILE_ID)
            session.add(row)
        row.ai_keywords_json = "[]"
        row.ai_summary = ""
        row.ai_model = None
        row.ai_updated_at = None
        row.ai_error = safe_message
        row.updated_at = now
        session.commit()
    return get_recommendation_profile(db_path)


def get_collection_hints(db_path: str | Path | None = None) -> dict[str, Any]:
    """Build collection hints from papers/ratings/profile without full state."""
    with open_session(db_path) as session:
        papers = load_papers(session)
        ratings, _ = load_ratings(session)
        profile = _load_effective_profile(session)
        latest_run = session.scalar(
            select(Run.date).order_by(Run.date.desc()).limit(1)
        )
    model = RecommendationModel(papers)
    hints = model.collection_hints(ratings, profile)
    hints["generatedAt"] = utc_now()
    hints["sourceDb"] = str(db_path_from(db_path))
    hints["latestRun"] = latest_run
    return hints


def set_favorite(
    paper_id: str,
    favorite: bool,
    db_path: str | Path | None = None,
    *,
    full_state: bool = True,
) -> dict[str, Any]:
    record: dict[str, Any] | None = None
    with open_session(db_path) as session:
        if session.get(Paper, paper_id) is None:
            raise ValueError(f"未知的论文 id：{paper_id!r}")
        row = session.get(Favorite, paper_id)
        if favorite:
            now = utc_now()
            if row is None:
                row = Favorite(
                    paper_id=paper_id, folder="待精读", note="", created_at=now, updated_at=now,
                )
                session.add(row)
            else:
                row.updated_at = now
        elif row is not None:
            session.delete(row)
            row = None
        session.commit()
        if row is not None:
            record = {
                "paperId": row.paper_id,
                "folder": row.folder,
                "note": row.note,
                "createdAt": row.created_at,
                "updatedAt": row.updated_at,
            }
    if not full_state:
        return {"paperId": paper_id, "favorite": favorite, "favoriteRecord": record}
    return get_state(db_path)


def set_favorite_note(
    paper_id: str,
    note: str,
    db_path: str | Path | None = None,
    *,
    full_state: bool = True,
) -> dict[str, Any]:
    if not isinstance(note, str) or len(note) > 10000:
        raise ValueError("笔记必须是最多 10000 字符的文本")
    record: dict[str, Any] | None = None
    with open_session(db_path) as session:
        favorite = session.get(Favorite, paper_id)
        if favorite is None:
            raise ValueError("只能给收藏夹中的论文保存笔记")
        favorite.note = note.strip()
        favorite.updated_at = utc_now()
        session.commit()
        record = {
            "paperId": favorite.paper_id,
            "folder": favorite.folder,
            "note": favorite.note,
            "createdAt": favorite.created_at,
            "updatedAt": favorite.updated_at,
        }
    if not full_state:
        return {"paperId": paper_id, "favoriteRecord": record}
    return get_state(db_path)


def get_paper_pdf_info(paper_id: str, db_path: str | Path | None = None) -> dict[str, Any]:
    with open_session(db_path) as session:
        paper = session.get(Paper, paper_id)
        if paper is None:
            raise ValueError(f"未知的论文 id：{paper_id!r}")
        return {
            "id": paper.id,
            "title": paper.title,
            "doi": paper.doi,
            "pdfUrl": paper.pdf_url,
            "oaUrl": paper.oa_url,
            "pdfCheckedAt": paper.pdf_checked_at,
        }


def set_pdf_cache(
    paper_id: str,
    pdf_url: str | None,
    oa_url: str | None,
    db_path: str | Path | None = None,
    *,
    full_state: bool = True,
) -> dict[str, Any]:
    with open_session(db_path) as session:
        paper = session.get(Paper, paper_id)
        if paper is None:
            raise ValueError(f"未知的论文 id：{paper_id!r}")
        now = utc_now()
        paper.pdf_url = pdf_url
        paper.oa_url = oa_url
        paper.pdf_checked_at = now
        session.commit()
    if not full_state:
        return {
            "paperId": paper_id,
            "pdfUrl": pdf_url,
            "oaUrl": oa_url,
            "pdfCheckedAt": now,
        }
    return get_state(db_path)


def get_api_key(db_path: str | Path | None = None) -> str | None:
    with open_session(db_path) as session:
        setting = session.get(AppSetting, AI_SETTING_KEY)
        value = (setting.value if setting else "").strip()
        return value or None


def set_api_key(api_key: str | None, db_path: str | Path | None = None) -> None:
    with open_session(db_path) as session:
        setting = session.get(AppSetting, AI_SETTING_KEY)
        if api_key and api_key.strip():
            if setting is None:
                session.add(AppSetting(key=AI_SETTING_KEY, value=api_key.strip()))
            else:
                setting.value = api_key.strip()
        elif setting is not None:
            session.delete(setting)
        session.commit()


def get_ai_settings_public(db_path: str | Path | None = None) -> dict[str, Any]:
    key = get_api_key(db_path)
    hint = ""
    if key:
        hint = f"…{key[-4:]}" if len(key) >= 4 else "已配置"
    return {
        "configured": bool(key),
        "apiKeyHint": hint,
        "baseUrl": AI_BASE_URL,
        "model": AI_MODEL,
    }


def set_abstract_translation(
    paper_id: str,
    text: str,
    model: str,
    db_path: str | Path | None = None,
    *,
    full_state: bool = True,
) -> dict[str, Any]:
    if not isinstance(text, str) or not text.strip():
        raise ValueError("译文不能为空")
    now = utc_now()
    with open_session(db_path) as session:
        paper = session.get(Paper, paper_id)
        if paper is None:
            raise ValueError(f"未知的论文 id：{paper_id!r}")
        paper.abstract_zh = text.strip()
        paper.translated_at = now
        paper.translation_model = model
        session.commit()
    if not full_state:
        return {
            "paperId": paper_id,
            "abstractZh": text.strip(),
            "translatedAt": now,
            "translationModel": model,
        }
    return get_state(db_path)


def get_paper_abstract_source(
    paper_id: str,
    db_path: str | Path | None = None,
) -> dict[str, Any] | None:
    """Return only fields needed for on-demand abstract translation."""
    with open_session(db_path) as session:
        paper = session.get(Paper, paper_id)
        if paper is None:
            return None
        return {
            "id": paper.id,
            "abstract": paper.abstract or "",
            "abstractZh": paper.abstract_zh or "",
            "translationModel": paper.translation_model or "",
        }


def get_insight_source(paper_id: str, db_path: str | Path | None = None) -> dict[str, Any] | None:
    """Return only title, existing insight fields and cache metadata (not the abstract)."""
    with open_session(db_path) as session:
        paper = session.get(Paper, paper_id)
        if paper is None:
            return None
        insight = session.get(PaperInsight, paper_id)
        return {
            "id": paper.id,
            "title": paper.title,
            "method": paper.method or "",
            "contribution": paper.contribution or "",
            "insightModel": (insight.model if insight is not None else "") or "",
        }


def set_generated_insight(
    paper_id: str,
    field: str,
    text: str,
    model: str,
    db_path: str | Path | None = None,
) -> dict[str, Any]:
    """Persist an on-demand AI insight into the existing paper field and return its cache metadata."""
    if field not in ("method", "contribution"):
        raise ValueError("不支持的解读字段")
    if not isinstance(text, str) or not text.strip():
        raise ValueError("生成内容不能为空")
    with open_session(db_path) as session:
        paper = session.get(Paper, paper_id)
        if paper is None:
            raise ValueError(f"未知的论文 id：{paper_id!r}")
        now = utc_now()
        setattr(paper, field, text.strip())
        insight = session.get(PaperInsight, paper_id)
        if insight is None:
            insight = PaperInsight(paper_id=paper_id)
            session.add(insight)
        if field == "method":
            insight.method_generated_at = now
        else:
            insight.contribution_generated_at = now
        insight.model = model
        session.commit()
        return {"text": text.strip(), "model": model, "generatedAt": now}


def repair_abstract_markup(db_path: str | Path | None = None) -> int:
    """Clean HTML/JATS tags and entities from stored abstracts and cached translations.

    Older Europe PMC rows stored raw inline markup. This startup repair is
    idempotent and only writes fields whose text actually changes; timestamps,
    ratings, favorites, PDF state and AI fields are left untouched. Returns the
    number of changed abstract fields.
    """
    from dailypaper.collector.normalize import html_to_text

    with open_session(db_path) as session:
        rows = session.scalars(
            select(Paper).where(
                or_(
                    Paper.abstract.contains("<", autoescape=True),
                    Paper.abstract.contains("&", autoescape=True),
                    Paper.abstract_zh.contains("<", autoescape=True),
                    Paper.abstract_zh.contains("&", autoescape=True),
                )
            )
        ).all()
        changed = 0
        for paper in rows:
            for field in ("abstract", "abstract_zh"):
                value = getattr(paper, field)
                if not value or ("<" not in value and "&" not in value):
                    continue
                cleaned = html_to_text(value)
                if cleaned != value:
                    setattr(paper, field, cleaned)
                    changed += 1
        if changed:
            session.commit()
    return changed
