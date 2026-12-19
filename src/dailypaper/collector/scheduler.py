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

from dailypaper.collector.config import CollectorConfig, save_schedule_config, schedule_times_from_config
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
        self._last_scheduled_slot: tuple[str, int] | None = None

    @property
    def schedule_times(self) -> list[str]:
        return schedule_times_from_config(self.config.schedule)

    @property
    def scheduled_hour(self) -> int:
        return int(self.schedule_times[0].split(":")[0])

    @property
    def enabled(self) -> bool:
        return bool(self.config.schedule.get("enabled", True))

    @staticmethod
    def _slot_minutes(value: str) -> int:
        hour, minute = value.split(":")
        return int(hour) * 60 + int(minute)

    def schedule_state(self) -> dict[str, Any]:
        return {
            "enabled": self.enabled,
            "times": self.schedule_times,
            "scheduledHour": self.scheduled_hour,
            "nextRunAt": self._next_run_at(),
        }

    def update_schedule(self, times: list[str], enabled: bool | None = None) -> dict[str, Any]:
        saved = save_schedule_config(times, enabled)
        self.config.schedule = dict(self.config.schedule)
        self.config.schedule.update({
            "enabled": saved["enabled"],
            "times": saved["times"],
            "hour": saved["hour"],
        })
        return self.schedule_state()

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
            "schedule": self.schedule_state(),
            "lastRunAt": state.get("lastRunAt"),
            "nextRunAt": self._next_run_at(),
            "lastReport": self._last_report or previous_report,
            "lastError": self._last_error or state.get("lastError"),
            "progress": self._progress.snapshot() if self._progress is not None else None,
        }

    def _next_run_at(self) -> str:
        now = _shanghai_now()
        candidates: list[dt.datetime] = []
        for value in self.schedule_times:
            hour, minute = (int(part) for part in value.split(":"))
            target = now.replace(hour=hour, minute=minute, second=0, microsecond=0)
            if target <= now:
                target += dt.timedelta(days=1)
            candidates.append(target)
        return min(candidates).isoformat()

    def _latest_due_slot(self, now: dt.datetime) -> int | None:
        current = now.hour * 60 + now.minute
        due = [self._slot_minutes(value) for value in self.schedule_times if self._slot_minutes(value) <= current]
        return max(due) if due else None

    def _due(self, now: dt.datetime | None = None) -> bool:
        if not self.enabled:
            return False
        current_time = now or _shanghai_now()
        latest_slot = self._latest_due_slot(current_time)
        if latest_slot is None:
            return False
        today = current_time.date().isoformat()
        marker = self._last_scheduled_slot
        if marker is not None and marker[0] == today and marker[1] >= latest_slot:
            return False
        state = load_state()
        last = state.get("lastRunAt")
        if last:
            try:
                last_dt = dt.datetime.fromisoformat(str(last).replace("Z", "+00:00")).astimezone(
                    dt.timezone(dt.timedelta(hours=8))
                )
                if last_dt.date().isoformat() == today and last_dt.hour * 60 + last_dt.minute >= latest_slot:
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
                now = _shanghai_now()
                if not self._due(now):
                    continue
                slot = self._latest_due_slot(now)
                result = self.trigger(apply=True)
                if result.get("ok") and slot is not None:
                    self._last_scheduled_slot = (now.date().isoformat(), slot)

        self._thread = threading.Thread(target=loop, name="dailypaper-collector-timer", daemon=True)
        self._thread.start()

    def stop(self) -> None:
        """Signal the timer thread to stop (does not abort a running collection)."""
        self._stop.set()
