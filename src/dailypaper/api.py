#!/usr/bin/env python3
"""DailyPaper backend API: FastAPI + SQLAlchemy ORM + pydantic-ai.

The backend is API-only. The Vue frontend runs as a separate Vite app.
"""

from __future__ import annotations

import asyncio
import os
import threading
import traceback
from contextlib import asynccontextmanager
from pathlib import Path
from typing import Any

from fastapi import FastAPI, HTTPException, Request
from fastapi.exceptions import RequestValidationError
from fastapi.middleware.cors import CORSMiddleware
from fastapi.responses import FileResponse, JSONResponse, Response
from pydantic import BaseModel, ConfigDict
from starlette.exceptions import HTTPException as StarletteHTTPException

from dailypaper import aiproviders, annotations, fulltext, migration, onboarding, page_data, paper_pool, pdf, pdfstore, paths, store
from dailypaper.ai import TranslationError, analyze_recommendation_profile, generate_insight, translate_abstract
from dailypaper.config import AI_MODEL, CORS_ORIGINS
from dailypaper.db import Paper, dispose_engine, init_db, open_session


class FeedbackIn(BaseModel):
    paperId: str
    rating: int | None = None


class FeedbackBulkIn(BaseModel):
    ratings: dict[str, Any]
    replace: bool = True


class DailyRecommendationIn(BaseModel):
    date: str


class FeedbackArchiveIn(BaseModel):
    label: str | None = None
    clear: bool = True


class RecommendationProfileIn(BaseModel):
    keywords: list[str] = []
    description: str = ""
    aiEnabled: bool = False


class FavoriteIn(BaseModel):
    paperId: str
    favorite: bool


class NoteIn(BaseModel):
    paperId: str
    note: str


class PaperIdIn(BaseModel):
    paperId: str


class TranslateIn(BaseModel):
    paperId: str
    field: str = "abstract"


class InterpretIn(BaseModel):
    paperId: str
    field: str = "method"


class ApiSettingsIn(BaseModel):
    apiKey: str | None = None
    clear: bool = False


class AiFeaturesIn(BaseModel):
    model_config = ConfigDict(extra="forbid")

    translation: bool | None = None
    insights: bool | None = None
    recommendation: bool | None = None


class AiProviderIn(BaseModel):
    name: str | None = None
    providerType: str | None = None
    baseUrl: str | None = None
    model: str | None = None
    apiKey: str | None = None
    isDefault: bool | None = None
    clearApiKey: bool = False


class CollectIn(BaseModel):
    apply: bool = True
    source: str | None = None


class ScheduleIn(BaseModel):
    times: list[str]
    enabled: bool | None = None


class JournalsIn(BaseModel):
    journals: list[str]


class PdfSettingsIn(BaseModel):
    autoDownload: bool


class PdfDownloadIn(BaseModel):
    url: str | None = None


class AnnotationPageIn(BaseModel):
    model_config = ConfigDict(extra="forbid")

    pageIndex: int
    quads: list[list[float]]


class AnnotationCreateIn(BaseModel):
    model_config = ConfigDict(extra="forbid")

    pageIndex: int | None = None
    kind: str
    color: str
    quads: list[list[float]] | None = None
    pages: list[AnnotationPageIn] | None = None
    quote: str = ""
    prefix: str = ""
    suffix: str = ""
    note: str = ""


class AnnotationUpdateIn(BaseModel):
    model_config = ConfigDict(extra="forbid")

    note: str | None = None
    color: str | None = None


class DataDirIn(BaseModel):
    dataDir: str


class OnboardingCompleteIn(BaseModel):
    skipped: bool = False


def _clean_paper_id(value: str) -> str:
    paper_id = (value or "").strip()
    if not paper_id:
        raise HTTPException(status_code=400, detail="paperId 必须是非空字符串")
    return paper_id


def create_app(db_path: Path) -> FastAPI:
    db_path = db_path.resolve()
    init_db(db_path)
    store.repair_abstract_markup(db_path)
    aiproviders.migrate_legacy(str(db_path))

    from dailypaper.collector.config import load_config
    from dailypaper.collector.scheduler import CollectorManager
    from dailypaper.collector.state import (
        load_journal_selection as load_journal_selection_state,
        load_state as load_collector_state,
        save_journal_selection,
    )
    collector_config = load_config()
    collector_manager = CollectorManager(
        collector_config,
        db_path=db_path,
    )

    @asynccontextmanager
    async def lifespan(_app: FastAPI):
        collector_manager.start()
        try:
            yield
        finally:
            collector_manager.stop()

    app = FastAPI(
        title="DailyPaper API", version="0.5.0", docs_url="/api/docs", redoc_url=None,
        lifespan=lifespan,
    )
    app.state.db_path = db_path
    app.state.collector_manager = collector_manager
    translation_locks: dict[str, asyncio.Lock] = {}
    insight_locks: dict[str, asyncio.Lock] = {}
    migration_lock = threading.Lock()
    migration_state: dict[str, Any] = {
        "running": False,
        "progress": {
            "active": False,
            "stage": "idle",
            "percent": 0,
            "message": "",
            "startedAt": None,
            "updatedAt": None,
        },
        "result": None,
        "error": None,
    }

    def migration_snapshot() -> dict[str, Any]:
        with migration_lock:
            return {
                "running": migration_state["running"],
                "progress": dict(migration_state["progress"]),
                "result": migration_state["result"],
                "error": migration_state["error"],
            }
    app.add_middleware(
        CORSMiddleware,
        allow_origins=list(CORS_ORIGINS),
        allow_credentials=False,
        allow_methods=["*"],
        allow_headers=["*"],
    )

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

    # ---------- 首次启动引导 ----------
    @app.get("/api/setup/status")
    def setup_status() -> dict[str, Any]:
        return onboarding.status(db_path, collector_config)

    @app.post("/api/setup/data-dir")
    def setup_data_dir(payload: DataDirIn) -> dict[str, Any]:
        nonlocal db_path, collector_config
        try:
            result = onboarding.change_data_dir(payload.dataDir, db_path)
        except onboarding.SetupError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from exc
        if result["changed"]:
            db_path = Path(result["dbPath"])
            app.state.db_path = db_path
            collector_manager.db_path = db_path
            os.environ[paths.ENV_DATA_DIR] = result["dataDir"]
            collector_config = load_config()
            collector_manager.config = collector_config
        return {
            **onboarding.status(db_path, collector_config),
            "changed": result["changed"],
        }

    @app.post("/api/setup/complete")
    def setup_complete(payload: OnboardingCompleteIn | None = None) -> dict[str, Any]:
        onboarding.mark_completed(db_path, skipped=bool(payload.skipped if payload else False))
        return onboarding.status(db_path, collector_config)

    # ---------- 健康、数据、偏好 ----------
    @app.get("/api/health")
    def health() -> dict[str, Any]:
        return page_data.get_health(db_path)

    @app.get("/api/data")
    def data() -> dict[str, Any]:
        """Lightweight bootstrap: page data is loaded per view via page-scoped endpoints."""
        return page_data.get_bootstrap(db_path)

    @app.get("/api/pool")
    def pool_page(
        date: str | None = None,
        q: str = "",
        keyword: str = "",
        journal: str = "all",
        sort: str = paper_pool.DEFAULT_POOL_SORT,
        page: int = 1,
        pageSize: int = page_data.DEFAULT_PAGE_SIZE,
    ) -> dict[str, Any]:
        try:
            return page_data.get_pool_page(
                date=date,
                query=q,
                keyword=keyword,
                journal=journal,
                sort=sort,
                page=page,
                page_size=pageSize,
                db_path=db_path,
            )
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from exc

    @app.get("/api/keywords")
    def keywords() -> dict[str, Any]:
        return page_data.get_keywords(db_path)

    @app.get("/api/recommendations")
    def recommendations_page(
        date: str | None = None,
        page: int = 1,
        pageSize: int = page_data.DEFAULT_PAGE_SIZE,
        showHidden: bool = False,
    ) -> dict[str, Any]:
        try:
            return page_data.get_recommendations_page(
                date=date,
                page=page,
                page_size=pageSize,
                show_hidden=showHidden,
                db_path=db_path,
            )
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from exc

    @app.get("/api/favorites/page")
    def favorites_page(
        page: int = 1,
        pageSize: int = page_data.DEFAULT_PAGE_SIZE,
        showHidden: bool = False,
    ) -> dict[str, Any]:
        try:
            return page_data.get_favorites_page(
                page=page,
                page_size=pageSize,
                show_hidden=showHidden,
                db_path=db_path,
            )
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from exc

    @app.get("/api/favorites/export")
    def export_favorites() -> Response:
        body = page_data.favorites_markdown(db_path).encode("utf-8")
        return Response(
            content=body,
            media_type="text/markdown; charset=utf-8",
            headers={"Content-Disposition": 'attachment; filename="DailyPaper-favorites.md"'},
        )

    @app.get("/api/preferences")
    def preferences_state() -> dict[str, Any]:
        return page_data.get_preferences(db_path)

    @app.get("/api/collection-hints")
    def collection_hints() -> dict[str, Any]:
        return store.get_collection_hints(db_path)

    @app.post("/api/feedback")
    def feedback(payload: FeedbackIn) -> dict[str, Any]:
        if "rating" not in payload.model_fields_set:
            raise HTTPException(status_code=400, detail="缺少 rating（1–5，或 null 表示取消）")
        rating = payload.rating
        if rating == 0:
            rating = None
        try:
            result = store.set_feedback(
                _clean_paper_id(payload.paperId), rating, db_path,
            )
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from exc
        return {"ok": True, **result}

    @app.post("/api/feedback/bulk")
    def feedback_bulk(payload: FeedbackBulkIn) -> dict[str, Any]:
        try:
            result = store.set_feedback_many(
                payload.ratings, db_path, replace=payload.replace,
            )
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from exc
        return {"ok": True, **result}

    @app.post("/api/feedback/reset")
    def feedback_reset() -> dict[str, Any]:
        # Clearing still archives active ratings first so history is never lost.
        return {"ok": True, **store.clear_feedback(db_path)}

    @app.get("/api/feedback/archives")
    def feedback_archives() -> dict[str, Any]:
        return {"ok": True, "archives": store.list_feedback_archives(db_path)}

    @app.post("/api/feedback/archives")
    def feedback_archive(payload: FeedbackArchiveIn | None = None) -> dict[str, Any]:
        try:
            result = store.archive_feedback(
                payload.label if payload else None,
                db_path,
                clear=payload.clear if payload else True,
                source="manual",
            )
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from exc
        return {"ok": True, **result}

    @app.post("/api/feedback/archives/{archive_id}/restore")
    def feedback_archive_restore(archive_id: str) -> dict[str, Any]:
        try:
            result = store.restore_feedback_archive(archive_id, db_path)
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from exc
        return {"ok": True, **result}

    @app.delete("/api/feedback/archives/{archive_id}")
    def feedback_archive_delete(archive_id: str) -> dict[str, Any]:
        try:
            result = store.delete_feedback_archive(archive_id, db_path)
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from exc
        return {"ok": True, **result}

    # ---------- 每日推荐 ----------
    @app.post("/api/daily-recommendations/ensure")
    def daily_recommendation_ensure(payload: DailyRecommendationIn) -> dict[str, Any]:
        try:
            result = store.ensure_daily_recommendation(
                payload.date, db_path=db_path,
            )
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from exc
        return {"ok": True, **result}

    @app.post("/api/daily-recommendations/rebuild")
    def daily_recommendation_rebuild(payload: DailyRecommendationIn) -> dict[str, Any]:
        try:
            result = store.rebuild_daily_recommendation(
                payload.date, db_path=db_path,
            )
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from exc
        return {"ok": True, **result}

    # ---------- 自定义推荐偏好与可选 AI 辅助 ----------
    @app.get("/api/recommendation/profile")
    def recommendation_profile_get() -> dict[str, Any]:
        return {"ok": True, "profile": store.get_recommendation_profile(db_path)}

    @app.post("/api/recommendation/profile")
    async def recommendation_profile_save(payload: RecommendationProfileIn) -> dict[str, Any]:
        keywords = [item.strip() for item in payload.keywords if isinstance(item, str) and item.strip()]
        description = payload.description.strip()
        if payload.aiEnabled:
            if not store.get_ai_features(db_path)["recommendation"]:
                raise HTTPException(status_code=400, detail="AI 推荐偏好辅助已在设置中关闭")
            if not keywords and not description:
                raise HTTPException(status_code=400, detail="启用 AI 辅助推荐前请填写关键词或描述")
            provider = aiproviders.get_active(db_path)
            if provider is None or not provider.get("apiKey"):
                raise HTTPException(
                    status_code=400,
                    detail="请先在“设置”中配置 AI provider 与 API Key，或关闭 AI 辅助推荐",
                )
        else:
            provider = None
        try:
            store.set_recommendation_profile(keywords, description, payload.aiEnabled, db_path)
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from exc

        ai_status: dict[str, Any] | None = None
        if payload.aiEnabled and provider is not None:
            profile = store.get_recommendation_profile(db_path)
            try:
                analysis = await analyze_recommendation_profile(
                    profile["keywords"], profile["description"], provider,
                )
                store.set_recommendation_profile_ai(
                    analysis.get("keywords", []),
                    analysis.get("summary", ""),
                    provider.get("model", ""),
                    db_path,
                )
                ai_status = {
                    "applied": True,
                    "fallback": False,
                    "keywordCount": len(analysis.get("keywords", [])),
                    "summary": analysis.get("summary", ""),
                }
            except TranslationError as exc:
                store.set_recommendation_profile_ai_error(exc.message, db_path)
                ai_status = {"applied": False, "fallback": True, "error": exc.message}
            except Exception:  # noqa: BLE001 - never leak provider details
                message = "AI 推荐服务暂时不可用，请稍后重试"
                store.set_recommendation_profile_ai_error(message, db_path)
                ai_status = {"applied": False, "fallback": True, "error": message}
        return {
            "ok": True,
            "aiStatus": ai_status,
            "profile": store.get_recommendation_profile(db_path),
        }

    # ---------- 收藏夹、笔记、PDF ----------
    @app.post("/api/favorites")
    def favorite_toggle(payload: FavoriteIn) -> dict[str, Any]:
        try:
            result = store.set_favorite(
                _clean_paper_id(payload.paperId), payload.favorite, db_path,
            )
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from exc
        return {"ok": True, **result}

    @app.post("/api/favorites/note")
    def favorite_note(payload: NoteIn) -> dict[str, Any]:
        try:
            result = store.set_favorite_note(
                _clean_paper_id(payload.paperId), payload.note, db_path,
            )
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from exc
        return {"ok": True, **result}

    def _auto_download(paper_id: str, pdf_url: str | None) -> str | None:
        """Best-effort local PDF download; never fails the OA lookup itself."""
        if not pdf_url or not pdfstore.auto_download_enabled(db_path):
            return None
        try:
            pdfstore.ensure_download(paper_id, pdf_url, db_path)
        except pdfstore.PdfDownloadError as exc:
            return exc.message
        return None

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
            download_error = _auto_download(paper_id, info["pdfUrl"])
            local_pdf = pdfstore.local_pdf_for(paper_id, db_path)
            return {
                "ok": True, "found": found, "cached": True, "paperId": paper_id,
                "pdfUrl": info["pdfUrl"], "oaUrl": info["oaUrl"], "message": message,
                "downloadError": download_error,
                "pdfCheckedAt": info["pdfCheckedAt"],
                "localPdf": local_pdf,
            }
        result = pdf.lookup_open_access(info["doi"])
        if not result.get("ok"):
            raise HTTPException(status_code=503, detail=result.get("error") or "开放获取服务暂时不可用，请稍后重试")
        pdf_url = result.get("pdfUrl") if isinstance(result.get("pdfUrl"), str) else None
        oa_url = result.get("oaUrl") if isinstance(result.get("oaUrl"), str) else None
        store.set_pdf_cache(paper_id, pdf_url, oa_url, db_path)
        found = bool(pdf_url or oa_url)
        message = (
            "已找到 PDF" if pdf_url
            else "已找到开放获取全文" if oa_url
            else "未找到开放获取 PDF"
        )
        download_error = _auto_download(paper_id, pdf_url)
        local_pdf = pdfstore.local_pdf_for(paper_id, db_path)
        cache = store.get_paper_pdf_info(paper_id, db_path)
        return {
            "ok": True, "found": found, "cached": False, "paperId": paper_id,
            "pdfUrl": pdf_url, "oaUrl": oa_url, "message": message,
            "downloadError": download_error, "pdfCheckedAt": cache["pdfCheckedAt"],
            "localPdf": local_pdf,
        }

    # ---------- 本地开放获取 PDF ----------
    def _pdf_file_or_error(paper_id: str) -> Path:
        info = pdfstore.local_pdf_for(paper_id, db_path)
        if info is None:
            raise HTTPException(status_code=404, detail="本地还没有这篇论文的 PDF")
        try:
            path = pdfstore.resolve_pdf_path(info["fileName"])
        except pdfstore.PdfDownloadError as exc:
            raise HTTPException(status_code=400, detail=exc.message) from exc
        if not path.is_file():
            raise HTTPException(status_code=404, detail="本地 PDF 文件不存在")
        try:
            with path.open("rb") as handle:
                if handle.read(5) != b"%PDF-":
                    raise HTTPException(status_code=415, detail="本地文件不是有效 PDF")
        except OSError as exc:
            raise HTTPException(status_code=404, detail="本地 PDF 无法读取") from exc
        return path

    def paths_hint() -> str:
        return "数据目录、数据库、PDF 与本地配置可一起保存在数据目录；可在设置页迁移数据目录或运行 dailypaper migrate"

    @app.get("/api/paths")
    def local_paths() -> dict[str, Any]:
        return {
            "ok": True,
            **paths.describe(),
            "hint": paths_hint(),
        }

    @app.post("/api/paths/migrate")
    def migrate_data_dir(payload: DataDirIn) -> dict[str, Any]:
        nonlocal db_path, collector_config
        if collector_manager.status().get("running"):
            raise HTTPException(status_code=409, detail="采集任务正在运行，请稍后再迁移数据目录")
        with migration_lock:
            if migration_state["running"]:
                raise HTTPException(status_code=409, detail="数据目录迁移正在进行中")
        current_data_dir = paths.resolve_data_dir()
        current_pdf_dir = paths.resolve_pdf_dir()
        try:
            migration.validate_data_dir_migration(
                db_path,
                current_pdf_dir,
                current_data_dir,
                payload.dataDir,
            )
        except migration.MigrationError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from exc
        with migration_lock:
            if migration_state["running"]:
                raise HTTPException(status_code=409, detail="数据目录迁移正在进行中")
            started_at = store.utc_now()
            migration_state["running"] = True
            migration_state["result"] = None
            migration_state["error"] = None
            migration_state["progress"] = {
                "active": True,
                "stage": "prepare",
                "percent": 2,
                "message": "正在开始迁移…",
                "startedAt": started_at,
                "updatedAt": started_at,
            }

        def progress_callback(stage: str, percent: int, message: str) -> None:
            with migration_lock:
                previous = migration_state["progress"]
                migration_state["progress"] = {
                    "active": True,
                    "stage": stage,
                    "percent": max(previous.get("percent", 0), min(100, int(percent))),
                    "message": message,
                    "startedAt": previous.get("startedAt") or store.utc_now(),
                    "updatedAt": store.utc_now(),
                }

        def worker() -> None:
            nonlocal db_path, collector_config
            try:
                report = migration.migrate_data_dir(
                    db_path,
                    current_pdf_dir,
                    current_data_dir,
                    payload.dataDir,
                    progress=progress_callback,
                )
                new_db = Path(report["dbPath"])
                dispose_engine(db_path)
                db_path = new_db
                app.state.db_path = new_db
                collector_manager.db_path = new_db
                os.environ[paths.ENV_DATA_DIR] = report["dataDir"]
                collector_config = load_config()
                collector_manager.config = collector_config
                result = {
                    "ok": True,
                    "changed": True,
                    "report": report,
                    **paths.describe(),
                    "hint": paths_hint(),
                }
                with migration_lock:
                    current = migration_state["progress"]
                    migration_state["running"] = False
                    migration_state["result"] = result
                    migration_state["error"] = None
                    migration_state["progress"] = {
                        "active": False,
                        "stage": "done",
                        "percent": 100,
                        "message": "迁移完成",
                        "startedAt": current.get("startedAt") or store.utc_now(),
                        "updatedAt": store.utc_now(),
                    }
            except Exception as exc:  # noqa: BLE001 - surface safe migration error to UI
                message = str(exc) if isinstance(exc, migration.MigrationError) else f"数据目录迁移失败：{exc}"
                with migration_lock:
                    current = migration_state["progress"]
                    migration_state["running"] = False
                    migration_state["result"] = None
                    migration_state["error"] = message
                    migration_state["progress"] = {
                        "active": False,
                        "stage": "failed",
                        "percent": current.get("percent", 0),
                        "message": "迁移失败",
                        "startedAt": current.get("startedAt") or store.utc_now(),
                        "updatedAt": store.utc_now(),
                    }

        threading.Thread(target=worker, name="dailypaper-data-migration", daemon=True).start()
        with migration_lock:
            return {
                "ok": True,
                "running": migration_state["running"],
                "progress": dict(migration_state["progress"]),
            }

    @app.get("/api/paths/migrate/status")
    def migration_status() -> dict[str, Any]:
        return {"ok": True, **migration_snapshot()}

    @app.get("/api/pdf/settings")
    def pdf_settings() -> dict[str, Any]:
        return {
            "ok": True,
            "autoDownload": pdfstore.auto_download_enabled(db_path),
            "dir": str(pdfstore.pdf_dir()),
        }

    @app.post("/api/pdf/settings")
    def pdf_settings_save(payload: PdfSettingsIn) -> dict[str, Any]:
        enabled = pdfstore.set_auto_download(payload.autoDownload, db_path)
        return {"ok": True, "autoDownload": enabled, "dir": str(pdfstore.pdf_dir())}

    @app.get("/api/papers/{paper_id}/pdf")
    def local_pdf_file(paper_id: str) -> FileResponse:
        path = _pdf_file_or_error(_clean_paper_id(paper_id))
        return FileResponse(
            path,
            media_type="application/pdf",
            filename=path.name,
            content_disposition_type="inline",
            headers={"Cache-Control": "no-store", "X-Content-Type-Options": "nosniff"},
        )

    @app.head("/api/papers/{paper_id}/pdf")
    def local_pdf_head(paper_id: str) -> Response:
        _pdf_file_or_error(_clean_paper_id(paper_id))
        return Response(status_code=200, media_type="application/pdf")

    @app.post("/api/papers/{paper_id}/pdf/download")
    def local_pdf_download(paper_id: str, payload: PdfDownloadIn | None = None) -> dict[str, Any]:
        paper_id = _clean_paper_id(paper_id)
        with open_session(db_path) as session:
            paper = session.get(Paper, paper_id)
            if paper is None:
                raise HTTPException(status_code=404, detail="论文不存在")
            url = (payload.url if payload and payload.url else None) or paper.pdf_url
        if not url:
            raise HTTPException(status_code=400, detail="尚未找到开放获取 PDF，请先在收藏夹查找")
        if not pdfstore.is_safe_url(url):
            raise HTTPException(status_code=400, detail="仅支持 http/https 的开放获取链接")
        try:
            result = pdfstore.ensure_download(paper_id, url, db_path)
        except pdfstore.PdfDownloadError as exc:
            raise HTTPException(status_code=502, detail=exc.message) from None
        return {
            "ok": True,
            "cached": bool(result.get("cached")),
            "paperId": paper_id,
            "localPdf": result.get("localPdf"),
        }

    # ---------- 本地 PDF 标注与备注 ----------
    def _annotation_call(fn: Any, *args: Any) -> Any:
        try:
            return fn(*args)
        except annotations.AnnotationNotFound as exc:
            raise HTTPException(status_code=404, detail=str(exc)) from None
        except annotations.AnnotationValidationError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from None

    @app.get("/api/papers/{paper_id}/annotations")
    def paper_annotations(paper_id: str) -> dict[str, Any]:
        paper_id = _clean_paper_id(paper_id)
        items = _annotation_call(annotations.list_annotations, paper_id, db_path)
        return {"ok": True, "paperId": paper_id, "annotations": items}

    @app.post("/api/papers/{paper_id}/annotations")
    def paper_annotation_create(paper_id: str, payload: AnnotationCreateIn) -> dict[str, Any]:
        paper_id = _clean_paper_id(paper_id)
        _pdf_file_or_error(paper_id)
        item = _annotation_call(
            annotations.create_annotation,
            paper_id,
            payload.model_dump(),
            db_path,
        )
        return {"ok": True, "annotation": item}

    @app.patch("/api/papers/{paper_id}/annotations/{annotation_id}")
    def paper_annotation_update(
        paper_id: str, annotation_id: str, payload: AnnotationUpdateIn
    ) -> dict[str, Any]:
        paper_id = _clean_paper_id(paper_id)
        if not annotation_id.strip():
            raise HTTPException(status_code=400, detail="标注 ID 不能为空")
        item = _annotation_call(
            annotations.update_annotation,
            paper_id,
            annotation_id.strip(),
            payload.model_dump(exclude_none=True),
            db_path,
        )
        return {"ok": True, "annotation": item}

    @app.delete("/api/papers/{paper_id}/annotations/{annotation_id}")
    def paper_annotation_delete(paper_id: str, annotation_id: str) -> dict[str, Any]:
        paper_id = _clean_paper_id(paper_id)
        if not annotation_id.strip():
            raise HTTPException(status_code=400, detail="标注 ID 不能为空")
        deleted = _annotation_call(
            annotations.delete_annotation,
            paper_id,
            annotation_id.strip(),
            db_path,
        )
        return {"ok": True, "annotationId": deleted}

    # ---------- AI：功能开关、provider 配置与按需翻译 ----------
    @app.get("/api/ai/features")
    def ai_features_get() -> dict[str, Any]:
        return {"ok": True, "features": store.get_ai_features(db_path)}

    @app.post("/api/ai/features")
    def ai_features_save(payload: AiFeaturesIn) -> dict[str, Any]:
        updates = payload.model_dump(exclude_none=True)
        try:
            features = store.set_ai_features(updates, db_path)
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from exc
        return {"ok": True, "features": features}

    def _provider_error(exc: aiproviders.ProviderError) -> HTTPException:
        return HTTPException(status_code=400, detail=str(exc))

    @app.get("/api/ai/settings")
    def ai_settings() -> dict[str, Any]:
        """Backward-compatible summary plus provider list for the settings page."""
        return {"ok": True, **aiproviders.legacy_settings(db_path), **aiproviders.list_providers(db_path)}

    @app.post("/api/ai/settings")
    def ai_settings_save(payload: ApiSettingsIn) -> dict[str, Any]:
        """Legacy single-key endpoint: update the default provider in place."""
        try:
            active = aiproviders.ensure_default(db_path)
            if active is None:
                raise aiproviders.ProviderError("请先创建一个 provider")
            updates: dict[str, Any] = {}
            if payload.clear:
                updates["clearApiKey"] = True
            elif payload.apiKey is not None:
                key = payload.apiKey.strip()
                if not key:
                    raise aiproviders.ProviderError("API Key 不能为空")
                if len(key) > 500:
                    raise aiproviders.ProviderError("API Key 过长")
                updates["apiKey"] = key
            else:
                raise aiproviders.ProviderError("缺少 apiKey；清空请传 clear=true")
            aiproviders.update_provider(active["id"], updates, db_path)
        except aiproviders.ProviderError as exc:
            raise _provider_error(exc) from exc
        return {"ok": True, **aiproviders.legacy_settings(db_path)}

    @app.get("/api/ai/providers")
    def ai_providers_list() -> dict[str, Any]:
        return {"ok": True, **aiproviders.list_providers(db_path)}

    @app.post("/api/ai/providers")
    def ai_providers_create(payload: AiProviderIn) -> dict[str, Any]:
        body = payload.model_dump(exclude_unset=True, exclude_none=True)
        try:
            created = aiproviders.create_provider(body, db_path)
        except aiproviders.ProviderError as exc:
            raise _provider_error(exc) from exc
        return {"ok": True, "provider": created, **aiproviders.list_providers(db_path)}

    @app.patch("/api/ai/providers/{provider_id}")
    def ai_providers_update(provider_id: str, payload: AiProviderIn) -> dict[str, Any]:
        body = payload.model_dump(exclude_unset=True)
        try:
            updated = aiproviders.update_provider(provider_id, body, db_path)
        except aiproviders.ProviderError as exc:
            raise _provider_error(exc) from exc
        return {"ok": True, "provider": updated, **aiproviders.list_providers(db_path)}

    @app.delete("/api/ai/providers/{provider_id}")
    def ai_providers_delete(provider_id: str) -> dict[str, Any]:
        try:
            result = aiproviders.delete_provider(provider_id, db_path)
        except aiproviders.ProviderError as exc:
            raise _provider_error(exc) from exc
        return {"ok": True, **result}

    @app.post("/api/ai/providers/{provider_id}/default")
    def ai_providers_set_default(provider_id: str) -> dict[str, Any]:
        try:
            return {"ok": True, **aiproviders.set_default_provider(provider_id, db_path)}
        except aiproviders.ProviderError as exc:
            raise _provider_error(exc) from exc

    @app.post("/api/ai/providers/{provider_id}/test")
    async def ai_providers_test(provider_id: str) -> dict[str, Any]:
        """Test connectivity with a tiny prompt; never changes the default provider."""
        try:
            # Test uses this provider's own config; it never changes the default.
            private = aiproviders.get_private(provider_id, db_path)
            if not private["apiKey"]:
                raise TranslationError("key", "该 provider 尚未配置 API Key")
            await translate_abstract("Reply with the single word: ok", private)
        except aiproviders.ProviderError as exc:
            raise _provider_error(exc) from exc
        except TranslationError as exc:
            return {"ok": False, "category": exc.category, "error": exc.message}
        except Exception:  # noqa: BLE001 - never leak provider details
            return {"ok": False, "category": "unknown", "error": "连接测试失败，请检查配置"}
        return {"ok": True, "message": "连接成功"}

    @app.post("/api/translate")
    async def translate(payload: TranslateIn) -> dict[str, Any]:
        paper_id = _clean_paper_id(payload.paperId)
        field = payload.field or "abstract"
        if field != "abstract":
            raise HTTPException(status_code=400, detail="暂不支持翻译该字段")
        if not store.get_ai_features(db_path)["translation"]:
            raise HTTPException(status_code=400, detail="摘要翻译已在设置中关闭")
        lock = translation_locks.setdefault(f"{paper_id}:{field}", asyncio.Lock())
        async with lock:
            paper = store.get_paper_abstract_source(paper_id, db_path)
            if paper is None:
                raise HTTPException(status_code=404, detail="论文不存在")
            if paper.get("abstractZh"):
                return {
                    "ok": True, "paperId": paper_id, "field": field,
                    "text": paper["abstractZh"], "cached": True,
                    "model": paper.get("translationModel") or AI_MODEL,
                }
            source = (paper.get("abstract") or "").strip()
            if not source:
                raise HTTPException(status_code=400, detail="这篇论文没有英文摘要可翻译")
            provider = aiproviders.get_active(db_path)
            if provider is None or not provider["apiKey"]:
                raise HTTPException(status_code=400, detail="请先在“设置”中配置启用的 provider 与 API Key")
            try:
                translated = await translate_abstract(source, provider)
            except TranslationError as exc:
                raise HTTPException(status_code=400 if exc.category == "key" else 502, detail=exc.message) from None
            store.set_abstract_translation(
                paper_id, translated, provider["model"], db_path,
            )
            return {
                "ok": True, "paperId": paper_id, "field": field, "text": translated,
                "cached": False, "model": provider["model"],
            }

    @app.post("/api/interpret")
    async def interpret(payload: InterpretIn) -> dict[str, Any]:
        """Generate a cached Chinese methods/contribution insight from the paper's full text."""
        paper_id = _clean_paper_id(payload.paperId)
        field = payload.field or "method"
        if field not in ("method", "contribution"):
            raise HTTPException(status_code=400, detail="field 只能是 method 或 contribution")
        if not store.get_ai_features(db_path)["insights"]:
            raise HTTPException(status_code=400, detail="AI 总结与解读已在设置中关闭")
        lock = insight_locks.setdefault(f"{paper_id}:{field}", asyncio.Lock())
        async with lock:
            paper = store.get_insight_source(paper_id, db_path)
            if paper is None:
                raise HTTPException(status_code=404, detail="论文不存在")
            existing = (paper.get(field) or "").strip()
            if existing:
                return {
                    "ok": True, "paperId": paper_id, "field": field, "text": existing,
                    "cached": True, "model": paper.get("insightModel") or "",
                }
            provider = aiproviders.get_active(db_path)
            if provider is None or not provider.get("apiKey"):
                raise HTTPException(status_code=400, detail="请先在“设置”中配置启用的 provider 与 API Key")
            try:
                source = await asyncio.to_thread(fulltext.load_full_text, paper_id, db_path)
            except fulltext.FullTextError as exc:
                raise HTTPException(status_code=400, detail=exc.message) from None
            except Exception:  # noqa: BLE001 - never leak transport or extractor details
                raise HTTPException(status_code=502, detail="获取论文全文失败，暂时无法生成方法与贡献解读") from None
            insight_input = {"id": paper["id"], "title": paper["title"], "fullText": source.text}
            try:
                generated = await generate_insight(insight_input, field, provider)
            except TranslationError as exc:
                status_code = 400 if exc.category in ("key", "input") else 502
                raise HTTPException(status_code=status_code, detail=exc.message) from None
            saved = store.set_generated_insight(paper_id, field, generated, provider["model"], db_path)
            return {
                "ok": True, "paperId": paper_id, "field": field, "text": saved["text"],
                "cached": False, "model": saved["model"], "generatedAt": saved["generatedAt"],
                "localPdf": source.local_pdf, "source": source.source,
            }

    # ---------- 论文自动采集：定时任务 + 手动触发 ----------
    @app.get("/api/collect/status")
    def collect_status() -> dict[str, Any]:
        return collector_manager.status()

    @app.get("/api/collect/schedule")
    def collect_schedule_get() -> dict[str, Any]:
        return {"ok": True, **collector_manager.schedule_state()}

    @app.post("/api/collect/schedule")
    def collect_schedule_save(payload: ScheduleIn) -> dict[str, Any]:
        try:
            state = collector_manager.update_schedule(payload.times, payload.enabled)
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from exc
        return {"ok": True, **state}

    @app.post("/api/collect/run")
    def collect_run(payload: CollectIn | None = None) -> dict[str, Any]:
        if migration_snapshot()["running"]:
            raise HTTPException(status_code=409, detail="数据目录迁移中，请稍后再采集")
        source = payload.source if payload else None
        apply = payload.apply if payload else True
        if source is not None and source not in ("pubmed", "europepmc"):
            raise HTTPException(status_code=400, detail="source 只能是 pubmed 或 europepmc")
        result = collector_manager.trigger(apply=apply, source=source)
        if not result.get("ok"):
            raise HTTPException(status_code=409, detail=result["error"])
        return {"ok": True, **result}

    @app.get("/api/collect/history")
    def collect_history() -> dict[str, Any]:
        state = load_collector_state()
        return {"ok": True, "runs": state.get("runs", []), "lastRunAt": state.get("lastRunAt")}

    @app.get("/api/collect/journals")
    def collect_journals_get() -> dict[str, Any]:
        available = collector_config.all_journals
        selected = load_journal_selection_state()
        if selected is None:
            selected = list(available)
        return {
            "ok": True,
            "available": available,
            "groups": {
                "core": list(collector_config.journals.get("core", [])),
                "extended": list(collector_config.journals.get("extended", [])),
            },
            "selected": [name for name in selected if name in available],
            "modified": load_journal_selection_state() is not None,
        }

    @app.post("/api/collect/journals")
    def collect_journals_save(payload: JournalsIn) -> dict[str, Any]:
        available = set(collector_config.all_journals)
        cleaned = list(dict.fromkeys(name.strip() for name in payload.journals if name.strip()))
        unknown = [name for name in cleaned if name not in available]
        if unknown:
            raise HTTPException(status_code=400, detail=f"未知期刊：{', '.join(unknown)}")
        if len(cleaned) > 200:
            raise HTTPException(status_code=400, detail="期刊数量不能超过 200")
        save_journal_selection(cleaned)
        return {
            "ok": True,
            "selected": cleaned,
            "available": list(available),
            "groups": {
                "core": list(collector_config.journals.get("core", [])),
                "extended": list(collector_config.journals.get("extended", [])),
            },
            "modified": True,
        }

    return app
