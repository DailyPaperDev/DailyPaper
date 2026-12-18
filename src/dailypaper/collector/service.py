"""Collection orchestration, de-duplication and validated pool application."""

from __future__ import annotations

import datetime as dt
import json
from pathlib import Path
from typing import Any, Callable

from dailypaper.collector.config import CollectorConfig, load_config
from dailypaper.collector.http import Fetcher
from dailypaper.collector.models import CollectedPaper, ProviderReport, RunReport, utc_now
from dailypaper.collector.normalize import dedup_keys
from dailypaper.collector.providers import BaseProvider, build_providers
from dailypaper.collector.state import (
    _atomic_write_json,
    load_state,
    merge_seen_keys,
    save_state,
    write_staging,
)
from dailypaper.config import CONTENT_PATH


def _shanghai_today() -> str:
    return dt.datetime.now(dt.timezone(dt.timedelta(hours=8))).date().isoformat()


def resolve_window(
    *,
    since: str | None,
    until: str | None,
    collected_date: str | None,
    content_data: dict[str, Any],
    config: CollectorConfig,
) -> tuple[str, str, str]:
    """Resolve (since, until, collectedDate) from CLI overrides or content/config."""
    latest_run = str((content_data.get("meta") or {}).get("latestRun") or "")
    if not latest_run and content_data.get("runs"):
        latest_run = max(str(run.get("date", "")) for run in content_data["runs"])
    end_date = until or latest_run or _shanghai_today()
    start_date = since
    if not start_date:
        try:
            anchor = dt.date.fromisoformat(end_date)
            start_date = (anchor - dt.timedelta(days=config.window_days)).isoformat()
        except ValueError:
            start_date = end_date
    collected = collected_date or _shanghai_today()
    return start_date, end_date, collected


def content_keys(data: dict[str, Any]) -> set[str]:
    """All normalized DOI/title keys already present in papers and pool."""
    keys: set[str] = set()
    for entry in list(data.get("papers", [])) + list(data.get("pool", []) or []):
        if isinstance(entry, dict):
            keys |= dedup_keys(str(entry.get("doi", "")), str(entry.get("title", "")))
    return keys


def deduplicate(
    candidates: list[CollectedPaper],
    existing_keys: set[str],
) -> tuple[list[CollectedPaper], int]:
    """Return (new candidates, duplicate count) across content/state/batch."""
    seen = set(existing_keys)
    new: list[CollectedPaper] = []
    duplicates = 0
    for paper in candidates:
        keys = dedup_keys(paper.doi, paper.title)
        if keys & seen:
            duplicates += 1
            continue
        seen |= keys
        new.append(paper)
    return new, duplicates


def _collect_from_providers(
    providers: list[BaseProvider],
    *,
    since: str,
    until: str,
    limit: int,
    collected_date: str,
) -> list[ProviderReport]:
    """Run each provider independently; one failure never aborts the others."""
    reports: list[ProviderReport] = []
    for provider in providers:
        try:
            reports.append(provider.collect(
                since=since, until=until, limit=limit, collected_date=collected_date,
            ))
        except Exception as exc:  # noqa: BLE001 - isolation is the point
            failed = ProviderReport(source=provider.name, error=f"{type(exc).__name__}: {exc}")
            reports.append(failed)
    return reports


def collect(
    *,
    config: CollectorConfig | None = None,
    content_data: dict[str, Any] | None = None,
    since: str | None = None,
    until: str | None = None,
    collected_date: str | None = None,
    source: str | None = None,
    limit: int | None = None,
    dry_run: bool = True,
    apply: bool = False,
    fetcher: Fetcher | None = None,
    content_path: str | Path | None = None,
    state_path: str | Path | None = None,
    staging_path: str | Path | None = None,
    sleep: Callable[[float], None] | None = None,
    journals: list[str] | None = None,
) -> RunReport:
    """Run collection and optionally apply new candidates to the content pool.

    ``apply`` implies a non-dry run.  Neither mode touches the reader database;
    an ``--apply`` run only rewrites ``content/papers.json`` after the merged
    content passes ``content.validate``.
    """
    from dailypaper import content as content_module

    if source and source not in ("pubmed", "europepmc"):
        raise ValueError(f"未知采集来源：{source!r}（可选：pubmed、europepmc）")

    config = config or load_config()
    config = config.with_journals(journals)
    target_path = Path(content_path).resolve() if content_path else CONTENT_PATH
    if content_data is None:
        content_data = json.loads(target_path.read_text(encoding="utf-8"))

    start_date, end_date, collected = resolve_window(
        since=since, until=until, collected_date=collected_date,
        content_data=content_data, config=config,
    )
    if start_date > end_date:
        raise ValueError("采集窗口 start 晚于 end")

    per_source_limit = limit or config.max_per_source
    http_fetcher = fetcher or Fetcher(
        timeout=config.timeout,
        retries=config.retries,
        backoff=config.backoff,
        user_agent=config.user_agent,
        rate_limit=config.rate_limit,
        sleep=sleep,
    )
    if source:
        selected = [p for p in build_providers(config, http_fetcher) if p.name == source]
        if not selected:
            raise ValueError(f"来源未在配置中启用：{source}")
    else:
        selected = build_providers(config, http_fetcher)
    if not selected:
        raise ValueError("没有启用的采集来源，请检查 config/collector.json")

    reports = _collect_from_providers(
        selected,
        since=start_date, until=end_date, limit=per_source_limit, collected_date=collected,
    )
    raw_hits = sum(report.raw_hits for report in reports)
    all_candidates = [paper for report in reports for paper in report.candidates]

    # content.validate requires pool[].published <= latest run date.  Drop any
    # candidate that would fail this rule so --apply always produces valid JSON.
    run_dates = [str(run.get("date", "")) for run in content_data.get("runs", []) if isinstance(run, dict)]
    latest_run = max(run_dates, default="")
    within_window = [paper for paper in all_candidates if not latest_run or paper.published <= latest_run]
    skipped_late = len(all_candidates) - len(within_window)

    state = load_state(state_path)
    existing = content_keys(content_data) | set(state.get("seenKeys", []))
    new_papers, duplicates = deduplicate(within_window, existing)

    report = RunReport(
        dry_run=not apply,
        since=start_date,
        until=end_date,
        collected_date=collected,
        journals=list(config.all_journals),
        sources=reports,
        raw_hits=raw_hits,
        deduplicated=duplicates,
        skipped_late=skipped_late,
        new_candidates=new_papers,
    )

    staging = write_staging(
        {
            **report.as_dict(),
            "candidates": [paper.to_pool_entry() for paper in new_papers],
        },
        staging_path,
    )
    report.staging_path = str(staging)

    if apply:
        merged = json.loads(json.dumps(content_data))  # deep copy
        # Ensure every selected journal is in the public tracked set so the
        # merged content still passes validation.  Only add names, never remove.
        journals = merged.setdefault("journals", {})
        tracked: set[str] = set()
        for group in ("core", "extended", "flagship"):
            tracked |= set(journals.get(group, []))
        for name in config.all_journals:
            if name not in tracked:
                group = config.tracked_journals.get(name, "extended")
                journals.setdefault(group, []).append(name)
                tracked.add(name)
        pool = merged.setdefault("pool", [])
        for paper in new_papers:
            pool.append(paper.to_pool_entry())
        content_module.validate(merged)
        _atomic_write_json(target_path, merged)
        applied_keys: list[str] = []
        for paper in new_papers:
            applied_keys.extend(sorted(dedup_keys(paper.doi, paper.title)))
        merge_seen_keys(state, applied_keys)
        report.applied = len(new_papers)

    state["lastRunAt"] = utc_now()
    state["runs"] = ([report.as_dict()] + state.get("runs", []))[:20]
    save_state(state, state_path)
    return report


def run_collection(args: Any) -> RunReport:
    """CLI adapter for ``dailypaper collect``."""
    return collect(
        since=args.since,
        until=args.until,
        collected_date=args.collected_date,
        source=args.source,
        limit=args.limit,
        apply=args.apply,
        dry_run=not args.apply,
    )
