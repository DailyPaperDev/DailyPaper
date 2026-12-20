from __future__ import annotations

import json
from pathlib import Path

from dailypaper.db import Journal, Meta, Paper, Run, init_db, open_session, sync_paper_keywords


def seed_test_database(db_path: str | Path, *, count: int = 100) -> list[str]:
    """Create deterministic synthetic records without loading application content."""
    init_db(db_path)
    dates = ("2026-12-18", "2026-12-17", "2026-12-16")
    with open_session(db_path) as session, session.begin():
        session.add_all([
            Journal(name="Nucleic Acids Research", tier="extended", position=0),
            Journal(name="Nature Methods", tier="core", position=1),
        ])
        for date in dates:
            session.add(Run(
                date=date,
                label=f"Test run {date}",
                run_at=f"{date}T06:00:00Z",
                window_start=date,
                window_end=date,
                window_label=date,
                summary="Synthetic test data",
                conclusion="Synthetic test data",
                sources_note="test fixture",
                checked_journals_json="[]",
            ))
        latest = session.get(Meta, "latestRun")
        if latest is None:
            session.add(Meta(key="latestRun", value=dates[0]))
        else:
            latest.value = dates[0]

        day_counts = {dates[0]: 6, dates[1]: 81, dates[2]: 13}
        ids: list[str] = []
        seeded_keywords: list[tuple[str, list[str]]] = []
        for index in range(count):
            date = next(day for day, available in day_counts.items() if available)
            day_counts[date] -= 1
            is_pool = index >= 37
            paper_id = ("echosv" if index == 0 else "fibra-plus" if index == 1 else f"test-paper-{index:03d}")
            ids.append(paper_id)
            session.add(Paper(
                id=paper_id,
                run_date=date,
                position=index,
                published=dates[0],
                journal="Nucleic Acids Research" if index % 2 == 0 else "Nature Methods",
                journal_group="extended" if index % 2 == 0 else "core",
                title=f"Synthetic research paper {index}",
                short_title=f"Paper {index}",
                doi=f"10.5555/dailypaper.test.{index:06d}",
                method="" if is_pool else f"Synthetic method description {index} " + "method " * 20,
                contribution="" if is_pool else f"Synthetic contribution description {index} " + "contribution " * 20,
                data_code="Synthetic test metadata",
                availability="unverified" if is_pool else "verified",
                links_json="[]",
                tags_json=json.dumps(["genomics", f"topic-{index % 5}"]),
                abstract=f"Synthetic abstract for test paper {index}. " + "research details " * 20,
                pool_only=is_pool,
                pool_added_at=f"{date}T00:00:00Z" if is_pool else None,
            ))
            seeded_keywords.append((paper_id, ["genomics", f"topic-{index % 5}"]))
        session.flush()
        keyword_cache = {}
        for paper_id, tags in seeded_keywords:
            sync_paper_keywords(session, paper_id, tags, cache=keyword_cache)
    return ids
