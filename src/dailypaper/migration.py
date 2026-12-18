"""Explicit, verifiable migration of the private database and PDF directory.

Changing path configuration never moves files by itself. `migrate` copies,
verifies and only then switches the configuration; failures leave source data
untouched and remove any temporary target.
"""

from __future__ import annotations

import hashlib
import os
import shutil
import sqlite3
from pathlib import Path
from typing import Any

from sqlalchemy import func, inspect, select
from sqlalchemy.orm import Session

from dailypaper import paths
from dailypaper.db import (
    AppSetting,
    DailyRecommendation,
    Favorite,
    Feedback,
    Journal,
    LocalPdf,
    Meta,
    Paper,
    Run,
    dispose_engine,
    get_engine,
)

KEY_MODELS: dict[str, type] = {
    "meta": Meta,
    "journals": Journal,
    "runs": Run,
    "papers": Paper,
    "feedback": Feedback,
    "daily_recommendations": DailyRecommendation,
    "favorites": Favorite,
    "app_settings": AppSetting,
    "local_pdfs": LocalPdf,
}


class MigrationError(Exception):
    """Safe, user-facing migration error."""


def _resolve(value: str | Path) -> Path:
    return Path(value).expanduser().resolve()


def _remove_file(path: Path) -> None:
    try:
        os.remove(path)
    except OSError:
        pass


def _sidecars(path: Path) -> list[Path]:
    return [path.with_name(path.name + suffix) for suffix in ("-wal", "-shm")]


def _counts(db_path: Path) -> dict[str, int]:
    """Verify schema and key table counts using the ORM (no SQL strings)."""
    engine = get_engine(db_path)
    with Session(engine) as session:
        names = set(inspect(engine).get_table_names())
        missing = sorted(set(KEY_MODELS) - names)
        if missing:
            raise MigrationError(f"目标数据库缺少表：{', '.join(missing)}")
        return {
            name: int(session.scalar(select(func.count()).select_from(model)) or 0)
            for name, model in KEY_MODELS.items()
        }


def plan(db_to: str | Path | None = None, pdf_to: str | Path | None = None, purge_old: bool = False) -> dict[str, Any]:
    """Describe source/target and impact before anything is copied."""
    if not db_to and not pdf_to:
        raise MigrationError("请至少指定 --db-to 或 --pdf-to")
    source_db = paths.resolve_db_path()
    source_pdf = paths.resolve_pdf_dir()
    pdf_files = sorted(p for p in source_pdf.iterdir() if p.is_file()) if source_pdf.is_dir() else []
    return {
        "source": {"dbPath": str(source_db), "pdfDir": str(source_pdf)},
        "target": {
            "dbPath": str(_resolve(db_to)) if db_to else None,
            "pdfDir": str(_resolve(pdf_to)) if pdf_to else None,
        },
        "impact": {
            "database": 1 if db_to else 0,
            "pdfFiles": len(pdf_files),
            "pdfBytes": sum(p.stat().st_size for p in pdf_files),
            "purgeOld": purge_old,
        },
        "envOverrides": {
            "dbPath": bool(paths.ENV_DB_PATH in os.environ and os.environ[paths.ENV_DB_PATH].strip()),
            "pdfDir": bool(paths.ENV_PDF_DIR in os.environ and os.environ[paths.ENV_PDF_DIR].strip()),
        },
        "configPath": str(paths.config_path()),
    }


def migrate_db(db_from: str | Path, db_to: str | Path, *, purge_old: bool = False) -> dict[str, Any]:
    """SQLite online backup (WAL-safe), schema/count verification, atomic switch."""
    source = _resolve(db_from)
    target = _resolve(db_to)
    if not source.is_file():
        raise MigrationError(f"源数据库不存在：{source}")
    if source == target:
        raise MigrationError("目标数据库与源数据库相同")
    if target.exists():
        raise MigrationError(f"目标数据库已存在，不覆盖：{target}")
    temp = target.with_name(target.name + ".migrating")
    if temp.exists():
        raise MigrationError(f"存在上次中断的临时文件，请先清理或回滚：{temp}")
    target.parent.mkdir(parents=True, exist_ok=True)
    before = _counts(source)
    try:
        src = sqlite3.connect(source.as_posix())
        dst = sqlite3.connect(temp.as_posix())
        try:
            src.backup(dst)
        finally:
            # Connection.__exit__ only commits; it does NOT close the file handle.
            dst.close()
            src.close()
        after = _counts(temp)
        if after != before:
            raise MigrationError(f"目标数据库校验不通过：{before} != {after}")
        dispose_engine(temp)
        os.replace(temp, target)
    except Exception as exc:
        _remove_file(temp)
        for sidecar in _sidecars(temp):
            _remove_file(sidecar)
        raise MigrationError(f"数据库迁移失败，原数据未改动：{exc}") from exc
    result: dict[str, Any] = {
        "from": str(source), "to": str(target),
        "tables": len(before), "counts": before,
        "verified": True, "backupKept": not purge_old,
    }
    if purge_old:
        dispose_engine(source)
        for sidecar in _sidecars(source):
            _remove_file(sidecar)
        _remove_file(source)
        result["sourceRemoved"] = True
    return result


def migrate_pdfs(pdf_from: str | Path, pdf_to: str | Path, *, purge_old: bool = False) -> dict[str, Any]:
    """Copy + verify + switch; conflicts, missing files or errors keep source intact."""
    source = _resolve(pdf_from)
    target = _resolve(pdf_to)
    if not source.is_dir():
        raise MigrationError(f"源 PDF 目录不存在：{source}")
    if source == target:
        raise MigrationError("目标 PDF 目录与源目录相同")
    if target.exists() and any(target.iterdir()):
        raise MigrationError(f"目标 PDF 目录已有文件，不覆盖：{target}")
    staging = target.with_name(target.name + ".migrating")
    if staging.exists():
        raise MigrationError(f"存在上次中断的暂存目录，请先清理或回滚：{staging}")
    files = sorted(p for p in source.iterdir() if p.is_file())
    total = 0
    try:
        staging.mkdir(parents=True, exist_ok=False)
        for item in files:
            data = item.read_bytes()
            if not data.startswith(b"%PDF-"):
                raise MigrationError(f"源目录中存在非 PDF 文件：{item.name}")
            copied = staging / item.name
            shutil.copy2(item, copied)
            if hashlib.sha256(copied.read_bytes()).digest() != hashlib.sha256(data).digest():
                raise MigrationError(f"复制校验失败：{item.name}")
            total += len(data)
        if target.exists():
            for item in staging.iterdir():
                os.replace(item, target / item.name)
            staging.rmdir()
        else:
            os.replace(staging, target)
    except Exception as exc:
        shutil.rmtree(staging, ignore_errors=True)
        raise MigrationError(f"PDF 迁移失败，原目录未改动：{exc}") from exc
    result: dict[str, Any] = {
        "from": str(source), "to": str(target),
        "files": len(files), "bytes": total, "verified": True, "backupKept": not purge_old,
    }
    if purge_old:
        for item in files:
            _remove_file(item)
        result["sourceRemoved"] = True
    return result


def run_migration(
    db_to: str | Path | None = None,
    pdf_to: str | Path | None = None,
    *,
    purge_old: bool = False,
) -> dict[str, Any]:
    """Execute both migrations, then atomically update the local config once."""
    if not db_to and not pdf_to:
        raise MigrationError("请至少指定 --db-to 或 --pdf-to")
    preview = plan(db_to, pdf_to, purge_old)
    report: dict[str, Any] = {"plan": preview, "db": None, "pdfs": None, "config": None}
    if db_to:
        report["db"] = migrate_db(preview["source"]["dbPath"], db_to, purge_old=purge_old)
    if pdf_to:
        report["pdfs"] = migrate_pdfs(preview["source"]["pdfDir"], pdf_to, purge_old=purge_old)
    config = paths.write_config(db_to=db_to, pdf_to=pdf_to)
    report["config"] = {"path": str(paths.config_path()), "values": config}
    report["rollback"] = (
        f"把 {paths.config_path()} 中的路径改回原值（或删除该文件）并重启服务；"
        + ("原文件已由 --purge-old 清理，请先确保新路径数据完好" if purge_old else "原数据库与 PDF 仍保留在原路径，可直接切回")
    )
    if preview["envOverrides"]["dbPath"] or preview["envOverrides"]["pdfDir"]:
        report["warning"] = "环境变量优先级高于配置文件；如需让新路径生效，请同步更新或取消 DAILYPAPER_DB_PATH / DAILYPAPER_PDF_DIR"
    return report
