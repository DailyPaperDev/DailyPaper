"""SQLAlchemy ORM models, engine/session management and row loaders.

SQLite stores public content and private reader state. The runtime database
lives outside version control (``runtime/radar.db`` by default).
"""

from __future__ import annotations

import datetime as dt
import json
import os
import stat
import unicodedata
from contextlib import contextmanager
from pathlib import Path
from typing import Any, Iterator

from sqlalchemy import Boolean, CheckConstraint, ForeignKey, Index, Integer, Text, create_engine, event, select
from sqlalchemy.engine import Engine
from sqlalchemy.orm import DeclarativeBase, Mapped, Session, mapped_column, sessionmaker

from dailypaper import paths


class Base(DeclarativeBase):
    pass


class Meta(Base):
    __tablename__ = "meta"

    key: Mapped[str] = mapped_column(Text, primary_key=True)
    value: Mapped[str] = mapped_column(Text, nullable=False)


class Journal(Base):
    __tablename__ = "journals"

    name: Mapped[str] = mapped_column(Text, primary_key=True)
    tier: Mapped[str] = mapped_column(Text, nullable=False)
    position: Mapped[int] = mapped_column(Integer, nullable=False)
    __table_args__ = (CheckConstraint("tier IN ('core', 'extended', 'flagship')"),)


class Run(Base):
    __tablename__ = "runs"

    date: Mapped[str] = mapped_column(Text, primary_key=True)
    label: Mapped[str] = mapped_column(Text, nullable=False)
    run_at: Mapped[str] = mapped_column(Text, nullable=False)
    window_start: Mapped[str] = mapped_column(Text, nullable=False)
    window_end: Mapped[str] = mapped_column(Text, nullable=False)
    window_label: Mapped[str] = mapped_column(Text, nullable=False)
    summary: Mapped[str] = mapped_column(Text, nullable=False)
    conclusion: Mapped[str] = mapped_column(Text, nullable=False)
    sources_note: Mapped[str] = mapped_column(Text, nullable=False)
    checked_journals_json: Mapped[str] = mapped_column(Text, nullable=False)


class Paper(Base):
    __tablename__ = "papers"

    id: Mapped[str] = mapped_column(Text, primary_key=True)
    run_date: Mapped[str] = mapped_column(Text, ForeignKey("runs.date"), nullable=False)
    position: Mapped[int] = mapped_column(Integer, nullable=False)
    published: Mapped[str] = mapped_column(Text, nullable=False)
    journal: Mapped[str] = mapped_column(Text, ForeignKey("journals.name"), nullable=False)
    journal_group: Mapped[str] = mapped_column(Text, nullable=False)
    title: Mapped[str] = mapped_column(Text, nullable=False)
    short_title: Mapped[str | None] = mapped_column(Text)
    doi: Mapped[str] = mapped_column(Text(collation="NOCASE"), unique=True, nullable=False)
    method: Mapped[str] = mapped_column(Text, nullable=False)
    contribution: Mapped[str] = mapped_column(Text, nullable=False)
    data_code: Mapped[str] = mapped_column(Text, nullable=False)
    availability: Mapped[str] = mapped_column(Text, nullable=False)
    links_json: Mapped[str] = mapped_column(Text, nullable=False)
    tags_json: Mapped[str] = mapped_column(Text, nullable=False)
    abstract: Mapped[str | None] = mapped_column(Text)
    pool_only: Mapped[bool] = mapped_column(Boolean, nullable=False, default=False)
    pdf_url: Mapped[str | None] = mapped_column(Text)
    oa_url: Mapped[str | None] = mapped_column(Text)
    pdf_checked_at: Mapped[str | None] = mapped_column(Text)
    pool_added_at: Mapped[str | None] = mapped_column(Text)
    abstract_zh: Mapped[str | None] = mapped_column(Text)
    translated_at: Mapped[str | None] = mapped_column(Text)
    translation_model: Mapped[str | None] = mapped_column(Text)
    __table_args__ = (
        CheckConstraint("journal_group IN ('core', 'extended')"),
        CheckConstraint("availability IN ('verified', 'partial', 'unverified')"),
    )


class Keyword(Base):
    """Normalized topic keyword derived from Paper.tags_json for aggregation."""

    __tablename__ = "keywords"

    id: Mapped[int] = mapped_column(Integer, primary_key=True, autoincrement=True)
    name: Mapped[str] = mapped_column(Text, nullable=False)
    normalized: Mapped[str] = mapped_column(Text, nullable=False, unique=True)
    __table_args__ = (CheckConstraint("length(normalized) > 0"),)


class PaperKeyword(Base):
    """Many-to-many association between papers and normalized keywords."""

    __tablename__ = "paper_keywords"

    paper_id: Mapped[str] = mapped_column(
        Text, ForeignKey("papers.id", ondelete="CASCADE"), primary_key=True
    )
    keyword_id: Mapped[int] = mapped_column(
        Integer, ForeignKey("keywords.id", ondelete="CASCADE"), primary_key=True
    )
    position: Mapped[int] = mapped_column(Integer, nullable=False, default=0)
    __table_args__ = (
        CheckConstraint("position >= 0"),
        Index("ix_paper_keywords_keyword_id", "keyword_id"),
    )


class Feedback(Base):
    __tablename__ = "feedback"

    paper_id: Mapped[str] = mapped_column(Text, ForeignKey("papers.id", ondelete="CASCADE"), primary_key=True)
    rating: Mapped[int] = mapped_column(Integer, nullable=False)
    updated_at: Mapped[str] = mapped_column(Text, nullable=False)
    __table_args__ = (CheckConstraint("rating BETWEEN 1 AND 5"),)


class RatingArchive(Base):
    """A restorable snapshot of private ratings (never silently discarded)."""

    __tablename__ = "rating_archives"

    id: Mapped[str] = mapped_column(Text, primary_key=True)
    label: Mapped[str] = mapped_column(Text, nullable=False)
    source: Mapped[str] = mapped_column(Text, nullable=False, default="manual")
    count: Mapped[int] = mapped_column(Integer, nullable=False)
    created_at: Mapped[str] = mapped_column(Text, nullable=False)
    ratings_json: Mapped[str] = mapped_column(Text, nullable=False)


class RecommendationProfile(Base):
    """User-defined recommendation keywords/description and optional AI refinement."""

    __tablename__ = "recommendation_profile"

    id: Mapped[str] = mapped_column(Text, primary_key=True)
    keywords_json: Mapped[str] = mapped_column(Text, nullable=False, default="[]")
    description: Mapped[str] = mapped_column(Text, nullable=False, default="")
    ai_enabled: Mapped[bool] = mapped_column(Boolean, nullable=False, default=False)
    ai_keywords_json: Mapped[str] = mapped_column(Text, nullable=False, default="[]")
    ai_summary: Mapped[str] = mapped_column(Text, nullable=False, default="")
    ai_model: Mapped[str | None] = mapped_column(Text)
    ai_updated_at: Mapped[str | None] = mapped_column(Text)
    ai_error: Mapped[str | None] = mapped_column(Text)
    updated_at: Mapped[str | None] = mapped_column(Text)


class DailyRecommendation(Base):
    __tablename__ = "daily_recommendations"

    recommend_date: Mapped[str] = mapped_column(Text, primary_key=True)
    created_at: Mapped[str] = mapped_column(Text, nullable=False)
    pool_count: Mapped[int] = mapped_column(Integer, nullable=False)
    target_size: Mapped[int] = mapped_column(Integer, nullable=False)
    recommended_json: Mapped[str] = mapped_column(Text, nullable=False)


class Favorite(Base):
    __tablename__ = "favorites"

    paper_id: Mapped[str] = mapped_column(Text, ForeignKey("papers.id", ondelete="CASCADE"), primary_key=True)
    folder: Mapped[str] = mapped_column(Text, nullable=False, default="待精读")
    note: Mapped[str] = mapped_column(Text, nullable=False, default="")
    created_at: Mapped[str] = mapped_column(Text, nullable=False)
    updated_at: Mapped[str] = mapped_column(Text, nullable=False)


class AppSetting(Base):
    __tablename__ = "app_settings"

    key: Mapped[str] = mapped_column(Text, primary_key=True)
    value: Mapped[str] = mapped_column(Text, nullable=False)


class LocalPdf(Base):
    """Metadata for locally cached open-access PDFs (relative file name only)."""

    __tablename__ = "local_pdfs"

    paper_id: Mapped[str] = mapped_column(Text, ForeignKey("papers.id", ondelete="CASCADE"), primary_key=True)
    file_name: Mapped[str] = mapped_column(Text, nullable=False)
    source_url: Mapped[str] = mapped_column(Text, nullable=False)
    downloaded_at: Mapped[str] = mapped_column(Text, nullable=False)
    size_bytes: Mapped[int] = mapped_column(Integer, nullable=False, default=0)
    status: Mapped[str] = mapped_column(Text, nullable=False, default="ready")
    error: Mapped[str | None] = mapped_column(Text)
    __table_args__ = (CheckConstraint("status IN ('ready', 'failed')"),)


class PdfAnnotation(Base):
    """Reader annotations stored independently from the original PDF file."""

    __tablename__ = "pdf_annotations"

    id: Mapped[str] = mapped_column(Text, primary_key=True)
    paper_id: Mapped[str] = mapped_column(
        Text, ForeignKey("papers.id", ondelete="CASCADE"), nullable=False
    )
    page_index: Mapped[int] = mapped_column(Integer, nullable=False)
    kind: Mapped[str] = mapped_column(Text, nullable=False)
    color: Mapped[str] = mapped_column(Text, nullable=False)
    quads_json: Mapped[str] = mapped_column(Text, nullable=False)
    quote: Mapped[str] = mapped_column(Text, nullable=False, default="")
    prefix: Mapped[str] = mapped_column(Text, nullable=False, default="")
    suffix: Mapped[str] = mapped_column(Text, nullable=False, default="")
    note: Mapped[str] = mapped_column(Text, nullable=False, default="")
    created_at: Mapped[str] = mapped_column(Text, nullable=False)
    updated_at: Mapped[str] = mapped_column(Text, nullable=False)
    __table_args__ = (
        CheckConstraint("page_index >= 0"),
        CheckConstraint("kind IN ('highlight', 'underline', 'strikeout')"),
        CheckConstraint("length(color) = 7"),
        Index("ix_pdf_annotations_paper_id", "paper_id"),
    )


class AiProvider(Base):
    """A locally configured AI provider (API key stored only in this private DB)."""

    __tablename__ = "ai_providers"

    id: Mapped[str] = mapped_column(Text, primary_key=True)
    name: Mapped[str] = mapped_column(Text, nullable=False)
    provider_type: Mapped[str] = mapped_column(Text, nullable=False, default="openai-compatible")
    base_url: Mapped[str] = mapped_column(Text, nullable=False)
    model: Mapped[str] = mapped_column(Text, nullable=False)
    api_key: Mapped[str] = mapped_column(Text, nullable=False, default="")
    is_default: Mapped[bool] = mapped_column(Boolean, nullable=False, default=False)
    created_at: Mapped[str] = mapped_column(Text, nullable=False)
    updated_at: Mapped[str] = mapped_column(Text, nullable=False)
    __table_args__ = (
        CheckConstraint("provider_type IN ('openai-compatible', 'anthropic', 'gemini')"),
    )


class PaperInsight(Base):
    """Per-paper cache metadata for AI-generated fields and verified resource links."""

    __tablename__ = "paper_insights"

    paper_id: Mapped[str] = mapped_column(Text, ForeignKey("papers.id", ondelete="CASCADE"), primary_key=True)
    method_generated_at: Mapped[str | None] = mapped_column(Text)
    contribution_generated_at: Mapped[str | None] = mapped_column(Text)
    model: Mapped[str | None] = mapped_column(Text)
    supplementary_url: Mapped[str | None] = mapped_column(Text)


_ENGINES: dict[str, Engine] = {}
_SESSIONMAKERS: dict[str, sessionmaker[Session]] = {}


def utc_now() -> str:
    return dt.datetime.now(dt.timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z")


def normalize_keyword(value: Any) -> str:
    """Case-fold and collapse whitespace/NFKC for stable keyword grouping."""
    text = unicodedata.normalize("NFKC", str(value or ""))
    return " ".join(text.split()).lower()


def keyword_pairs(tags: Any) -> list[tuple[str, str]]:
    """Return ordered unique (normalized, display) pairs from a tag list."""
    if isinstance(tags, str):
        try:
            tags = json.loads(tags)
        except (TypeError, ValueError):
            return []
    if not isinstance(tags, (list, tuple)):
        return []
    pairs: list[tuple[str, str]] = []
    seen: set[str] = set()
    for raw in tags:
        if not isinstance(raw, str):
            continue
        display = " ".join(raw.split())
        normalized = normalize_keyword(display)
        if not normalized or normalized in seen:
            continue
        seen.add(normalized)
        pairs.append((normalized, display))
    return pairs


def _paper_tags(paper: Paper) -> Any:
    try:
        return json.loads(paper.tags_json or "[]")
    except (TypeError, ValueError):
        return []


def sync_paper_keywords(
    session: Session,
    paper_id: str,
    tags: Any,
    *,
    cache: dict[str, Keyword] | None = None,
    existing_links: list[PaperKeyword] | None = None,
) -> list[str]:
    """Mirror a paper's tags_json into normalized keyword rows (idempotent)."""
    pairs = keyword_pairs(tags)
    if cache is None:
        cache = {row.normalized: row for row in session.scalars(select(Keyword)).all()}
    keywords: list[Keyword] = []
    for normalized, display in pairs:
        keyword = cache.get(normalized)
        if keyword is None:
            keyword = Keyword(name=display, normalized=normalized)
            session.add(keyword)
            session.flush()
            cache[normalized] = keyword
        keywords.append(keyword)
    if existing_links is None:
        existing_links = list(
            session.scalars(select(PaperKeyword).where(PaperKeyword.paper_id == paper_id)).all()
        )
    by_keyword = {link.keyword_id: link for link in existing_links}
    wanted = {keyword.id for keyword in keywords}
    for link in existing_links:
        if link.keyword_id not in wanted:
            session.delete(link)
    for position, keyword in enumerate(keywords):
        link = by_keyword.get(keyword.id)
        if link is None:
            session.add(PaperKeyword(paper_id=paper_id, keyword_id=keyword.id, position=position))
        else:
            link.position = position
    return [keyword.name for keyword in keywords]


def sync_all_paper_keywords(session: Session) -> int:
    """Backfill/repair normalized keywords from all Paper.tags_json values."""
    papers = session.scalars(select(Paper).order_by(Paper.position.asc(), Paper.id.asc())).all()
    cache = {row.normalized: row for row in session.scalars(select(Keyword)).all()}
    links_by_paper: dict[str, list[PaperKeyword]] = {}
    for link in session.scalars(select(PaperKeyword)).all():
        links_by_paper.setdefault(link.paper_id, []).append(link)
    for paper in papers:
        sync_paper_keywords(
            session,
            paper.id,
            _paper_tags(paper),
            cache=cache,
            existing_links=links_by_paper.get(paper.id, []),
        )
    session.flush()
    used_ids = set(session.scalars(select(PaperKeyword.keyword_id)).all())
    for keyword in list(cache.values()):
        if keyword.id not in used_ids:
            session.delete(keyword)
    return len(papers)


def db_path_from(value: str | Path | None = None) -> Path:
    return Path(value).expanduser().resolve() if value else paths.resolve_db_path()


def get_engine(value: str | Path | None = None) -> Engine:
    """Return a cached SQLite engine with foreign keys enabled."""
    path = db_path_from(value)
    key = str(path)
    if key not in _ENGINES:
        path.parent.mkdir(parents=True, exist_ok=True)
        engine = create_engine(
            f"sqlite:///{path.as_posix()}",
            connect_args={"timeout": 15},
            future=True,
        )

        @event.listens_for(engine, "connect")
        def _set_sqlite_pragmas(dbapi_connection: Any, _connection_record: Any) -> None:
            cursor = dbapi_connection.cursor()
            cursor.execute("PRAGMA foreign_keys=ON")
            cursor.execute("PRAGMA journal_mode=WAL")
            cursor.close()

        _ENGINES[key] = engine
    return _ENGINES[key]


def init_db(value: str | Path | None = None) -> None:
    """Create the complete schema and safe default metadata for a new install."""
    engine = get_engine(value)
    Base.metadata.create_all(engine)
    defaults = {
        "title": "DailyPaper",
        "subtitle": "本地论文推荐与阅读跟踪",
        "description": "从公开文献来源采集论文，按个人兴趣组织阅读。",
        "timezone": "Asia/Shanghai",
        "schedule": "每日 06:00",
        "updatedAt": utc_now(),
    }
    with Session(engine) as session, session.begin():
        for key, value in defaults.items():
            if session.get(Meta, key) is None:
                session.add(Meta(key=key, value=value))
        sync_all_paper_keywords(session)
    if os.name == "posix":
        Path(engine.url.database).chmod(stat.S_IRUSR | stat.S_IWUSR)


def get_sessionmaker(value: str | Path | None = None) -> sessionmaker[Session]:
    path = db_path_from(value)
    key = str(path)
    if key not in _SESSIONMAKERS:
        init_db(path)
        _SESSIONMAKERS[key] = sessionmaker(bind=get_engine(path), expire_on_commit=False)
    return _SESSIONMAKERS[key]


def dispose_engine(value: str | Path | None = None) -> None:
    """Dispose a cached engine and session factory (useful for tests)."""
    key = str(db_path_from(value))
    _SESSIONMAKERS.pop(key, None)
    engine = _ENGINES.pop(key, None)
    if engine is not None:
        engine.dispose()


@contextmanager
def open_session(value: str | Path | None = None) -> Iterator[Session]:
    session = get_sessionmaker(value)()
    try:
        yield session
    finally:
        session.close()


def _row_to_paper(paper: Paper, insight: PaperInsight | None = None) -> dict[str, Any]:
    item: dict[str, Any] = {
        "id": paper.id,
        "runDate": paper.run_date,
        "published": paper.published,
        "journal": paper.journal,
        "journalGroup": paper.journal_group,
        "title": paper.title,
        "doi": paper.doi,
        "method": paper.method,
        "contribution": paper.contribution,
        "dataCode": paper.data_code,
        "availability": paper.availability,
        "links": json.loads(paper.links_json),
        "tags": json.loads(paper.tags_json),
    }
    if paper.short_title:
        item["shortTitle"] = paper.short_title
    for attribute, field in (
        ("abstract", "abstract"),
        ("pdf_url", "pdfUrl"),
        ("oa_url", "oaUrl"),
        ("pdf_checked_at", "pdfCheckedAt"),
        ("abstract_zh", "abstractZh"),
        ("translated_at", "translatedAt"),
        ("translation_model", "translationModel"),
    ):
        value = getattr(paper, attribute)
        if value:
            item[field] = value
    if insight is not None:
        for attribute, field in (
            ("method_generated_at", "methodGeneratedAt"),
            ("contribution_generated_at", "contributionGeneratedAt"),
            ("model", "insightModel"),
            ("supplementary_url", "supplementaryUrl"),
        ):
            value = getattr(insight, attribute)
            if value:
                item[field] = value
    if paper.pool_only:
        item["poolOnly"] = True
    collected_date = paper.run_date
    if paper.pool_added_at:
        item["poolAddedAt"] = paper.pool_added_at
        if paper.pool_only:
            try:
                collected_date = (
                    dt.datetime.fromisoformat(paper.pool_added_at.replace("Z", "+00:00"))
                    .astimezone(dt.timezone(dt.timedelta(hours=8)))
                    .date()
                    .isoformat()
                )
            except ValueError:
                collected_date = paper.run_date
    item["collectedDate"] = collected_date
    return item


def _row_to_run(run: Run) -> dict[str, Any]:
    return {
        "date": run.date,
        "label": run.label,
        "runAt": run.run_at,
        "window": {
            "start": run.window_start,
            "end": run.window_end,
            "label": run.window_label,
        },
        "summary": run.summary,
        "conclusion": run.conclusion,
        "sourcesNote": run.sources_note,
        "checkedJournals": json.loads(run.checked_journals_json),
    }


def load_papers(session: Session) -> list[dict[str, Any]]:
    papers = session.scalars(select(Paper).order_by(Paper.position.asc(), Paper.id.asc())).all()
    insights = {row.paper_id: row for row in session.scalars(select(PaperInsight)).all()}
    return [_row_to_paper(paper, insights.get(paper.id)) for paper in papers]


def load_runs(session: Session) -> list[dict[str, Any]]:
    runs = session.scalars(select(Run).order_by(Run.date.desc())).all()
    return [_row_to_run(run) for run in runs]


def load_journals(session: Session) -> dict[str, list[str]]:
    journals: dict[str, list[str]] = {"core": [], "extended": [], "flagship": []}
    for journal in session.scalars(select(Journal).order_by(Journal.position.asc())).all():
        journals.setdefault(journal.tier, []).append(journal.name)
    return journals


def load_ratings(session: Session) -> tuple[dict[str, int], str | None]:
    rows = session.scalars(select(Feedback).order_by(Feedback.updated_at.asc(), Feedback.paper_id.asc())).all()
    ratings = {row.paper_id: int(row.rating) for row in rows}
    updated = rows[-1].updated_at if rows else None
    return ratings, updated


def load_daily_recommendations(session: Session) -> dict[str, dict[str, Any]]:
    rows = session.scalars(
        select(DailyRecommendation).order_by(DailyRecommendation.recommend_date.desc())
    ).all()
    return {
        row.recommend_date: {
            "date": row.recommend_date,
            "createdAt": row.created_at,
            "poolCount": row.pool_count,
            "targetSize": row.target_size,
            "recommendedIds": json.loads(row.recommended_json),
        }
        for row in rows
    }


def load_favorites(session: Session) -> list[dict[str, Any]]:
    rows = session.scalars(
        select(Favorite).order_by(Favorite.created_at.desc(), Favorite.paper_id.asc())
    ).all()
    return [
        {
            "paperId": row.paper_id,
            "folder": row.folder,
            "note": row.note,
            "createdAt": row.created_at,
            "updatedAt": row.updated_at,
        }
        for row in rows
    ]
