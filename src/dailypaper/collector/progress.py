"""Thread-safe collection progress snapshots exposed by the collector API."""

from __future__ import annotations

import threading
from dataclasses import dataclass
from typing import Any, Iterable

from dailypaper.collector.models import utc_now


@dataclass
class SourceProgress:
    """Progress for one public literature source."""

    source: str
    status: str = "pending"
    percent: int = 0
    message: str = "等待检索"
    raw_hits: int = 0
    candidates: int = 0
    error: str | None = None

    def as_dict(self) -> dict[str, Any]:
        return {
            "source": self.source,
            "status": self.status,
            "percent": self.percent,
            "message": self.message,
            "rawHits": self.raw_hits,
            "candidates": self.candidates,
            "error": self.error,
        }


class CollectionProgress:
    """Track overall and per-source collection progress across worker threads."""

    def __init__(self, sources: Iterable[str] | None = None) -> None:
        self._lock = threading.Lock()
        self._active = True
        self._stage = "starting"
        self._message = "准备采集公开来源…"
        self._percent = 2
        self._started_at = utc_now()
        self._order: list[str] = []
        self._sources: dict[str, SourceProgress] = {}
        for source in sources or []:
            self._add_locked(source)

    def _add_locked(self, source: str) -> SourceProgress:
        entry = self._sources.get(source)
        if entry is None:
            entry = SourceProgress(source=source)
            self._sources[source] = entry
            self._order.append(source)
        return entry

    def set_sources(self, sources: Iterable[str]) -> None:
        with self._lock:
            for source in sources:
                self._add_locked(source)
            self._recompute_locked()

    def _recompute_locked(self) -> None:
        if self._stage in ("deduplicating", "saving", "done", "failed"):
            return
        if not self._order:
            self._percent = max(self._percent, 2)
            return
        total = 0.0
        for name in self._order:
            entry = self._sources[name]
            if entry.status in ("done", "failed"):
                total += 1.0
            else:
                total += max(0, min(100, entry.percent)) / 100.0
        average = total / len(self._order)
        self._stage = "collecting"
        self._percent = int(5 + 80 * average)

    def begin_source(self, source: str) -> None:
        with self._lock:
            entry = self._add_locked(source)
            entry.status = "running"
            entry.percent = max(entry.percent, 5)
            entry.message = "开始检索…"
            self._recompute_locked()

    def update_source(
        self,
        source: str,
        *,
        percent: int | None = None,
        message: str | None = None,
        raw_hits: int | None = None,
        candidates: int | None = None,
    ) -> None:
        with self._lock:
            entry = self._add_locked(source)
            if entry.status == "pending":
                entry.status = "running"
            if percent is not None:
                entry.percent = max(entry.percent, max(0, min(99, int(percent))))
            if message is not None:
                entry.message = message
            if raw_hits is not None:
                entry.raw_hits = raw_hits
            if candidates is not None:
                entry.candidates = candidates
            self._recompute_locked()

    def finish_source(self, source: str, report: Any) -> None:
        with self._lock:
            entry = self._add_locked(source)
            entry.status = "done" if getattr(report, "ok", True) else "failed"
            entry.percent = 100
            entry.raw_hits = int(getattr(report, "raw_hits", entry.raw_hits) or 0)
            entry.candidates = len(getattr(report, "candidates", []) or [])
            entry.error = getattr(report, "error", None)
            if entry.error:
                entry.message = f"失败：{entry.error}"
            else:
                entry.message = f"完成：命中 {entry.raw_hits} 条，候选 {entry.candidates} 篇"
            self._recompute_locked()

    def set_stage(self, stage: str, message: str, *, percent: int | None = None) -> None:
        with self._lock:
            self._stage = stage
            self._message = message
            if percent is not None:
                self._percent = max(0, min(100, int(percent)))

    def complete(self, message: str = "采集完成") -> None:
        with self._lock:
            self._active = False
            self._stage = "done"
            self._message = message
            self._percent = 100

    def fail(self, message: str) -> None:
        with self._lock:
            self._active = False
            self._stage = "failed"
            self._message = message
            for entry in self._sources.values():
                if entry.status in ("pending", "running"):
                    entry.status = "failed"
                    entry.error = message
                    entry.message = f"失败：{message}"

    @property
    def active(self) -> bool:
        with self._lock:
            return self._active

    def snapshot(self) -> dict[str, Any]:
        with self._lock:
            return {
                "active": self._active,
                "stage": self._stage,
                "message": self._message,
                "percent": self._percent,
                "startedAt": self._started_at,
                "sources": [self._sources[name].as_dict() for name in self._order],
            }
