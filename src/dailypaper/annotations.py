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
MAX_QUADS = 200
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


def _public(row: PdfAnnotation) -> dict[str, Any]:
    try:
        quads = json.loads(row.quads_json)
    except (TypeError, ValueError):
        quads = []
    return {
        "id": row.id,
        "paperId": row.paper_id,
        "pageIndex": row.page_index,
        "kind": row.kind,
        "color": row.color,
        "quads": quads,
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
    quads = _clean_quads(payload.get("quads"))
    page_index = _clean_page_index(payload.get("pageIndex"))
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
            page_index=page_index,
            kind=kind,
            color=color,
            quads_json=json.dumps(quads, separators=(",", ":")),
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
