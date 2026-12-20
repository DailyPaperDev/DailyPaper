"""CRUD for reader markup and notes attached to locally stored PDFs.

Annotations live in the application database, never written into the original
PDF. Coordinates are stored as page-space quads (four corners, eight numbers)
so the frontend can redraw them at any zoom or rotation.
"""

from __future__ import annotations

import json
import math
import re
import uuid
from pathlib import Path
from typing import Any

from sqlalchemy import select

from dailypaper.db import Paper, PdfAnnotation, open_session, utc_now

ANNOTATION_KINDS = ("highlight", "underline", "strikeout")
COLOR_RE = re.compile(r"^#[0-9a-fA-F]{6}$")
MAX_QUADS = 2000
MAX_PAGES = 100
MAX_COORD = 1_000_000.0
MAX_QUOTE = 4000
MAX_NOTE = 10000
MAX_CONTEXT = 256


class AnnotationValidationError(ValueError):
    """Safe, user-facing annotation validation failure."""


class AnnotationNotFound(Exception):
    """The paper or annotation does not exist."""


def _clean_text(value: Any, name: str, limit: int, *, strip: bool) -> str:
    if not isinstance(value, str):
        raise AnnotationValidationError(f"{name} 必须是字符串")
    text = value.strip() if strip else value
    if len(text) > limit:
        raise AnnotationValidationError(f"{name} 不能超过 {limit} 个字符")
    return text


def _clean_quads(value: Any) -> list[list[float]]:
    if not isinstance(value, (list, tuple)) or not value:
        raise AnnotationValidationError("quads 必须是非空数组")
    if len(value) > MAX_QUADS:
        raise AnnotationValidationError(f"quads 最多允许 {MAX_QUADS} 个选区")
    cleaned: list[list[float]] = []
    for quad in value:
        if not isinstance(quad, (list, tuple)) or len(quad) != 8:
            raise AnnotationValidationError("每个 quad 必须包含 8 个坐标值")
        numbers: list[float] = []
        for raw in quad:
            if isinstance(raw, bool) or not isinstance(raw, (int, float)):
                raise AnnotationValidationError("quad 坐标必须是数字")
            number = float(raw)
            if not math.isfinite(number) or number < 0 or number > MAX_COORD:
                raise AnnotationValidationError("quad 坐标超出有效范围")
            numbers.append(round(number, 4))
        cleaned.append(numbers)
    return cleaned


def _clean_color(value: Any) -> str:
    if not isinstance(value, str) or not COLOR_RE.fullmatch(value):
        raise AnnotationValidationError("颜色必须是 #RRGGBB 格式")
    return value.lower()


def _clean_page_index(value: Any) -> int:
    if isinstance(value, bool) or not isinstance(value, int) or value < 0 or value > 100000:
        raise AnnotationValidationError("pageIndex 必须是非负整数")
    return value


def _clean_pages(value: Any) -> list[dict[str, Any]]:
    if not isinstance(value, (list, tuple)) or not value:
        raise AnnotationValidationError("pages 必须是非空数组")
    if len(value) > MAX_PAGES:
        raise AnnotationValidationError(f"pages 最多允许 {MAX_PAGES} 页")
    pages: list[dict[str, Any]] = []
    seen: set[int] = set()
    total_quads = 0
    for entry in value:
        if not isinstance(entry, dict):
            raise AnnotationValidationError("每个 page 必须包含 pageIndex 与 quads")
        page_index = _clean_page_index(entry.get("pageIndex"))
        if page_index in seen:
            raise AnnotationValidationError("pages 不能包含重复页码")
        seen.add(page_index)
        quads = _clean_quads(entry.get("quads"))
        total_quads += len(quads)
        if total_quads > MAX_QUADS:
            raise AnnotationValidationError(f"quads 总共最多允许 {MAX_QUADS} 个选区")
        pages.append({"pageIndex": page_index, "quads": quads})
    pages.sort(key=lambda item: item["pageIndex"])
    return pages


def _resolve_pages(payload: dict[str, Any]) -> list[dict[str, Any]]:
    raw_pages = payload.get("pages")
    raw_page_index = payload.get("pageIndex")
    raw_quads = payload.get("quads")
    if raw_pages is not None:
        pages = _clean_pages(raw_pages)
        if raw_page_index is not None or raw_quads is not None:
            if raw_page_index is None or raw_quads is None:
                raise AnnotationValidationError("pageIndex 与 quads 需同时提供")
            legacy_page = _clean_page_index(raw_page_index)
            legacy_quads = _clean_quads(raw_quads)
            first = pages[0]
            if legacy_page != first["pageIndex"] or legacy_quads != first["quads"]:
                raise AnnotationValidationError("pages 首页必须与 pageIndex/quads 一致")
        return pages
    if raw_page_index is None or raw_quads is None:
        raise AnnotationValidationError("需要提供 pages 或 pageIndex/quads")
    return [{
        "pageIndex": _clean_page_index(raw_page_index),
        "quads": _clean_quads(raw_quads),
    }]


def _encode_pages(pages: list[dict[str, Any]]) -> str:
    data: Any = pages[0]["quads"] if len(pages) == 1 else {"version": 2, "pages": pages}
    return json.dumps(data, separators=(",", ":"))


def _decode_pages(row: PdfAnnotation) -> list[dict[str, Any]]:
    try:
        data = json.loads(row.quads_json)
    except (TypeError, ValueError):
        data = []
    if isinstance(data, dict) and isinstance(data.get("pages"), list):
        pages: list[dict[str, Any]] = []
        seen: set[int] = set()
        for entry in data["pages"]:
            if not isinstance(entry, dict):
                continue
            page_index = entry.get("pageIndex")
            quads = entry.get("quads")
            if (
                isinstance(page_index, int)
                and not isinstance(page_index, bool)
                and 0 <= page_index <= 100000
                and page_index not in seen
                and isinstance(quads, list)
                and quads
            ):
                seen.add(page_index)
                pages.append({"pageIndex": page_index, "quads": quads})
        if pages:
            pages.sort(key=lambda item: item["pageIndex"])
            return pages
        return [{"pageIndex": row.page_index, "quads": []}]
    if isinstance(data, list):
        return [{"pageIndex": row.page_index, "quads": data}]
    return [{"pageIndex": row.page_index, "quads": []}]


def _public(row: PdfAnnotation) -> dict[str, Any]:
    pages = _decode_pages(row)
    first = pages[0]
    return {
        "id": row.id,
        "paperId": row.paper_id,
        "pageIndex": first["pageIndex"],
        "kind": row.kind,
        "color": row.color,
        "quads": first["quads"],
        "pages": pages,
        "quote": row.quote,
        "prefix": row.prefix,
        "suffix": row.suffix,
        "note": row.note,
        "createdAt": row.created_at,
        "updatedAt": row.updated_at,
    }


def list_annotations(paper_id: str, db_path: str | Path | None = None) -> list[dict[str, Any]]:
    with open_session(db_path) as session:
        if session.get(Paper, paper_id) is None:
            raise AnnotationNotFound("论文不存在")
        rows = session.scalars(
            select(PdfAnnotation)
            .where(PdfAnnotation.paper_id == paper_id)
            .order_by(PdfAnnotation.page_index.asc(), PdfAnnotation.created_at.asc(), PdfAnnotation.id.asc())
        ).all()
        return [_public(row) for row in rows]


def create_annotation(
    paper_id: str,
    payload: dict[str, Any],
    db_path: str | Path | None = None,
) -> dict[str, Any]:
    kind = payload.get("kind")
    if kind not in ANNOTATION_KINDS:
        raise AnnotationValidationError("kind 必须是 highlight、underline 或 strikeout")
    color = _clean_color(payload.get("color"))
    pages = _resolve_pages(payload)
    quote = _clean_text(payload.get("quote", ""), "quote", MAX_QUOTE, strip=True)
    prefix = _clean_text(payload.get("prefix", ""), "prefix", MAX_CONTEXT, strip=False)
    suffix = _clean_text(payload.get("suffix", ""), "suffix", MAX_CONTEXT, strip=False)
    note = _clean_text(payload.get("note", ""), "note", MAX_NOTE, strip=True)
    now = utc_now()
    with open_session(db_path) as session:
        if session.get(Paper, paper_id) is None:
            raise AnnotationNotFound("论文不存在")
        row = PdfAnnotation(
            id=uuid.uuid4().hex,
            paper_id=paper_id,
            page_index=pages[0]["pageIndex"],
            kind=kind,
            color=color,
            quads_json=_encode_pages(pages),
            quote=quote,
            prefix=prefix,
            suffix=suffix,
            note=note,
            created_at=now,
            updated_at=now,
        )
        session.add(row)
        session.commit()
        return _public(row)


def update_annotation(
    paper_id: str,
    annotation_id: str,
    payload: dict[str, Any],
    db_path: str | Path | None = None,
) -> dict[str, Any]:
    with open_session(db_path) as session:
        row = session.get(PdfAnnotation, annotation_id)
        if row is None or row.paper_id != paper_id:
            raise AnnotationNotFound("标注不存在")
        if "note" in payload and payload["note"] is not None:
            row.note = _clean_text(payload["note"], "note", MAX_NOTE, strip=True)
        if "color" in payload and payload["color"] is not None:
            row.color = _clean_color(payload["color"])
        row.updated_at = utc_now()
        session.commit()
        return _public(row)


def delete_annotation(
    paper_id: str,
    annotation_id: str,
    db_path: str | Path | None = None,
) -> str:
    with open_session(db_path) as session:
        row = session.get(PdfAnnotation, annotation_id)
        if row is None or row.paper_id != paper_id:
            raise AnnotationNotFound("标注不存在")
        session.delete(row)
        session.commit()
    return annotation_id
