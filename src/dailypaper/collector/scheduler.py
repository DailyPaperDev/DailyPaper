"""Background scheduler and manual trigger for paper collection.

Collection is synchronous and network-bound, so it runs in a daemon thread.
A single re-entrant lock guarantees only one collection runs at a time, whether
it was started by the timer or by the manual API trigger.  A periodic timer
checks whether the configured daily window has passed and triggers a run.
"""

from __future__ import annotations

import datetime as dt
import threading
import traceback
from typing import Any, Callable

from sqlalchemy import select

from dailypaper.collector.config import CollectorConfig
from dailypaper.collector.models import RunReport
from dailypaper.collector.progress import CollectionProgress
from dailypaper.collector.service import collect
from dailypaper.collector.state import load_journal_selection, load_state, save_state
from dailypaper.db import db_path_from, open_session


def _shanghai_now() -> dt.datetime:
    return dt.datetime.now(dt.timezone(dt.timedelta(hours=8)))


class CollectorManager:
    """Owns scheduling state, a run lock and the last run report."""

    def __init__(
        self,
        config: CollectorConfig,
        *,
        db_path: Any = None,
        on_finish: Callable[[RunReport], None] | None = None,
    ) -> None:
        self.config = config
        self.db_path = db_path_from(db_path)
        self.on_finish = on_finish
        self._lock = threading.Lock()
        self._running = False
        self._last_report: dict[str, Any] | None = None
        self._last_error: str | None = None
        self._progress: CollectionProgress | None = None
        self._stop = threading.Event()
        self._thread: threading.Thread | None = None
        self._last_scheduled_day: str | None = None

    @property
    def scheduled_hour(self) -> int:
        try:
            return int(self.config.schedule.get("hour", 6))
        except (TypeError, ValueError):
            return 6

    @property
    def enabled(self) -> bool:
        return bool(self.config.schedule.get("enabled", True))

    def status(self) -> dict[str, Any]:
        state = load_state()
        from dailypaper.db import Paper

        with open_session(self.db_path) as session:
            paper_count = len(session.scalars(select(Paper.id)).all())
        history = state.get("runs")
        previous_report = history[0] if isinstance(history, list) and history else None
        return {
            "ok": True,
            "enabled": self.enabled,
            "running": self._running,
            "hasPapers": paper_count > 0,
            "paperCount": paper_count,
            "scheduledHour": self.scheduled_hour,
            "lastRunAt": state.get("lastRunAt"),
            "nextRunAt": self._next_run_at(),
            "lastReport": self._last_report or previous_report,
            "lastError": self._last_error or state.get("lastError"),
            "progress": self._progress.snapshot() if self._progress is not None else None,
        }

    def _next_run_at(self) -> str:
        now = _shanghai_now()
        target = now.replace(hour=self.scheduled_hour, minute=0, second=0, microsecond=0)
        if target <= now:
            target += dt.timedelta(days=1)
        return target.isoformat()

    def _due(self) -> bool:
        now = _shanghai_now()
        if now.hour < self.scheduled_hour:
            return False
        today = now.date().isoformat()
        if self._last_scheduled_day == today:
            return False
        state = load_state()
        last = state.get("lastRunAt")
        if last:
            try:
                last_day = dt.datetime.fromisoformat(last.replace("Z", "+00:00")).astimezone(
                    dt.timezone(dt.timedelta(hours=8))
                ).date().isoformat()
                if last_day == today:
                    return False
            except ValueError:
                pass
        return True

    def trigger(
        self,
        *,
        apply: bool = True,
        source: str | None = None,
        journals: list[str] | None = None,
    ) -> dict[str, Any]:
        """Trigger a collection.  Returns 409 if one is already running."""
        if not self._lock.acquire(blocking=False):
            return {"ok": False, "error": "已有采集任务正在运行", "running": True}
        self._running = True
        self._last_error = None
        progress = CollectionProgress()
        self._progress = progress

        selected_journals = load_journal_selection() if journals is None else journals

        def worker() -> None:
            try:
                report = collect(
                    apply=apply, source=source, db_path=self.db_path,
                    journals=selected_journals, progress=progress,
                )
                self._last_report = report.as_dict()
                self._last_scheduled_day = _shanghai_now().date().isoformat()
                if self.on_finish:
                    self.on_finish(report)
            except Exception as exc:  # noqa: BLE001 - isolate background failures
                self._last_error = f"{type(exc).__name__}: {exc}"
                progress.fail(self._last_error)
                print(f"[collector] {self._last_error}\n{traceback.format_exc()}", file=__import__("sys").stderr)
                state = load_state()
                state["lastError"] = self._last_error
                try:
                    save_state(state)
                except OSError as state_exc:
                    print(f"[collector] cannot persist error status: {state_exc}", file=__import__("sys").stderr)
            finally:
                self._running = False
                self._lock.release()

        threading.Thread(target=worker, name="dailypaper-collector", daemon=True).start()
        return {"ok": True, "running": True, "message": "采集任务已启动"}

    def start(self) -> None:
        """Start the periodic timer thread (safe to call once)."""
        if self._thread and self._thread.is_alive():
            return

        def loop() -> None:
            while not self._stop.wait(30):
                if self.enabled and self._due():
                    self.trigger(apply=True)

        self._thread = threading.Thread(target=loop, name="dailypaper-collector-timer", daemon=True)
        self._thread.start()

    def stop(self) -> None:
        """Signal the timer thread to stop (does not abort a running collection)."""
        self._stop.set()
