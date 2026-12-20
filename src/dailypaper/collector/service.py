"""Collection orchestration, de-duplication and validated pool application."""

from __future__ import annotations

import concurrent.futures
import datetime as dt
import json
from pathlib import Path
from typing import Any, Callable

from sqlalchemy import func, select

from dailypaper.collector.config import CollectorConfig, load_config
from dailypaper.collector.http import Fetcher
from dailypaper.collector.models import CollectedPaper, ProviderReport, RunReport, utc_now
from dailypaper.collector.normalize import dedup_keys
from dailypaper.collector.progress import CollectionProgress
from dailypaper.collector.providers import BaseProvider, build_providers
from dailypaper.collector.state import load_state, merge_seen_keys, save_state, write_staging
from dailypaper.db import Journal, Keyword, Meta, Paper as PaperRow, Run, open_session, sync_paper_keywords


def _shanghai_today() -> str:
    return dt.datetime.now(dt.timezone(dt.timedelta(hours=8))).date().isoformat()


def resolve_window(
    *,
    since: str | None,
    until: str | None,
    collected_date: str | None,
    latest_run: str | None,
    config: CollectorConfig,
) -> tuple[str, str, str]:
    """Resolve the collection window from arguments, persisted state or today."""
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
    progress: CollectionProgress | None = None,
) -> list[ProviderReport]:
    """Run providers in parallel; one failure never aborts the others."""
    if not providers:
        return []
    if progress is not None:
        progress.set_sources([provider.name for provider in providers])
        progress.set_stage("collecting", "正在并行检索公开来源…")

    def run(provider: BaseProvider) -> ProviderReport:
        try:
            return provider.collect(
                since=since,
                until=until,
                limit=limit,
                collected_date=collected_date,
                progress=progress,
            )
        except Exception as exc:  # noqa: BLE001 - isolation is the point
            return ProviderReport(source=provider.name, error=f"{type(exc).__name__}: {exc}")

    reports_by_source: dict[str, ProviderReport] = {}
    with concurrent.futures.ThreadPoolExecutor(
        max_workers=len(providers),
        thread_name_prefix="collector-provider",
    ) as pool:
        futures = {pool.submit(run, provider): provider for provider in providers}
        for future in concurrent.futures.as_completed(futures):
            provider = futures[future]
            report = future.result()
            reports_by_source[provider.name] = report
            if progress is not None:
                progress.finish_source(provider.name, report)
    return [reports_by_source[provider.name] for provider in providers]


def collect(
    *,
    config: CollectorConfig | None = None,
    db_path: str | Path | None = None,
    since: str | None = None,
    until: str | None = None,
    collected_date: str | None = None,
    source: str | None = None,
    limit: int | None = None,
    dry_run: bool = True,
    apply: bool = False,
    fetcher: Fetcher | None = None,
    state_path: str | Path | None = None,
    staging_path: str | Path | None = None,
    sleep: Callable[[float], None] | None = None,
    journals: list[str] | None = None,
    progress: CollectionProgress | None = None,
) -> RunReport:
    """Run collection and optionally insert validated candidates into SQLite."""

    if source and source not in ("pubmed", "europepmc"):
        raise ValueError(f"未知采集来源：{source!r}（可选：pubmed、europepmc）")

    config = config or load_config()
    config = config.with_journals(journals)
    with open_session(db_path) as session:
        latest_meta = session.get(Meta, "latestRun")
        latest_run = latest_meta.value if latest_meta is not None else None

    start_date, end_date, collected = resolve_window(
        since=since, until=until, collected_date=collected_date,
        latest_run=latest_run, config=config,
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

    tracker = progress or CollectionProgress()
    reports = _collect_from_providers(
        selected,
        since=start_date, until=end_date, limit=per_source_limit, collected_date=collected,
        progress=tracker,
    )
    if progress is not None:
        progress.set_stage("deduplicating", "正在去重并核对已有论文…", percent=90)
    raw_hits = sum(report.raw_hits for report in reports)
    all_candidates = [paper for report in reports for paper in report.candidates]

    within_window = all_candidates
    skipped_late = 0

    state = load_state(state_path)
    with open_session(db_path) as session:
        existing_keys: set[str] = set()
        for row in session.scalars(select(PaperRow)).all():
            existing_keys.update(dedup_keys(row.doi, row.title))
    existing = existing_keys | set(state.get("seenKeys", []))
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
            "candidates": [paper.to_dict() for paper in new_papers],
        },
        staging_path,
    )
    report.staging_path = str(staging)

    if apply:
        if progress is not None:
            progress.set_stage("saving", "正在写入本地论文库…", percent=96)
        report.applied = _apply_candidates_to_database(db_path, new_papers, config, report)
        applied_keys: list[str] = []
        for paper in new_papers:
            applied_keys.extend(sorted(dedup_keys(paper.doi, paper.title)))
        merge_seen_keys(state, applied_keys)

    state["lastRunAt"] = utc_now()
    state["runs"] = ([report.as_dict()] + state.get("runs", []))[:20]
    state["lastError"] = None
    save_state(state, state_path)
    if progress is not None:
        progress.complete(f"采集完成：新增 {len(new_papers)} 篇候选" + ("，已入池" if apply else "（预览）"))
    return report


def _apply_candidates_to_database(
    db_path: str | Path | None,
    candidates: list[CollectedPaper],
    config: CollectorConfig,
    report: RunReport,
) -> int:
    """Insert a collection batch and its run/journal metadata atomically."""
    from dailypaper.db import utc_now as db_utc_now

    timestamp = db_utc_now()
    checked_journals = []
    for journal_name in config.all_journals:
        matched = [paper for paper in candidates if paper.journal == journal_name]
        if matched:
            checked_journals.append({
                "name": journal_name,
                "group": config.tracked_journals[journal_name],
                "records": len(matched),
                "new": len(matched),
            })

    with open_session(db_path) as session:
        with session.begin():
            run = session.get(Run, report.collected_date)
            if run is None:
                run = Run(date=report.collected_date)
                session.add(run)
                run.label = "公开来源采集"
                run.run_at = timestamp
                run.window_start = report.since
                run.window_end = report.until
                run.window_label = f"{report.since} .. {report.until}"
                run.summary = f"采集到 {report.raw_hits} 条记录，新增 {len(candidates)} 篇候选论文。"
                run.conclusion = f"已将 {len(candidates)} 篇通过校验的候选论文写入本地数据库。"
                run.sources_note = "；".join(
                    f"{source.source}: {source.error or f'{source.raw_hits} 条命中'}"
                    for source in report.sources
                )
                run.checked_journals_json = json.dumps(checked_journals, ensure_ascii=False)
            session.flush()

            existing_journals = {
                row.name: row for row in session.scalars(select(Journal)).all()
            }
            keyword_cache = {row.normalized: row for row in session.scalars(select(Keyword)).all()}
            max_journal_position = session.scalar(select(func.max(Journal.position)))
            next_journal_position = (max_journal_position if max_journal_position is not None else -1) + 1
            max_paper_position = session.scalar(
                select(func.max(PaperRow.position))
                .where(PaperRow.run_date == report.collected_date)
            )
            next_paper_position = (max_paper_position if max_paper_position is not None else -1) + 1
            for paper in candidates:
                journal = existing_journals.get(paper.journal)
                if journal is None:
                    journal = Journal(
                        name=paper.journal,
                        tier=paper.journal_group,
                        position=next_journal_position,
                    )
                    session.add(journal)
                    existing_journals[paper.journal] = journal
                    next_journal_position += 1

                session.add(PaperRow(
                    id=paper.id,
                    run_date=report.collected_date,
                    position=next_paper_position,
                    published=paper.published,
                    journal=paper.journal,
                    journal_group=paper.journal_group,
                    title=paper.title,
                    short_title=paper.short_title or None,
                    doi=paper.doi,
                    method="",
                    contribution="",
                    data_code="自动采集候选，尚未核实数据或代码。",
                    availability="unverified",
                    links_json=json.dumps(paper.links, ensure_ascii=False),
                    tags_json=json.dumps(paper.tags, ensure_ascii=False),
                    abstract=paper.abstract,
                    pool_only=True,
                    pool_added_at=f"{report.collected_date}T00:00:00Z",
                ))
                session.flush()
                sync_paper_keywords(
                    session, paper.id, paper.tags, cache=keyword_cache,
                )
                next_paper_position += 1

            latest_run = session.get(Meta, "latestRun")
            latest_date = max(
                report.collected_date,
                latest_run.value if latest_run is not None else "",
            )
            if latest_run is None:
                session.add(Meta(key="latestRun", value=latest_date))
            else:
                latest_run.value = latest_date

            last_sync = session.get(Meta, "lastSyncAt")
            if last_sync is None:
                session.add(Meta(key="lastSyncAt", value=timestamp))
            else:
                last_sync.value = timestamp

    return len(candidates)


def run_collection(args: Any) -> RunReport:
    """CLI adapter for ``dailypaper collect``."""
    return collect(
        db_path=getattr(args, "db", None),
        since=args.since,
        until=args.until,
        collected_date=args.collected_date,
        source=args.source,
        limit=args.limit,
        apply=args.apply,
        dry_run=not args.apply,
    )
