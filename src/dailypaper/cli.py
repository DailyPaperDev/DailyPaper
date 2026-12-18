"""Command line entry point for DailyPaper.

Examples:
    uv run dailypaper build
    uv run dailypaper serve
    uv run dailypaper status
"""

from __future__ import annotations

import argparse
import json
import sys
import threading
import webbrowser
from pathlib import Path
from typing import Sequence

from dailypaper import __version__, config, store
from dailypaper.content import build_site


def _db_path(value: str | None) -> Path:
    return Path(value).expanduser().resolve() if value else config.DEFAULT_DB_PATH


def _cmd_build(args: argparse.Namespace) -> int:
    result = build_site(_db_path(args.db))
    print("DailyPaper content synced and frontend shell generated")
    print(f"  frontend: {result['frontend']}")
    print(f"  reports: {result['reports']} dates, {result['paperCount']} curated papers, {result['journalCount']} journals")
    print(f"  pool: {result['pool']} additional candidates")
    print(f"  database: {result['dbPath']}")
    return 0


def _cmd_serve(args: argparse.Namespace) -> int:
    import uvicorn

    from dailypaper.api import create_app, ensure_seeded

    db_path = _db_path(args.db)
    ensure_seeded(db_path, config.CONTENT_PATH)
    app = create_app(db_path, config.FRONTEND_DIR)
    url = f"http://{args.host}:{args.port}/"
    print(f"DailyPaper: {url}", flush=True)
    print(f"Database: {db_path}", flush=True)
    if args.open:
        threading.Timer(1.0, webbrowser.open, args=(url,)).start()
    uvicorn.run(app, host=args.host, port=args.port, log_level="info")
    return 0


def _cmd_status(args: argparse.Namespace) -> int:
    state = store.get_state(_db_path(args.db))
    print(json.dumps({
        "db": state["db"],
        "latestRun": state["meta"].get("latestRun"),
        "journals": sum(len(names) for names in state["journals"].values()),
        "papersPerRun": {
            run["date"]: sum(
                1 for paper in state["papers"]
                if not paper.get("poolOnly") and paper["runDate"] == run["date"]
            )
            for run in state["runs"]
        },
        "pool": state["pool"],
        "dailyRecommendations": [
            {
                "date": item["date"],
                "poolCount": item["poolCount"],
                "recommended": None if item["recommendedIds"] is None else len(item["recommendedIds"]),
                "completed": item["completed"],
            }
            for item in state["dailyRecommendations"]
        ],
        "favorites": len(state["favorites"]),
        "feedback": len(state["feedback"]["ratings"]),
    }, ensure_ascii=False, indent=2))
    return 0


def _cmd_hints(args: argparse.Namespace) -> int:
    print(json.dumps(store.get_collection_hints(_db_path(args.db)), ensure_ascii=False, indent=2))
    return 0


def _cmd_set_feedback(args: argparse.Namespace) -> int:
    state = store.set_feedback(args.paper_id, args.rating, _db_path(args.db))
    print(json.dumps(state["feedback"], ensure_ascii=False, indent=2))
    return 0


def _cmd_clear_feedback(args: argparse.Namespace) -> int:
    state = store.clear_feedback(_db_path(args.db))
    print(json.dumps(state["feedback"], ensure_ascii=False, indent=2))
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(prog="dailypaper", description="DailyPaper local paper recommendation app")
    parser.add_argument("--version", action="version", version=f"%(prog)s {__version__}")
    parser.add_argument("--db", default=None, help="SQLite database path (default: runtime/radar.db)")
    sub = parser.add_subparsers(dest="command", required=True)

    p_build = sub.add_parser("build", help="validate content, sync SQLite and generate the frontend shell")
    p_build.set_defaults(func=_cmd_build)

    p_serve = sub.add_parser("serve", help="run the local FastAPI service")
    p_serve.add_argument("--host", default=config.DEFAULT_HOST)
    p_serve.add_argument("--port", type=int, default=config.DEFAULT_PORT)
    p_serve.add_argument("--open", action="store_true", help="open the app in the default browser")
    p_serve.set_defaults(func=_cmd_serve)

    p_status = sub.add_parser("status", help="print database and recommendation summary")
    p_status.set_defaults(func=_cmd_status)

    p_hints = sub.add_parser("hints", help="print preference hints for the next collection")
    p_hints.set_defaults(func=_cmd_hints)

    p_set = sub.add_parser("set-feedback", help="set one paper rating (1-5)")
    p_set.add_argument("paper_id")
    p_set.add_argument("rating", type=int)
    p_set.set_defaults(func=_cmd_set_feedback)

    p_clear = sub.add_parser("clear-feedback", help="delete all reader ratings")
    p_clear.set_defaults(func=_cmd_clear_feedback)
    return parser


def main(argv: Sequence[str] | None = None) -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    if hasattr(sys.stderr, "reconfigure"):
        sys.stderr.reconfigure(encoding="utf-8")
    args = build_parser().parse_args(argv)
    return args.func(args)
