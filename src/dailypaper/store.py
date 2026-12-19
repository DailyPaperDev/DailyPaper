"""Application store built on SQLAlchemy ORM sessions.

The module owns the application state: content rows, daily recommendation
snapshots and private reader data. All database access goes through ORM
models and session queries; no SQL strings are assembled here.
"""

from __future__ import annotations

import json
import re
from pathlib import Path
from typing import Any

from sqlalchemy import delete, select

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
from dailypaper.recommend import RATING_LABELS, RecommendationModel

AI_SETTING_KEY = "opencode_go_api_key"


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

        model = RecommendationModel(papers)
        recommendation = model.recommend(ratings)
        hints = model.collection_hints(ratings)

        daily_saved = load_daily_recommendations(session)
        daily_pool_ids: dict[str, list[str]] = {}
        for paper in papers:
            daily_pool_ids.setdefault(paper["collectedDate"], []).append(paper["id"])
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
            },
            "recommendation": recommendation,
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
) -> dict[str, Any]:
    """Create a daily recommendation snapshot once; existing rows are reused."""
    if not isinstance(recommend_date, str) or not re.fullmatch(r"\d{4}-\d{2}-\d{2}", recommend_date):
        raise ValueError("推荐日期必须为 YYYY-MM-DD")
    if isinstance(size, bool) or not isinstance(size, int) or not (1 <= size <= 100):
        raise ValueError("每日推荐数量必须是 1–100 的整数")
    with open_session(db_path) as session:
        papers = load_papers(session)
        pool = [paper for paper in papers if paper.get("collectedDate") == recommend_date]
        if not pool:
            raise ValueError("该日期没有采集到论文")
        existing = session.get(DailyRecommendation, recommend_date)
        if existing is not None:
            state = get_state(db_path)
            state.update({
                "created": False,
                "date": recommend_date,
                "recommendedIds": json.loads(existing.recommended_json),
            })
            return state
        ratings, _ = load_ratings(session)
        model = RecommendationModel(papers)
        scores = model.recommend(ratings).get("scores", {})
        order = {paper["id"]: index for index, paper in enumerate(papers)}
        pool.sort(
            key=lambda paper: (
                -(scores.get(paper["id"], {}).get("score") or 0.0),
                order[paper["id"]],
            )
        )
        selected = pool[:size]
        selected_ids = [paper["id"] for paper in selected]
        session.add(DailyRecommendation(
            recommend_date=recommend_date,
            created_at=utc_now(),
            pool_count=len(pool),
            target_size=len(selected),
            recommended_json=json.dumps(selected_ids, ensure_ascii=False),
        ))
        session.commit()
        state = get_state(db_path)
        state.update({
            "created": True,
            "date": recommend_date,
            "recommendedIds": selected_ids,
        })
        return state


def set_feedback(paper_id: str, rating: int | None, db_path: str | Path | None = None) -> dict[str, Any]:
    """Save or cancel one paper's rating (``None`` removes it)."""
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
        session.commit()
    return get_state(db_path)


def set_feedback_many(
    ratings: dict[str, Any],
    db_path: str | Path | None = None,
    replace: bool = True,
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
    return get_state(db_path)


def clear_feedback(db_path: str | Path | None = None) -> dict[str, Any]:
    with open_session(db_path) as session:
        session.execute(delete(Feedback))
        session.commit()
    return get_state(db_path)


def get_collection_hints(db_path: str | Path | None = None) -> dict[str, Any]:
    state = get_state(db_path)
    hints = state["hints"]
    hints["generatedAt"] = utc_now()
    hints["sourceDb"] = state["db"]["path"]
    hints["latestRun"] = state["meta"].get("latestRun")
    return hints


def set_favorite(paper_id: str, favorite: bool, db_path: str | Path | None = None) -> dict[str, Any]:
    with open_session(db_path) as session:
        if session.get(Paper, paper_id) is None:
            raise ValueError(f"未知的论文 id：{paper_id!r}")
        row = session.get(Favorite, paper_id)
        if favorite:
            now = utc_now()
            if row is None:
                session.add(Favorite(
                    paper_id=paper_id, folder="待精读", note="", created_at=now, updated_at=now,
                ))
            else:
                row.updated_at = now
        elif row is not None:
            session.delete(row)
        session.commit()
    return get_state(db_path)


def set_favorite_note(paper_id: str, note: str, db_path: str | Path | None = None) -> dict[str, Any]:
    if not isinstance(note, str) or len(note) > 10000:
        raise ValueError("笔记必须是最多 10000 字符的文本")
    with open_session(db_path) as session:
        favorite = session.get(Favorite, paper_id)
        if favorite is None:
            raise ValueError("只能给收藏夹中的论文保存笔记")
        favorite.note = note.strip()
        favorite.updated_at = utc_now()
        session.commit()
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
) -> dict[str, Any]:
    with open_session(db_path) as session:
        paper = session.get(Paper, paper_id)
        if paper is None:
            raise ValueError(f"未知的论文 id：{paper_id!r}")
        paper.pdf_url = pdf_url
        paper.oa_url = oa_url
        paper.pdf_checked_at = utc_now()
        session.commit()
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
) -> dict[str, Any]:
    if not isinstance(text, str) or not text.strip():
        raise ValueError("译文不能为空")
    with open_session(db_path) as session:
        paper = session.get(Paper, paper_id)
        if paper is None:
            raise ValueError(f"未知的论文 id：{paper_id!r}")
        paper.abstract_zh = text.strip()
        paper.translated_at = utc_now()
        paper.translation_model = model
        session.commit()
    return get_state(db_path)


def get_insight_source(paper_id: str, db_path: str | Path | None = None) -> dict[str, Any] | None:
    """Return only the fields needed to generate a methods/contribution insight."""
    with open_session(db_path) as session:
        paper = session.get(Paper, paper_id)
        if paper is None:
            return None
        insight = session.get(PaperInsight, paper_id)
        return {
            "id": paper.id,
            "title": paper.title,
            "abstract": paper.abstract or "",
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
