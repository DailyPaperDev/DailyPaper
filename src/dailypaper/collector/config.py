"""Public collector configuration (no secrets, no personal absolute paths)."""

from __future__ import annotations

import json
import os
import re
import shutil
import tempfile
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from dailypaper.config import PROJECT_ROOT
from dailypaper.paths import resolve_data_dir

DEFAULT_CONFIG_PATH = PROJECT_ROOT / "config" / "collector.json"
USER_CONFIG_RELATIVE_PATH = Path("config") / "collector.json"
CONFIG_ENV = "DAILYPAPER_COLLECTOR_CONFIG"
CONTACT_EMAIL_ENV = "DAILYPAPER_COLLECTOR_EMAIL"
DEFAULT_USER_AGENT = "DailyPaper-collector"
SCHEDULE_TIME_RE = re.compile(r"^(?:[01]?\d|2[0-3]):[0-5]\d$")
MAX_SCHEDULE_TIMES = 12


def normalize_schedule_times(values: Any) -> list[str]:
    """Validate and normalize one or more daily HH:MM collection times."""
    if not isinstance(values, (list, tuple)):
        raise ValueError("采集时间必须是时间列表")
    result: set[str] = set()
    for raw in values:
        text = str(raw).strip()
        if not SCHEDULE_TIME_RE.fullmatch(text):
            raise ValueError("采集时间格式必须为 HH:MM（24 小时制）")
        hour, minute = text.split(":")
        result.add(f"{int(hour):02d}:{minute}")
    if not result:
        raise ValueError("至少需要设置一个采集时间")
    if len(result) > MAX_SCHEDULE_TIMES:
        raise ValueError(f"采集时间最多 {MAX_SCHEDULE_TIMES} 个")
    return sorted(result)


def schedule_times_from_config(schedule: Any) -> list[str]:
    """Resolve configured times, falling back to the legacy single hour."""
    source = schedule if isinstance(schedule, dict) else {}
    raw_times = source.get("times")
    if isinstance(raw_times, list) and raw_times:
        try:
            return normalize_schedule_times(raw_times)
        except ValueError:
            pass
    try:
        hour = int(source.get("hour", 6))
    except (TypeError, ValueError):
        hour = 6
    hour = max(0, min(23, hour))
    return [f"{hour:02d}:00"]


@dataclass
class CollectorConfig:
    """Runtime-safe view of the public JSON configuration."""

    keywords: list[str]
    journals: dict[str, list[str]] = field(default_factory=dict)
    journal_issns: dict[str, list[str]] = field(default_factory=dict)
    tag_rules: list[dict[str, Any]] = field(default_factory=list)
    sources: dict[str, dict[str, Any]] = field(default_factory=dict)
    schedule: dict[str, Any] = field(default_factory=dict)
    contact_email: str = ""
    user_agent: str = DEFAULT_USER_AGENT
    timeout: int = 15
    retries: int = 2
    backoff: float = 0.5
    rate_limit: float = 0.5
    max_per_source: int = 25
    window_days: int = 7
    min_abstract_chars: int = 80

    @property
    def tracked_journals(self) -> dict[str, str]:
        """Map every configured journal name to its core/extended group."""
        mapping: dict[str, str] = {}
        for group in ("core", "extended"):
            for name in self.journals.get(group, []):
                mapping[name] = group
        return mapping

    @property
    def all_journals(self) -> list[str]:
        return self.journals.get("core", []) + self.journals.get("extended", [])

    def with_journals(self, selection: list[str] | None) -> "CollectorConfig":
        """Return a copy restricted to the selected journals.

        ``None`` keeps all journals.  Names not in the tracked set are ignored
        so content validation still passes.  Journal groups are preserved.
        """
        if selection is None:
            return self
        picked = set(selection)
        filtered = {
            "core": [name for name in self.journals.get("core", []) if name in picked],
            "extended": [name for name in self.journals.get("extended", []) if name in picked],
        }
        result = CollectorConfig(
            keywords=list(self.keywords),
            journals=filtered,
            journal_issns=dict(self.journal_issns),
            tag_rules=[dict(rule) for rule in self.tag_rules],
            sources={k: dict(v) for k, v in self.sources.items()},
            schedule=dict(self.schedule),
            contact_email=self.contact_email,
            user_agent=self.user_agent,
            timeout=self.timeout,
            retries=self.retries,
            backoff=self.backoff,
            rate_limit=self.rate_limit,
            max_per_source=self.max_per_source,
            window_days=self.window_days,
            min_abstract_chars=self.min_abstract_chars,
        )
        return result


def load_config(path: str | Path | None = None) -> CollectorConfig:
    """Load and validate the public collector configuration file."""
    configured = os.environ.get(CONFIG_ENV, "").strip()
    user_path = resolve_data_dir() / USER_CONFIG_RELATIVE_PATH
    config_path = (
        Path(path).expanduser().resolve()
        if path
        else Path(configured).expanduser().resolve()
        if configured
        else user_path if user_path.is_file() else DEFAULT_CONFIG_PATH
    )
    data: dict[str, Any] = json.loads(config_path.read_text(encoding="utf-8"))
    if not isinstance(data, dict):
        raise ValueError("collector 配置必须是 JSON 对象")

    keywords = [str(item).strip() for item in data.get("keywords", []) if str(item).strip()]
    if not keywords:
        raise ValueError("collector 配置需要至少包含一个非空 keywords 检索词")

    journals = data.get("journals", {})
    if not isinstance(journals, dict):
        raise ValueError("collector.journals 必须是对象")
    journals = {
        group: [str(name).strip() for name in journals.get(group, []) if str(name).strip()]
        for group in ("core", "extended")
    }

    issns_raw = data.get("journalIssns", {})
    if not isinstance(issns_raw, dict):
        issns_raw = {}
    journal_issns = {
        str(name).strip(): [str(issn).strip() for issn in values if str(issn).strip()]
        for name, values in issns_raw.items()
        if isinstance(values, list)
    }

    rules_raw = data.get("tagRules", [])
    tag_rules = [
        {"tag": str(rule.get("tag", "")).strip(), "keywords": [str(k).strip() for k in rule.get("keywords", []) if str(k).strip()]}
        for rule in rules_raw
        if isinstance(rule, dict) and str(rule.get("tag", "")).strip()
    ] if isinstance(rules_raw, list) else []

    sources = data.get("sources", {})
    if not isinstance(sources, dict) or not sources:
        raise ValueError("collector.sources 至少需要配置一个来源")

    schedule = data.get("schedule", {})
    if not isinstance(schedule, dict):
        schedule = {}
    schedule = dict(schedule)
    times = schedule_times_from_config(schedule)
    schedule["times"] = times
    schedule["hour"] = int(times[0].split(":")[0])
    schedule.setdefault("enabled", True)

    # Contact email is optional and may come from the environment.  Never hard
    # code a personal address in the repository or log it.
    contact = os.environ.get(CONTACT_EMAIL_ENV, "").strip() or str(data.get("contactEmail", "")).strip()
    user_agent = str(data.get("userAgent", DEFAULT_USER_AGENT)).strip() or DEFAULT_USER_AGENT

    def as_int(key: str, default: int, minimum: int = 0) -> int:
        value = data.get(key, default)
        try:
            result = int(value)
        except (TypeError, ValueError):
            return default
        return max(minimum, result)

    def as_float(key: str, default: float, minimum: float = 0.0) -> float:
        try:
            return max(minimum, float(data.get(key, default)))
        except (TypeError, ValueError):
            return default

    return CollectorConfig(
        keywords=keywords,
        journals=journals,
        journal_issns=journal_issns,
        tag_rules=tag_rules,
        sources=sources,
        schedule=schedule,
        contact_email=contact,
        user_agent=user_agent,
        timeout=as_int("timeoutSeconds", 15, 1),
        retries=as_int("retries", 2, 0),
        backoff=as_float("backoffSeconds", 0.5),
        rate_limit=as_float("rateLimitSeconds", 0.5),
        max_per_source=as_int("maxPerSource", 25, 1),
        window_days=as_int("windowDays", 7, 1),
        min_abstract_chars=as_int("minAbstractChars", 80, 1),
    )


def ensure_user_config(data_dir: str | Path | None = None) -> Path:
    """Copy the bundled collector defaults into the selected data directory."""
    base = Path(data_dir).expanduser().resolve() if data_dir else resolve_data_dir()
    target = base / USER_CONFIG_RELATIVE_PATH
    if target.exists():
        return target
    target.parent.mkdir(parents=True, exist_ok=True)
    fd, temporary = tempfile.mkstemp(prefix=target.name + ".", suffix=".tmp", dir=target.parent)
    os.close(fd)
    try:
        shutil.copyfile(DEFAULT_CONFIG_PATH, temporary)
        os.replace(temporary, target)
    finally:
        if os.path.exists(temporary):
            os.unlink(temporary)
    return target


def writable_config_path() -> Path:
    """Return the local collector configuration file that user settings update."""
    configured = os.environ.get(CONFIG_ENV, "").strip()
    if configured:
        path = Path(configured).expanduser().resolve()
        if not path.exists():
            path.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(DEFAULT_CONFIG_PATH, path)
        return path
    return ensure_user_config()


def _atomic_write_json(path: Path, data: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, temporary = tempfile.mkstemp(prefix=path.name + ".", suffix=".tmp", dir=str(path.parent))
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as handle:
            json.dump(data, handle, ensure_ascii=False, indent=2)
            handle.write("\n")
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(temporary, path)
    finally:
        if os.path.exists(temporary):
            os.unlink(temporary)


def save_schedule_config(times: list[str], enabled: bool | None = None) -> dict[str, Any]:
    """Persist schedule times/enabled into the user-local collector config."""
    normalized = normalize_schedule_times(times)
    path = writable_config_path()
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        raise ValueError(f"无法读取采集配置：{path}") from exc
    if not isinstance(data, dict):
        raise ValueError("collector 配置必须是 JSON 对象")
    schedule = data.get("schedule")
    if not isinstance(schedule, dict):
        schedule = {}
    schedule = dict(schedule)
    schedule["times"] = normalized
    schedule["hour"] = int(normalized[0].split(":")[0])
    if enabled is not None:
        schedule["enabled"] = bool(enabled)
    else:
        schedule.setdefault("enabled", True)
    data["schedule"] = schedule
    try:
        _atomic_write_json(path, data)
    except OSError as exc:
        raise ValueError(f"保存采集配置失败：{exc}") from exc
    return {"enabled": bool(schedule.get("enabled", True)), "times": normalized, "hour": schedule["hour"]}
