#!/usr/bin/env python3
"""论文推荐系统本地 API：FastAPI + SQLite + pydantic-ai（仅监听本机回环地址）。"""

from __future__ import annotations

import asyncio
import json
import re
import sys
import traceback
from pathlib import Path
from typing import Any

from fastapi import FastAPI, HTTPException, Request
from fastapi.exceptions import RequestValidationError
from fastapi.responses import FileResponse, HTMLResponse, JSONResponse, Response
from fastapi.staticfiles import StaticFiles
from pydantic import BaseModel
from starlette.exceptions import HTTPException as StarletteHTTPException

from sqlalchemy import func, select

from dailypaper import pdf, store
from dailypaper.ai import translate_abstract
from dailypaper.config import AI_BASE_URL, AI_MODEL, CONTENT_PATH, FRONTEND_DIR
from dailypaper.db import Paper, open_session
from dailypaper.recommend import RATING_LABELS


class FeedbackIn(BaseModel):
    paperId: str
    rating: int | None = None


class FeedbackBulkIn(BaseModel):
    ratings: dict[str, Any]
    replace: bool = True


class DailyRecommendationIn(BaseModel):
    date: str


class FavoriteIn(BaseModel):
    paperId: str
    favorite: bool


class NoteIn(BaseModel):
    paperId: str
    note: str


class PaperIdIn(BaseModel):
    paperId: str


class ApiSettingsIn(BaseModel):
    apiKey: str | None = None
    clear: bool = False


def _clean_paper_id(value: str) -> str:
    paper_id = (value or "").strip()
    if not paper_id:
        raise HTTPException(status_code=400, detail="paperId 必须是非空字符串")
    return paper_id


def create_app(db_path: Path, web_dir: Path = FRONTEND_DIR) -> FastAPI:
    db_path = db_path.resolve()
    web_dir = web_dir.resolve()
    app = FastAPI(title="DailyPaper API", version="0.4.0", docs_url="/api/docs", redoc_url=None)
    app.state.db_path = db_path
    app.state.web_dir = web_dir
    translation_locks: dict[str, asyncio.Lock] = {}

    @app.exception_handler(StarletteHTTPException)
    async def http_exception_handler(request: Request, exc: StarletteHTTPException) -> JSONResponse:
        return JSONResponse(status_code=exc.status_code, content={"ok": False, "error": str(exc.detail)})

    @app.exception_handler(RequestValidationError)
    async def validation_exception_handler(request: Request, exc: RequestValidationError) -> JSONResponse:
        return JSONResponse(status_code=422, content={"ok": False, "error": "请求参数格式不正确"})

    @app.exception_handler(Exception)
    async def unhandled_exception_handler(request: Request, exc: Exception) -> JSONResponse:
        traceback.print_exc()
        return JSONResponse(status_code=500, content={"ok": False, "error": f"服务器内部错误：{exc}"})

    # ---------- 本地静态界面 ----------
    assets_dir = web_dir / "assets"
    if assets_dir.is_dir():
        app.mount("/assets", StaticFiles(directory=str(assets_dir)), name="assets")

    def shell() -> HTMLResponse:
        index = web_dir / "index.html"
        if not index.is_file():
            raise HTTPException(status_code=500, detail="页面外壳尚未生成，请先运行 dailypaper build")
        return HTMLResponse(index.read_text(encoding="utf-8"), headers={"Cache-Control": "no-cache"})

    @app.get("/", response_class=HTMLResponse)
    def home_page() -> HTMLResponse:
        return shell()

    @app.get("/index.html", response_class=HTMLResponse)
    def index_page() -> HTMLResponse:
        return shell()

    @app.get("/{date}/", response_class=HTMLResponse)
    def dated_page(date: str) -> HTMLResponse:
        if not re.fullmatch(r"\d{4}-\d{2}-\d{2}", date):
            raise HTTPException(status_code=404, detail="页面不存在")
        return shell()

    # ---------- 健康、数据、偏好 ----------
    @app.get("/api/health")
    def health() -> dict[str, Any]:
        state = store.get_state(db_path)
        return {
            "ok": True,
            "service": "paper-radar-local",
            "time": store.utc_now(),
            "db": state["db"],
            "latestRun": state["meta"].get("latestRun"),
        }

    @app.get("/api/data")
    def data() -> dict[str, Any]:
        return store.get_state(db_path)

    @app.get("/api/collection-hints")
    def collection_hints() -> dict[str, Any]:
        return store.get_collection_hints(db_path)

    @app.get("/api/preferences/export")
    def export_preferences() -> Response:
        state = store.get_state(db_path)
        ratings = state["feedback"]["ratings"]
        items = []
        for paper in state["papers"]:
            rating = ratings.get(paper["id"])
            if rating is None:
                continue
            items.append({
                "id": paper["id"],
                "shortTitle": paper.get("shortTitle") or paper["title"][:40],
                "title": paper["title"],
                "doi": paper["doi"],
                "rating": rating,
                "label": RATING_LABELS.get(rating, ""),
            })
        payload = {
            "version": 1,
            "site": state["meta"].get("title", "DailyPaper"),
            "exportedAt": store.utc_now(),
            "ratings": ratings,
            "items": items,
        }
        body = json.dumps(payload, ensure_ascii=False, indent=2).encode("utf-8")
        return Response(
            content=body,
            media_type="application/json",
            headers={"Content-Disposition": 'attachment; filename="paper-radar-preferences.json"'},
        )

    @app.post("/api/feedback")
    def feedback(payload: FeedbackIn) -> dict[str, Any]:
        if "rating" not in payload.model_fields_set:
            raise HTTPException(status_code=400, detail="缺少 rating（1–5，或 null 表示取消）")
        rating = payload.rating
        if rating == 0:
            rating = None
        try:
            state = store.set_feedback(_clean_paper_id(payload.paperId), rating, db_path)
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from exc
        return {"ok": True, **state}

    @app.post("/api/feedback/bulk")
    def feedback_bulk(payload: FeedbackBulkIn) -> dict[str, Any]:
        try:
            state = store.set_feedback_many(payload.ratings, db_path, replace=payload.replace)
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from exc
        return {"ok": True, **state}

    @app.post("/api/feedback/reset")
    @app.post("/api/feedback/clear")
    def feedback_reset() -> dict[str, Any]:
        return {"ok": True, **store.clear_feedback(db_path)}

    # ---------- 每日推荐 ----------
    @app.post("/api/daily-recommendations/ensure")
    def daily_recommendation_ensure(payload: DailyRecommendationIn) -> dict[str, Any]:
        try:
            state = store.ensure_daily_recommendation(payload.date, db_path=db_path)
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from exc
        return {"ok": True, **state}

    # ---------- 收藏夹、笔记、PDF ----------
    @app.post("/api/favorites")
    def favorite_toggle(payload: FavoriteIn) -> dict[str, Any]:
        try:
            state = store.set_favorite(_clean_paper_id(payload.paperId), payload.favorite, db_path)
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from exc
        return {"ok": True, **state}

    @app.post("/api/favorites/note")
    def favorite_note(payload: NoteIn) -> dict[str, Any]:
        try:
            state = store.set_favorite_note(_clean_paper_id(payload.paperId), payload.note, db_path)
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from exc
        return {"ok": True, **state}

    @app.post("/api/favorites/pdf")
    def favorite_pdf(payload: PaperIdIn) -> dict[str, Any]:
        paper_id = _clean_paper_id(payload.paperId)
        try:
            info = store.get_paper_pdf_info(paper_id, db_path)
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from exc
        if info["pdfCheckedAt"]:
            found = bool(info["pdfUrl"] or info["oaUrl"])
            message = (
                "已找到 PDF" if info["pdfUrl"]
                else "已找到开放获取全文" if info["oaUrl"]
                else "未找到开放获取 PDF"
            )
            return {
                "ok": True, "found": found, "cached": True, "pdfUrl": info["pdfUrl"],
                "oaUrl": info["oaUrl"], "message": message,
            }
        result = pdf.lookup_open_access(info["doi"])
        if not result.get("ok"):
            raise HTTPException(status_code=503, detail=result.get("error") or "开放获取服务暂时不可用，请稍后重试")
        pdf_url = result.get("pdfUrl") if isinstance(result.get("pdfUrl"), str) else None
        oa_url = result.get("oaUrl") if isinstance(result.get("oaUrl"), str) else None
        state = store.set_pdf_cache(paper_id, pdf_url, oa_url, db_path)
        found = bool(pdf_url or oa_url)
        message = (
            "已找到 PDF" if pdf_url
            else "已找到开放获取全文" if oa_url
            else "未找到开放获取 PDF"
        )
        return {"ok": True, "found": found, "cached": False, "pdfUrl": pdf_url, "oaUrl": oa_url, "message": message, **state}

    # ---------- AI：API Key 配置与按需翻译 ----------
    @app.get("/api/ai/settings")
    def ai_settings() -> dict[str, Any]:
        return {"ok": True, **store.get_ai_settings_public(db_path)}

    @app.post("/api/ai/settings")
    def ai_settings_save(payload: ApiSettingsIn) -> dict[str, Any]:
        if payload.clear:
            store.set_api_key(None, db_path)
        elif payload.apiKey is not None:
            key = payload.apiKey.strip()
            if not key:
                raise HTTPException(status_code=400, detail="API Key 不能为空")
            if len(key) > 500:
                raise HTTPException(status_code=400, detail="API Key 过长")
            store.set_api_key(key, db_path)
        else:
            raise HTTPException(status_code=400, detail="缺少 apiKey；清空请传 clear=true")
        return {"ok": True, **store.get_ai_settings_public(db_path)}

    @app.post("/api/translate")
    async def translate(payload: PaperIdIn) -> dict[str, Any]:
        paper_id = _clean_paper_id(payload.paperId)
        lock = translation_locks.setdefault(paper_id, asyncio.Lock())
        async with lock:
            state = store.get_state(db_path)
            paper = next((item for item in state["papers"] if item["id"] == paper_id), None)
            if paper is None:
                raise HTTPException(status_code=404, detail="论文不存在")
            if paper.get("abstractZh"):
                return {
                    "ok": True, "paperId": paper_id, "text": paper["abstractZh"], "cached": True,
                    "model": paper.get("translationModel") or AI_MODEL,
                }
            source = (paper.get("abstract") or "").strip()
            if not source:
                raise HTTPException(status_code=400, detail="这篇论文没有英文摘要可翻译")
            api_key = store.get_api_key(db_path)
            if not api_key:
                raise HTTPException(status_code=400, detail="请先在“设置”中配置 OpenCode Go API Key")
            try:
                translated = await translate_abstract(source, api_key)
            except Exception as exc:  # 不把 API Key 或请求头写进响应/日志
                print(f"[translate] {type(exc).__name__}: {str(exc)[:240]}", file=sys.stderr)
                raise HTTPException(status_code=502, detail="翻译服务暂时不可用，请稍后重试") from None
            store.set_abstract_translation(paper_id, translated, AI_MODEL, db_path)
            return {
                "ok": True, "paperId": paper_id, "text": translated, "cached": False,
                "model": AI_MODEL,
            }

    return app



def ensure_seeded(db_path: Path, seed_json: Path = CONTENT_PATH) -> None:
    """Seed an empty database from content/papers.json without touching reader data."""
    with open_session(db_path) as session:
        count = session.scalar(select(func.count()).select_from(Paper)) or 0
    if count == 0 and seed_json.is_file():
        from dailypaper.content import sync_from_json

        data = json.loads(seed_json.read_text(encoding="utf-8"))
        sync_from_json(data, db_path)
