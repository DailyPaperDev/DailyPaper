"""Paper-pool domain rules shared by the pool page, state and daily recommendations.

A paper's pool day is its collection date (``collectedDate``).  The pool is
complete: ``poolOnly`` papers and 1-star ("不感兴趣") papers are never excluded
from the day or from daily recommendation candidates.
"""

from __future__ import annotations

from typing import Any

POOL_SORTS = (
    "published",
    "published_asc",
    "collected",
    "interest",
    "curated",
    "journal",
)
DEFAULT_POOL_SORT = "published"


def pool_day(paper: dict[str, Any]) -> str:
    """Canonical collection day used by the pool and daily recommendations."""
    return str(paper.get("collectedDate") or paper.get("runDate") or "")


def papers_for_day(papers: list[dict[str, Any]], day: str) -> list[dict[str, Any]]:
    """Every paper in the pool for one collection day."""
    return [paper for paper in papers if pool_day(paper) == day]


def list_days(papers: list[dict[str, Any]]) -> list[str]:
    """Collection days present in the pool, newest first."""
    return sorted({day for paper in papers if (day := pool_day(paper))}, reverse=True)


def group_ids_by_day(papers: list[dict[str, Any]]) -> dict[str, list[str]]:
    """Group paper ids by pool day while preserving source order within each day."""
    grouped: dict[str, list[str]] = {}
    for paper in papers:
        grouped.setdefault(pool_day(paper), []).append(paper["id"])
    return grouped


class _Desc:
    """Sort helper for descending string values (stable and prefix-safe)."""

    __slots__ = ("value",)

    def __init__(self, value: str) -> None:
        self.value = value

    def __lt__(self, other: "_Desc") -> bool:
        return self.value > other.value

    def __eq__(self, other: object) -> bool:
        return isinstance(other, _Desc) and self.value == other.value


def _interest_tier(paper: dict[str, Any], ratings: dict[str, int]) -> float:
    rating = ratings.get(paper["id"], 0)
    if 1 <= rating <= 5:
        return float(rating)
    return 3.5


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


def sort_papers(
    pairs: list[tuple[int, dict[str, Any]]],
    sort: str,
    ratings: dict[str, int],
    recommendation: dict[str, Any],
) -> list[dict[str, Any]]:
    """Order pool papers by one of :data:`POOL_SORTS` (unknown sorts use default)."""
    sort_value = sort if sort in POOL_SORTS else DEFAULT_POOL_SORT
    if sort_value == "interest":
        return _sort_interest(pairs, ratings, recommendation)
    if sort_value == "curated":
        return [paper for _, paper in sorted(pairs, key=_curated_key)]
    if sort_value == "collected":
        return [
            paper for _, paper in sorted(
                pairs,
                key=lambda item: (_Desc(pool_day(item[1])), item[0]),
            )
        ]
    if sort_value == "published":
        return [
            paper for _, paper in sorted(
                pairs,
                key=lambda item: (_Desc(str(item[1].get("published") or "")), item[0]),
            )
        ]
    if sort_value == "published_asc":
        return [
            paper for _, paper in sorted(
                pairs,
                key=lambda item: (
                    0 if item[1].get("published") else 1,
                    str(item[1].get("published") or ""),
                    item[0],
                ),
            )
        ]
    return [
        paper for _, paper in sorted(
            pairs,
            key=lambda item: (
                (item[1].get("journal") or "").lower(),
                _Desc(pool_day(item[1])),
                item[0],
            ),
        )
    ]
