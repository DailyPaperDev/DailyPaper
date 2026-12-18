"""Content validation, ORM synchronization and static shell generation.

``content/papers.json`` is the public source of truth. Syncing it into SQLite
never deletes reader feedback, favorites, notes, translations or daily snapshots.
"""

from __future__ import annotations

import datetime as dt
import json
import re
from pathlib import Path
from typing import Any

from sqlalchemy import select

from dailypaper.config import CONTENT_PATH, FRONTEND_DIR
from dailypaper.db import (
    Journal,
    Meta,
    Paper,
    Run,
    db_path_from,
    open_session,
    utc_now,
)

AVAILABILITY = {"verified", "partial", "unverified"}

SHELL = """<!doctype html>
<html lang="zh-CN">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <meta name="color-scheme" content="light">
  <meta name="theme-color" content="#f4f3ee">
  <meta name="description" content="本地运行的基因组序列分析方法学论文日报，兴趣评分持久化到 SQLite 数据库。">
  <title>DailyPaper · 论文日报</title>
  <link rel="icon" type="image/svg+xml" href="/assets/favicon.svg">
  <link rel="stylesheet" href="/assets/style.css">
</head>
<body>
  <div id="app">
    <div class="page-width" style="padding:40px 0;color:#727a75;font-size:14px;">正在连接本地 SQLite 数据库…</div>
  </div>
  <noscript><div class="page-width"><div id="app-state">论文日报需要启用 JavaScript。偏好存储在本地 SQLite 数据库中，请通过本地服务访问。</div></div></noscript>
  <script>
    if (location.protocol === "file:") {
      document.getElementById("app").innerHTML = '<div class="page-width" style="padding:40px 0;color:#66531e;font-size:14px;line-height:1.8;"><strong>请通过本地服务打开论文日报。</strong><br>直接打开 HTML 文件无法读写 SQLite 偏好数据库。请双击项目根目录的 start.cmd，或访问 <code>http://127.0.0.1:8765/</code>。</div>';
    }
  </script>
  <script src="/assets/app.js"></script>
</body>
</html>
"""

def parse_date(value: str, field: str) -> dt.date:
    try:
        return dt.date.fromisoformat(value)
    except (TypeError, ValueError) as exc:
        raise ValueError(f"{field} 不是合法的 YYYY-MM-DD 日期：{value!r}") from exc

def validate(data: dict) -> None:
    errors: list[str] = []
    meta = data.get("meta", {})
    for key in ("title", "subtitle", "description", "timezone", "schedule", "updatedAt", "latestRun"):
        if not meta.get(key):
            errors.append(f"meta.{key} 缺失")

    journals = data.get("journals", {})
    tracked_journals: list[str] = []
    for group in ("core", "extended"):
        names = journals.get(group)
        if not isinstance(names, list) or not names or not all(isinstance(name, str) and name.strip() for name in names):
            errors.append(f"journals.{group} 必须是非空期刊名数组")
        else:
            tracked_journals.extend(names)
    flagship = journals.get("flagship", [])
    if not isinstance(flagship, list) or not all(isinstance(name, str) and name.strip() for name in flagship):
        errors.append("journals.flagship 必须是期刊名数组")
    else:
        tracked_journals.extend(flagship)
    duplicates = sorted({name for name in tracked_journals if tracked_journals.count(name) > 1})
    if duplicates:
        errors.append(f"journals 名单存在重复：{duplicates}")
    tracked_set = set(tracked_journals)

    runs = data.get("runs", [])
    papers = data.get("papers", [])
    pool = data.get("pool", [])
    if not runs:
        errors.append("runs 不能为空：每个已运行日期都需要一个条目")

    run_dates: set[str] = set()
    for i, run in enumerate(runs):
        label = f"runs[{i}]"
        date = run.get("date", "")
        try:
            parse_date(date, f"{label}.date")
        except ValueError as exc:
            errors.append(str(exc))
        if date in run_dates:
            errors.append(f"重复的运行日期：{date}")
        run_dates.add(date)
        for key in ("label", "runAt", "summary", "conclusion", "sourcesNote", "checkedJournals"):
            if key not in run:
                errors.append(f"{label}.{key} 缺失")
        window = run.get("window", {})
        try:
            start = parse_date(window.get("start"), f"{label}.window.start")
            end = parse_date(window.get("end"), f"{label}.window.end")
            if start > end:
                errors.append(f"{label}.window 起止顺序颠倒")
            if date and end > parse_date(date, f"{label}.date"):
                errors.append(f"{label}.window.end 晚于运行日期")
        except ValueError as exc:
            errors.append(str(exc))
        for j, journal in enumerate(run.get("checkedJournals", [])):
            for key in ("name", "group", "records", "new"):
                if key not in journal:
                    errors.append(f"{label}.checkedJournals[{j}].{key} 缺失")
            if journal.get("group") not in {"core", "extended"}:
                errors.append(f"{label}.checkedJournals[{j}].group 非法")
            if journal.get("name") not in tracked_set:
                errors.append(f"{label}.checkedJournals[{j}].name 不在 journals 追踪名单中：{journal.get('name')!r}")
            if not isinstance(journal.get("records"), int) or journal.get("records", 0) < 0:
                errors.append(f"{label}.checkedJournals[{j}].records 必须是非负整数")
            if not isinstance(journal.get("new"), int) or journal.get("new", 0) < 0:
                errors.append(f"{label}.checkedJournals[{j}].new 必须是非负整数")

    if run_dates and meta.get("latestRun") not in run_dates:
        errors.append("meta.latestRun 不在 runs 中")
    if run_dates and meta.get("latestRun") != max(run_dates):
        errors.append("meta.latestRun 应为 runs 中最新日期")

    seen_ids: set[str] = set()
    seen_dois: set[str] = set()
    for i, paper in enumerate(papers):
        label = f"papers[{i}]"
        required = (
            "id", "runDate", "published", "journal", "journalGroup", "title", "doi",
            "method", "contribution", "dataCode", "availability", "links", "tags",
        )
        for key in required:
            if key not in paper or paper[key] in ("", None):
                errors.append(f"{label}.{key} 缺失")
        if paper.get("id") in seen_ids:
            errors.append(f"重复的论文 id：{paper.get('id')}")
        seen_ids.add(paper.get("id", ""))
        doi = str(paper.get("doi", "")).lower()
        if doi in seen_dois:
            errors.append(f"重复的 DOI：{paper.get('doi')}")
        seen_dois.add(doi)
        if paper.get("runDate") not in run_dates:
            errors.append(f"{label}.runDate 不在 runs 中")
        if paper.get("journalGroup") not in {"core", "extended"}:
            errors.append(f"{label}.journalGroup 必须是 core 或 extended")
        if paper.get("journal") not in tracked_set:
            errors.append(f"{label}.journal 不在 journals 追踪名单中：{paper.get('journal')!r}")
        if "shortTitle" in paper and (not isinstance(paper.get("shortTitle"), str) or not paper["shortTitle"].strip()):
            errors.append(f"{label}.shortTitle 若提供必须是非空字符串")
        if paper.get("availability") not in AVAILABILITY:
            errors.append(f"{label}.availability 非法：{paper.get('availability')!r}")
        try:
            pub = parse_date(paper.get("published", ""), f"{label}.published")
            run_day = parse_date(paper.get("runDate", ""), f"{label}.runDate")
            if pub > run_day:
                errors.append(f"{label}.published 晚于收录日期")
        except ValueError as exc:
            errors.append(str(exc))
        if not isinstance(paper.get("links"), list):
            errors.append(f"{label}.links 必须是数组")
        else:
            for j, link in enumerate(paper["links"]):
                if not link.get("label") or not str(link.get("url", "")).startswith(("https://", "http://")):
                    errors.append(f"{label}.links[{j}] 需要 label 与 http(s) URL")
        if not isinstance(paper.get("tags"), list) or not paper["tags"]:
            errors.append(f"{label}.tags 必须是非空数组")

    if not isinstance(pool, list):
        errors.append("pool 必须是数组")
        pool = []
    for i, paper in enumerate(pool):
        label = f"pool[{i}]"
        for key in ("id", "published", "journal", "journalGroup", "title", "doi", "abstract", "tags"):
            if key not in paper or paper[key] in ("", None):
                errors.append(f"{label}.{key} 缺失")
        if paper.get("id") in seen_ids:
            errors.append(f"pool 中重复的论文 id：{paper.get('id')}")
        seen_ids.add(paper.get("id", ""))
        doi = str(paper.get("doi", "")).lower()
        if doi in seen_dois:
            errors.append(f"pool 中重复的 DOI：{paper.get('doi')}")
        seen_dois.add(doi)
        if paper.get("journalGroup") not in {"core", "extended"}:
            errors.append(f"{label}.journalGroup 必须是 core 或 extended")
        if paper.get("journal") not in tracked_set:
            errors.append(f"{label}.journal 不在 journals 追踪名单中：{paper.get('journal')!r}")
        try:
            pub = parse_date(paper.get("published", ""), f"{label}.published")
            if runs and pub > parse_date(max(run.get("date", "") for run in runs), "latest run"):
                errors.append(f"{label}.published 晚于最新运行日期")
        except ValueError as exc:
            errors.append(str(exc))
        if not isinstance(paper.get("tags"), list) or not paper["tags"]:
            errors.append(f"{label}.tags 必须是非空数组")
        if not isinstance(paper.get("abstract"), str) or len(paper.get("abstract", "")) < 80:
            errors.append(f"{label}.abstract 必须至少包含 80 字符的摘要文本")

    for run in runs:
        date = run.get("date")
        actual = sum(1 for paper in papers if paper.get("runDate") == date)
        stated = sum(item.get("new", 0) for item in run.get("checkedJournals", []))
        if actual != stated:
            errors.append(f"{date}: papers 中实际有 {actual} 篇，但 checkedJournals 的 new 合计为 {stated}")

    if errors:
        raise SystemExit("数据校验失败：\n- " + "\n- ".join(errors))

def write_shell(path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(SHELL, encoding="utf-8", newline="\n")


def sync_from_json(data: dict[str, Any], db_path: str | Path | None = None) -> dict[str, Any]:
    """Synchronize validated content with the database using ORM upserts.

    Reader-owned rows (feedback, favorites, translations, PDF cache and daily
    recommendations) are not deleted or overwritten.
    """
    meta = data.get("meta", {})
    journals = data.get("journals", {})
    runs = data.get("runs", [])
    papers = data.get("papers", [])
    with open_session(db_path) as session:
        for key in ("title", "subtitle", "description", "timezone", "schedule", "updatedAt", "latestRun"):
            if key in meta:
                row = session.get(Meta, key)
                if row is None:
                    session.add(Meta(key=key, value=str(meta[key])))
                else:
                    row.value = str(meta[key])
        if data.get("scopeNote") is not None:
            row = session.get(Meta, "scopeNote")
            if row is None:
                session.add(Meta(key="scopeNote", value=str(data["scopeNote"])))
            else:
                row.value = str(data["scopeNote"])

        existing_journals = {row.name: row for row in session.scalars(select(Journal)).all()}
        position = 0
        for tier, key in (("core", "core"), ("extended", "extended"), ("flagship", "flagship")):
            for name in journals.get(key, []) or []:
                row = existing_journals.get(name)
                if row is None:
                    session.add(Journal(name=name, tier=tier, position=position))
                else:
                    row.tier = tier
                    row.position = position
                position += 1

        for run in runs:
            window = run.get("window", {})
            row = session.get(Run, run["date"])
            if row is None:
                row = Run(date=run["date"])
                session.add(row)
            row.label = run["label"]
            row.run_at = run["runAt"]
            row.window_start = window.get("start", "")
            row.window_end = window.get("end", "")
            row.window_label = window.get("label", "")
            row.summary = run.get("summary", "")
            row.conclusion = run.get("conclusion", "")
            row.sources_note = run.get("sourcesNote", "")
            row.checked_journals_json = json.dumps(run.get("checkedJournals", []), ensure_ascii=False)

        for index, paper in enumerate(papers):
            row = session.get(Paper, paper["id"])
            if row is None:
                row = Paper(id=paper["id"])
                session.add(row)
            row.run_date = paper["runDate"]
            row.position = index
            row.published = paper["published"]
            row.journal = paper["journal"]
            row.journal_group = paper["journalGroup"]
            row.title = paper["title"]
            row.short_title = paper.get("shortTitle") or None
            row.doi = paper["doi"]
            row.method = paper["method"]
            row.contribution = paper["contribution"]
            row.data_code = paper["dataCode"]
            row.availability = paper["availability"]
            row.links_json = json.dumps(paper.get("links", []), ensure_ascii=False)
            row.tags_json = json.dumps(paper.get("tags", []), ensure_ascii=False)
            if paper.get("abstract") is not None:
                row.abstract = paper.get("abstract")
            row.pool_only = False

        pool = data.get("pool", []) or []
        pool_run = max((run["date"] for run in runs), default="")
        pool_added = utc_now()
        for index, paper in enumerate(pool):
            abstract = re.sub(r"\s+", " ", paper.get("abstract", "")).strip()
            if not pool_run or not abstract:
                continue
            row = session.get(Paper, paper["id"])
            if row is None:
                row = Paper(id=paper["id"])
                session.add(row)
            row.run_date = pool_run
            row.position = 10000 + index
            row.published = paper["published"]
            row.journal = paper["journal"]
            row.journal_group = paper["journalGroup"]
            row.title = paper["title"]
            row.short_title = paper.get("shortTitle") or None
            row.doi = paper["doi"]
            row.method = abstract
            row.contribution = ""
            row.data_code = "自动入池候选：尚未逐篇核验公开数据/代码，建议精读原文。"
            row.availability = paper.get("availability", "unverified")
            row.links_json = "[]"
            row.tags_json = json.dumps(paper.get("tags", []), ensure_ascii=False)
            row.abstract = abstract
            row.pool_only = True
            collected_day = paper.get("collectedDate") or meta.get("poolCollectedDate") or pool_run
            row.pool_added_at = f"{collected_day}T00:00:00Z" if collected_day else pool_added

        sync_row = session.get(Meta, "lastSyncAt")
        if sync_row is None:
            session.add(Meta(key="lastSyncAt", value=utc_now()))
        else:
            sync_row.value = utc_now()
        session.commit()
    return {"dbPath": str(db_path_from(db_path)), "runs": len(runs), "papers": len(papers), "pool": len(pool)}


def build_site(db_path: str | Path | None = None) -> dict[str, Any]:
    """Validate content, synchronize SQLite and write the frontend shell."""
    data = json.loads(CONTENT_PATH.read_text(encoding="utf-8"))
    validate(data)
    result = sync_from_json(data, db_path)
    write_shell(FRONTEND_DIR / "index.html")
    for run in data["runs"]:
        write_shell(FRONTEND_DIR / run["date"] / "index.html")
    result.update({
        "frontend": str(FRONTEND_DIR),
        "reports": len(data["runs"]),
        "paperCount": len(data["papers"]),
        "journalCount": len({paper["journal"] for paper in data["papers"]}),
    })
    return result
