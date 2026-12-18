"""Typed data structures shared across the collector pipeline."""

from __future__ import annotations

import datetime as dt
from dataclasses import dataclass, field
from typing import Any


def utc_now() -> str:
    return dt.datetime.now(dt.timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z")


@dataclass
class CollectedPaper:
    """A normalized candidate, ready to become a ``poolOnly`` database row.

    Only verifiable metadata is stored here.  ``method`` and ``contribution``
    are deliberately absent: the collector never invents curated content.
    """

    id: str
    title: str
    doi: str
    journal: str
    journal_group: str
    published: str
    abstract: str
    tags: list[str] = field(default_factory=list)
    collected_date: str = ""
    source: str = ""
    source_id: str = ""
    short_title: str = ""
    links: list[dict[str, str]] = field(default_factory=list)

    def to_dict(self) -> dict[str, Any]:
        """Render normalized metadata for local staging and API responses."""
        entry: dict[str, Any] = {
            "id": self.id,
            "published": self.published,
            "journal": self.journal,
            "journalGroup": self.journal_group,
            "title": self.title,
            "doi": self.doi,
            "abstract": self.abstract,
            "tags": list(self.tags),
        }
        if self.short_title:
            entry["shortTitle"] = self.short_title
        if self.collected_date:
            entry["collectedDate"] = self.collected_date
        return entry


@dataclass
class ProviderReport:
    """Outcome of a single provider run (success or isolated failure)."""

    source: str
    requests: int = 0
    raw_hits: int = 0
    candidates: list[CollectedPaper] = field(default_factory=list)
    error: str | None = None

    @property
    def ok(self) -> bool:
        return self.error is None

    def as_dict(self) -> dict[str, Any]:
        return {
            "source": self.source,
            "ok": self.ok,
            "requests": self.requests,
            "rawHits": self.raw_hits,
            "newCandidates": len(self.candidates),
            "error": self.error,
        }


@dataclass
class RunReport:
    """Summary of a full collection run, printed by the CLI and saved to state."""

    dry_run: bool
    since: str
    until: str
    collected_date: str
    journals: list[str] = field(default_factory=list)
    sources: list[ProviderReport] = field(default_factory=list)
    raw_hits: int = 0
    deduplicated: int = 0
    skipped_late: int = 0
    new_candidates: list[CollectedPaper] = field(default_factory=list)
    applied: int = 0
    staging_path: str = ""
    started_at: str = field(default_factory=utc_now)

    def as_dict(self) -> dict[str, Any]:
        return {
            "dryRun": self.dry_run,
            "since": self.since,
            "until": self.until,
            "collectedDate": self.collected_date,
            "journals": list(self.journals),
            "startedAt": self.started_at,
            "sources": [source.as_dict() for source in self.sources],
            "rawHits": self.raw_hits,
            "deduplicated": self.deduplicated,
            "skippedLate": self.skipped_late,
            "newCount": len(self.new_candidates),
            "applied": self.applied,
            "stagingPath": self.staging_path,
        }
