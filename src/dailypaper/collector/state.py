"""Local-only staging and collector state (never committed to Git)."""

from __future__ import annotations

import json
import os
import tempfile
from pathlib import Path
from typing import Any

from dailypaper.paths import resolve_data_dir
from dailypaper.collector.models import utc_now


def _collector_dir() -> Path:
    return resolve_data_dir() / "collector"


def _state_path() -> Path:
    return resolve_data_dir() / "collector-state.json"


def _journals_path() -> Path:
    return resolve_data_dir() / "collector-journals.json"


def _atomic_write_json(path: Path, data: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp_name = tempfile.mkstemp(prefix=path.name + ".", suffix=".tmp", dir=str(path.parent))
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as handle:
            json.dump(data, handle, ensure_ascii=False, indent=2)
            handle.write("\n")
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(tmp_name, path)
    finally:
        if os.path.exists(tmp_name):
            os.unlink(tmp_name)


def load_state(path: str | Path | None = None) -> dict[str, Any]:
    """Read collector state; return an empty structure if absent or corrupt."""
    state_path = Path(path).expanduser().resolve() if path else _state_path()
    if not state_path.exists():
        return {"version": 1, "lastRunAt": None, "runs": [], "seenKeys": []}
    try:
        data = json.loads(state_path.read_text(encoding="utf-8"))
        if not isinstance(data, dict):
            raise ValueError("state is not an object")
    except (OSError, ValueError, json.JSONDecodeError):
        return {"version": 1, "lastRunAt": None, "runs": [], "seenKeys": []}
    data.setdefault("version", 1)
    data.setdefault("lastRunAt", None)
    data.setdefault("runs", [])
    data.setdefault("seenKeys", [])
    return data


def save_state(state: dict[str, Any], path: str | Path | None = None) -> None:
    state_path = Path(path).expanduser().resolve() if path else _state_path()
    _atomic_write_json(state_path, state)


def write_staging(report: dict[str, Any], path: str | Path | None = None) -> Path:
    """Persist a run's normalized candidates as a reviewable staging file."""
    staging_path = Path(path).expanduser().resolve() if path else _collector_dir() / "latest.json"
    _atomic_write_json(staging_path, report)
    return staging_path


def load_journal_selection(path: str | Path | None = None) -> list[str] | None:
    """Load the user's journal filter from local runtime config.

    Returns None when no selection has been saved, meaning "collect all tracked
    journals" from the public config.  A saved empty list also returns [] to
    represent an explicit "no journals" state.
    """
    journal_path = Path(path).expanduser().resolve() if path else _journals_path()
    if not journal_path.exists():
        return None
    try:
        data = json.loads(journal_path.read_text(encoding="utf-8"))
        journals = data.get("journals")
        if isinstance(journals, list):
            return [str(name).strip() for name in journals if str(name).strip()]
    except (OSError, ValueError, json.JSONDecodeError):
        pass
    return None


def save_journal_selection(journals: list[str], path: str | Path | None = None) -> None:
    """Persist the journal filter to git-ignored runtime config."""
    journal_path = Path(path).expanduser().resolve() if path else _journals_path()
    _atomic_write_json(journal_path, {
        "version": 1,
        "updatedAt": utc_now(),
        "journals": [str(name).strip() for name in journals if str(name).strip()],
    })


def merge_seen_keys(state: dict[str, Any], keys: list[str]) -> None:
    """Append new dedup keys to state, keeping the list bounded and stable."""
    seen = state.setdefault("seenKeys", [])
    existing = set(seen)
    for key in keys:
        if key not in existing:
            seen.append(key)
            existing.add(key)
    if len(seen) > 20000:
        state["seenKeys"] = seen[-20000:]
