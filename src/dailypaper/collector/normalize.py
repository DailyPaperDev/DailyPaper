"""Pure normalization helpers: stable IDs, de-dup keys, dates and text.

Everything in this module is side-effect free so it can be unit tested with
offline fixtures and reused by every provider.
"""

from __future__ import annotations

import datetime as dt
import hashlib
import re
import unicodedata
from typing import Any

_MONTHS = {
    "jan": 1, "feb": 2, "mar": 3, "apr": 4, "may": 5, "jun": 6,
    "jul": 7, "aug": 8, "sep": 9, "oct": 10, "nov": 11, "dec": 12,
}
_DOI_PREFIX = re.compile(r"^(?:https?://(?:dx\.)?doi\.org/|doi:\s*)", re.IGNORECASE)
_NON_ALNUM = re.compile(r"[^0-9a-z]+")
_DATE_RE = re.compile(r"(\d{4})[-/]?(\d{1,2})?[-/]?(\d{1,2})?")


def clean_text(value: Any) -> str:
    """Collapse all whitespace runs into single spaces and strip edges."""
    if value is None:
        return ""
    return re.sub(r"\s+", " ", str(value)).strip()


def normalize_doi(value: Any) -> str:
    """Lowercase DOI without URL prefix, surrounding punctuation or whitespace."""
    doi = clean_text(value)
    doi = _DOI_PREFIX.sub("", doi).strip().rstrip(".,;")
    return doi.lower()


def normalize_title(value: Any) -> str:
    """Unicode-normalized, punctuation-insensitive, lowercase title for dedup."""
    title = unicodedata.normalize("NFKD", clean_text(value)).lower()
    title = "".join(char for char in title if not unicodedata.combining(char))
    return _NON_ALNUM.sub(" ", title).strip()


def dedup_keys(doi: str, title: str) -> set[str]:
    """Return the normalized DOI and title keys used for de-duplication."""
    keys: set[str] = set()
    normalized_doi = normalize_doi(doi)
    normalized_title = normalize_title(title)
    if normalized_doi:
        keys.add(f"doi:{normalized_doi}")
    if normalized_title:
        keys.add(f"title:{normalized_title}")
    return keys


def make_paper_id(doi: str, title: str, source: str, source_id: str) -> str:
    """Build a deterministic, ASCII, collision-resistant pool id.

    Seed is the normalized DOI first, then source id, so the same paper seen
    twice yields the same id regardless of which source reported it first.
    """
    seed = normalize_doi(doi) or clean_text(source_id) or normalize_title(title)
    digest = hashlib.sha1(seed.encode("utf-8")).hexdigest()[:12]
    return f"pool-{digest}"


def auto_tags(text: str, rules: list[dict[str, Any]], limit: int = 8, fallback: str = "基因组分析") -> list[str]:
    """Assign topic tags from public keyword rules; never empty.

    Rules are plain ``{"tag": ..., "keywords": [...]}`` dicts loaded from the
    public config.  Matching is a simple case-insensitive substring check.
    """
    lowered = clean_text(text).lower()
    tags: list[str] = []
    for rule in rules:
        tag = clean_text(rule.get("tag"))
        keywords = [clean_text(k).lower() for k in rule.get("keywords", []) if clean_text(k)]
        if tag and any(keyword in lowered for keyword in keywords):
            tags.append(tag)
    return tags[:limit] or [fallback]


def parse_date(value: Any) -> str:
    """Parse a date-like value into ISO ``YYYY-MM-DD``; empty string on failure."""
    text = clean_text(value)
    if not text:
        return ""
    try:
        return dt.date.fromisoformat(text[:10]).isoformat()
    except ValueError:
        pass
    match = _DATE_RE.search(text)
    if not match:
        return ""
    year, month, day = match.group(1), match.group(2) or "1", match.group(3) or "1"
    try:
        return dt.date(int(year), int(month), int(day)).isoformat()
    except ValueError:
        return ""


def parse_pubmed_date(parts: dict[str, str]) -> str:
    """Parse PubMed ``PubDate``/``ArticleDate`` child parts into ISO date."""
    year = clean_text(parts.get("year"))
    month_text = clean_text(parts.get("month"))
    day = clean_text(parts.get("day")) or "1"
    medline = clean_text(parts.get("medline"))
    if year and month_text:
        month = _MONTHS.get(month_text[:3].lower())
        if month is None and month_text.isdigit():
            month = int(month_text)
        if month is not None:
            try:
                return dt.date(int(year), month, int(day)).isoformat()
            except ValueError:
                return year
    if medline:
        match = _DATE_RE.search(medline)
        if match:
            return parse_date(match.group(0))
    return year if year else ""


def require_abstract(value: Any, minimum: int = 80) -> str:
    """Return a cleaned abstract only when it meets the content validator minimum."""
    text = clean_text(value)
    return text if len(text) >= minimum else ""


def first_http_url(*values: Any) -> str:
    """Return the first value that is an http(s) URL."""
    for value in values:
        text = clean_text(value)
        if text.startswith(("https://", "http://")):
            return text
    return ""
