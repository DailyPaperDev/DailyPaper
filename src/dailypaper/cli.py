"""Command line entry point for DailyPaper.

Examples:
    uv run dailypaper serve
    uv run dailypaper status
    uv run dailypaper backup --output /safe/location/dailypaper.zip
"""

from __future__ import annotations

import argparse
import json
import os
import sys
import threading
import webbrowser
from pathlib import Path
from typing import Sequence

from dailypaper import __version__, config, paths, store


def _db_path(value: str | None) -> Path:
    return paths.resolve_db_path(value)


def _cmd_serve(args: argparse.Namespace) -> int:
    import uvicorn

    from dailypaper.api import create_app
    from dailypaper.collector.config import ensure_user_config
    from dailypaper.db import init_db

    paths.ensure_data_dir()
    db_path = _db_path(args.db)
    init_db(db_path)
    ensure_user_config()
    app = create_app(db_path)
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
    db_path = _db_path(args.db)
    store.set_feedback(args.paper_id, args.rating, db_path)
    feedback = store.get_state(db_path)["feedback"]
    print(json.dumps(feedback, ensure_ascii=False, indent=2))
    return 0


def _cmd_clear_feedback(args: argparse.Namespace) -> int:
    db_path = _db_path(args.db)
    store.clear_feedback(db_path)
    feedback = store.get_state(db_path)["feedback"]
    print(json.dumps(feedback, ensure_ascii=False, indent=2))
    return 0


def _cmd_collect(args: argparse.Namespace) -> int:
    from dailypaper.collector.service import run_collection

    if args.apply and args.dry_run:
        print("collect: --apply 与 --dry-run 不能同时使用", file=sys.stderr)
        return 2
    report = run_collection(args)
    mode = "APPLY" if args.apply else "DRY-RUN"
    print(f"DailyPaper collect [{mode}]  {report.since} .. {report.until}  采集日 {report.collected_date}")
    print(json.dumps(report.as_dict(), ensure_ascii=False, indent=2))
    failed = [source for source in report.sources if not source.ok]
    if failed:
        print(f"失败来源 {len(failed)}：{', '.join(source.source for source in failed)}", file=sys.stderr)
    return 0


def _cmd_migrate(args: argparse.Namespace) -> int:
    from dailypaper.migration import MigrationError, plan, run_migration

    try:
        preview = plan(args.db_to, args.pdf_to, args.purge_old)
    except MigrationError as exc:
        print(f"migrate: {exc}", file=sys.stderr)
        return 2
    print("DailyPaper migrate · 迁移前确认", flush=True)
    print(f"  源数据库：{preview['source']['dbPath']}")
    print(f"  源 PDF 目录：{preview['source']['pdfDir']}")
    if preview["target"]["dbPath"]:
        print(f"  目标数据库：{preview['target']['dbPath']}")
    if preview["target"]["pdfDir"]:
        print(f"  目标 PDF 目录：{preview['target']['pdfDir']}")
    impact = preview["impact"]
    print(f"  影响范围：数据库 {impact['database']} 个、PDF {impact['pdfFiles']} 个（{impact['pdfBytes']} 字节）")
    print(f"  原文件：{'迁移成功后显式清理（--purge-old）' if impact['purgeOld'] else '保留作为备份'}")
    if preview["envOverrides"]["dbPath"] or preview["envOverrides"]["pdfDir"]:
        print("  注意：环境变量优先级高于配置文件，需同步更新或取消后才能让新路径生效", file=sys.stderr)
    try:
        report = run_migration(args.db_to, args.pdf_to, purge_old=args.purge_old)
    except MigrationError as exc:
        print(f"migrate: {exc}", file=sys.stderr)
        return 1
    print(json.dumps(report, ensure_ascii=False, indent=2))
    if report["db"]:
        print(f"验证：数据库 {report['db']['tables']} 张关键表计数一致，papers={report['db']['counts']['papers']}")
    if report["pdfs"]:
        print(f"验证：PDF {report['pdfs']['files']} 个文件复制校验通过")
    print(f"回滚：{report['rollback']}")
    if report.get("warning"):
        print(f"注意：{report['warning']}", file=sys.stderr)
    return 0


def _cmd_backup(args: argparse.Namespace) -> int:
    from dailypaper.backup import BackupError, create_backup

    try:
        result = create_backup(args.output, args.db, args.pdf_dir)
    except BackupError as exc:
        print(f"backup: {exc}", file=sys.stderr)
        return 2
    print("本地备份已创建。备份包含私有读者数据及可能存在的 AI API Key，请妥善保管。")
    print(json.dumps(result, ensure_ascii=False, indent=2))
    return 0


def _cmd_backup_check(args: argparse.Namespace) -> int:
    from dailypaper.backup import BackupError, inspect_backup

    try:
        result = inspect_backup(args.archive)
    except BackupError as exc:
        print(f"backup-check: {exc}", file=sys.stderr)
        return 2
    print(json.dumps(result, ensure_ascii=False, indent=2))
    return 0


def _cmd_restore(args: argparse.Namespace) -> int:
    from dailypaper.backup import BackupError, restore_backup

    if not args.dry_run:
        print("请先停止 DailyPaper 服务。备份包含私有数据及可能存在的 AI API Key，请妥善保管。")
    try:
        result = restore_backup(
            args.archive,
            args.db,
            args.pdf_dir,
            overwrite=args.overwrite,
            dry_run=args.dry_run,
        )
    except BackupError as exc:
        print(f"restore: {exc}", file=sys.stderr)
        return 2
    print(json.dumps(result, ensure_ascii=False, indent=2))
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(prog="dailypaper", description="DailyPaper local paper recommendation app")
    parser.add_argument("--version", action="version", version=f"%(prog)s {__version__}")
    parser.add_argument("--db", default=None, help="SQLite database path (default: runtime/radar.db)")
    parser.add_argument("--data-dir", default=None, help="directory for the database, PDFs and local configuration")
    parser.add_argument("--pdf-dir", default=None, help="PDF directory path override")
    sub = parser.add_subparsers(dest="command", required=True)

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

    p_collect = sub.add_parser(
        "collect",
        help="discover candidate papers from public sources (dry-run by default)",
    )
    p_collect.add_argument("--dry-run", action="store_true", help="collect and stage candidates without database changes")
    p_collect.add_argument("--apply", action="store_true", help="insert validated candidates into the local database")
    p_collect.add_argument("--source", choices=["pubmed", "europepmc"], default=None, help="limit to one source")
    p_collect.add_argument("--since", default=None, help="window start YYYY-MM-DD (default: latest run minus windowDays)")
    p_collect.add_argument("--until", default=None, help="window end YYYY-MM-DD (default: latest run)")
    p_collect.add_argument("--collected-date", default=None, help="pool collectedDate YYYY-MM-DD (default: today)")
    p_collect.add_argument("--limit", type=int, default=None, help="max candidates per source")
    p_collect.set_defaults(func=_cmd_collect)

    p_migrate = sub.add_parser("migrate", help="explicitly migrate the database and/or PDF directory")
    p_migrate.add_argument("--db-to", default=None, help="new SQLite database path")
    p_migrate.add_argument("--pdf-to", default=None, help="new PDF download directory")
    p_migrate.add_argument("--purge-old", action="store_true", help="remove source files after a verified migration")
    p_migrate.set_defaults(func=_cmd_migrate)

    p_backup = sub.add_parser("backup", help="create a private local database and PDF backup")
    p_backup.add_argument("--output", required=True, help="new .zip backup path")
    p_backup.set_defaults(func=_cmd_backup)

    p_backup_check = sub.add_parser("backup-check", help="verify a local backup without restoring it")
    p_backup_check.add_argument("archive", help="backup .zip path")
    p_backup_check.set_defaults(func=_cmd_backup_check)

    p_restore = sub.add_parser("restore", help="restore a local database and PDF backup")
    p_restore.add_argument("archive", help="backup .zip path")
    p_restore.add_argument("--overwrite", action="store_true", help="replace current data after saving a rollback backup")
    p_restore.add_argument("--dry-run", action="store_true", help="verify backup and destination without changing data")
    p_restore.set_defaults(func=_cmd_restore)
    return parser


def main(argv: Sequence[str] | None = None) -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    if hasattr(sys.stderr, "reconfigure"):
        sys.stderr.reconfigure(encoding="utf-8")
    args = build_parser().parse_args(argv)
    if args.data_dir:
        os.environ["DAILYPAPER_DATA_DIR"] = str(Path(args.data_dir).expanduser().resolve())
    if args.pdf_dir:
        os.environ["DAILYPAPER_PDF_DIR"] = str(Path(args.pdf_dir).expanduser().resolve())
    return args.func(args)
