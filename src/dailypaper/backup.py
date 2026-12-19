"""Verified local backup and restore for the private database and PDFs."""

from __future__ import annotations

import hashlib
import json
import os
import shutil
import sqlite3
import stat
import tempfile
import zipfile
from pathlib import Path, PurePosixPath
from typing import Any

from dailypaper import paths
from dailypaper.db import Base, dispose_engine

BACKUP_VERSION = 1
SCHEMA_VERSION = 1
DATABASE_ENTRY = "database.sqlite"
MANIFEST_ENTRY = "manifest.json"


class BackupError(Exception):
    """Safe, user-facing backup or restore error."""


def _sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def _snapshot_database(source: Path, destination: Path) -> None:
    if not source.is_file():
        raise BackupError(f"源数据库不存在：{source}")
    src = sqlite3.connect(source.as_posix())
    dst = sqlite3.connect(destination.as_posix())
    try:
        src.backup(dst)
    finally:
        dst.close()
        src.close()


def _file_manifest(path: Path, archive_name: str) -> dict[str, Any]:
    return {
        "path": archive_name,
        "size": path.stat().st_size,
        "sha256": _sha256(path),
    }


def create_backup(
    archive_path: str | Path,
    db_path: str | Path | None = None,
    pdf_dir: str | Path | None = None,
) -> dict[str, Any]:
    """Create an atomic ZIP containing a consistent SQLite snapshot and PDFs."""
    database = Path(db_path).expanduser().resolve() if db_path else paths.resolve_db_path()
    pdf_root = Path(pdf_dir).expanduser().resolve() if pdf_dir else paths.resolve_pdf_dir()
    archive = Path(archive_path).expanduser().resolve()
    if archive.exists():
        raise BackupError(f"备份目标已存在，不覆盖：{archive}")
    archive.parent.mkdir(parents=True, exist_ok=True)

    with tempfile.TemporaryDirectory(prefix=".dailypaper-backup-", dir=archive.parent) as temp_name:
        temp = Path(temp_name)
        snapshot = temp / DATABASE_ENTRY
        try:
            _snapshot_database(database, snapshot)
            dispose_engine(snapshot)
            pdf_files = sorted(
                (item for item in pdf_root.rglob("*") if item.is_file() and not item.is_symlink()),
                key=lambda item: item.as_posix(),
            ) if pdf_root.is_dir() else []
            entries = [_file_manifest(snapshot, DATABASE_ENTRY)]
            for item in pdf_files:
                relative = item.relative_to(pdf_root).as_posix()
                if PurePosixPath(relative).is_absolute() or ".." in PurePosixPath(relative).parts:
                    raise BackupError(f"PDF 文件路径不安全：{relative}")
                entries.append(_file_manifest(item, f"pdfs/{relative}"))
            manifest = {
                "version": BACKUP_VERSION,
                "schemaVersion": SCHEMA_VERSION,
                "database": str(database),
                "pdfCount": len(pdf_files),
                "files": entries,
            }
            staged_archive = temp / "backup.zip"
            with zipfile.ZipFile(staged_archive, "w", compression=zipfile.ZIP_DEFLATED) as bundle:
                bundle.write(snapshot, DATABASE_ENTRY)
                for item in pdf_files:
                    bundle.write(item, f"pdfs/{item.relative_to(pdf_root).as_posix()}")
                bundle.writestr(MANIFEST_ENTRY, json.dumps(manifest, ensure_ascii=False, indent=2))
            if os.name == "posix":
                staged_archive.chmod(stat.S_IRUSR | stat.S_IWUSR)
            # Windows' os.fsync requires a writable descriptor; a read-only
            # handle raises EBADF there even though POSIX accepts it.
            with staged_archive.open("r+b") as handle:
                os.fsync(handle.fileno())
            os.link(staged_archive, archive)
            staged_archive.unlink()
        except (OSError, sqlite3.Error, zipfile.BadZipFile) as exc:
            raise BackupError(f"备份失败，原数据未改动：{exc}") from exc

    return {
        "archive": str(archive),
        "database": str(database),
        "pdfFiles": len(pdf_files),
        "bytes": archive.stat().st_size,
        "containsSecrets": True,
    }


def _validated_entries(archive_path: str | Path, destination: Path) -> tuple[dict[str, Any], list[str]]:
    archive = Path(archive_path).expanduser().resolve()
    if not archive.is_file():
        raise BackupError(f"备份文件不存在：{archive}")
    try:
        with zipfile.ZipFile(archive) as bundle:
            names = bundle.namelist()
            if (
                len(names) != len(set(names))
                or MANIFEST_ENTRY not in names
                or bundle.getinfo(MANIFEST_ENTRY).file_size > 1024 * 1024
            ):
                raise BackupError("备份清单缺失或归档包含重复文件名")
            for name in names:
                parsed = PurePosixPath(name)
                if (
                    not name
                    or parsed.is_absolute()
                    or parsed.as_posix() != name
                    or ".." in parsed.parts
                    or "\\" in name
                ):
                    raise BackupError(f"备份包含不安全路径：{name}")
            manifest = json.loads(bundle.read(MANIFEST_ENTRY))
            if not isinstance(manifest, dict):
                raise BackupError("备份清单格式无效")
            if manifest.get("version") != BACKUP_VERSION:
                raise BackupError(f"不支持的备份版本：{manifest.get('version')!r}")
            if manifest.get("schemaVersion") != SCHEMA_VERSION:
                raise BackupError(f"不支持的数据库 schema 版本：{manifest.get('schemaVersion')!r}")
            entries = manifest.get("files")
            if not isinstance(entries, list) or any(not isinstance(entry, dict) for entry in entries):
                raise BackupError("备份清单格式无效")
            if any(
                not isinstance(entry.get("path"), str)
                or not isinstance(entry.get("size"), int)
                or isinstance(entry.get("size"), bool)
                or entry["size"] < 0
                or not isinstance(entry.get("sha256"), str)
                for entry in entries
            ):
                raise BackupError("备份清单中的文件信息无效")
            expected = {entry["path"] for entry in entries}
            if (
                len(expected) != len(entries)
                or expected != set(names) - {MANIFEST_ENTRY}
                or DATABASE_ENTRY not in expected
            ):
                raise BackupError("备份文件列表与清单不一致")
            if any(name != DATABASE_ENTRY and not name.startswith("pdfs/") for name in expected):
                raise BackupError("备份包含不支持的文件路径")
            pdf_count = sum(name.startswith("pdfs/") for name in expected)
            if manifest.get("pdfCount") != pdf_count:
                raise BackupError("备份中的 PDF 数量与清单不一致")
            for entry in entries:
                name = entry["path"]
                info = bundle.getinfo(name)
                if info.file_size != entry["size"]:
                    raise BackupError(f"校验失败：{name}")
                target = destination / name
                target.parent.mkdir(parents=True, exist_ok=True)
                digest = hashlib.sha256()
                size = 0
                with bundle.open(info) as source, target.open("wb") as output:
                    for chunk in iter(lambda: source.read(1024 * 1024), b""):
                        size += len(chunk)
                        digest.update(chunk)
                        output.write(chunk)
                if size != entry["size"] or digest.hexdigest() != entry.get("sha256"):
                    raise BackupError(f"校验失败：{name}")
    except BackupError:
        raise
    except (OSError, TypeError, ValueError, KeyError, zipfile.BadZipFile, json.JSONDecodeError) as exc:
        raise BackupError(f"备份损坏或无法读取：{exc}") from exc

    database = destination / DATABASE_ENTRY
    connection: sqlite3.Connection | None = None
    try:
        connection = sqlite3.connect(database.as_posix())
        result = connection.execute("PRAGMA integrity_check").fetchone()
        tables = {row[0] for row in connection.execute("SELECT name FROM sqlite_master WHERE type='table'")}
        expected_tables = set(Base.metadata.tables)
        if result is None or result[0] != "ok":
            raise BackupError("备份数据库完整性检查失败")
        if not expected_tables.issubset(tables):
            raise BackupError("备份数据库缺少当前版本所需的数据表")
    except sqlite3.Error as exc:
        raise BackupError(f"备份数据库无法读取或校验：{exc}") from exc
    finally:
        if connection is not None:
            connection.close()

    return manifest, names


def inspect_backup(archive_path: str | Path) -> dict[str, Any]:
    """Validate all checksums and SQLite integrity without changing user data."""
    with tempfile.TemporaryDirectory(prefix="dailypaper-backup-check-") as temp_name:
        manifest, names = _validated_entries(archive_path, Path(temp_name))
    return {
        "ok": True,
        "version": manifest["version"],
        "files": len(names) - 1,
        "pdfFiles": manifest.get("pdfCount", 0),
    }


def restore_backup(
    archive_path: str | Path,
    db_path: str | Path | None = None,
    pdf_dir: str | Path | None = None,
    *,
    overwrite: bool = False,
    dry_run: bool = False,
) -> dict[str, Any]:
    """Restore verified data; refuse existing targets unless rollback is saved."""
    database = Path(db_path).expanduser().resolve() if db_path else paths.resolve_db_path()
    pdf_root = Path(pdf_dir).expanduser().resolve() if pdf_dir else paths.resolve_pdf_dir()
    if database == pdf_root or database in pdf_root.parents or pdf_root in database.parents:
        raise BackupError("数据库文件与 PDF 目录不能互相包含")
    if database.exists() and not database.is_file():
        raise BackupError(f"数据库目标不是文件：{database}")
    if pdf_root.exists() and not pdf_root.is_dir():
        raise BackupError(f"PDF 目标不是目录：{pdf_root}")
    pdf_target_exists = pdf_root.exists()
    pdf_exists = pdf_target_exists and any(pdf_root.iterdir())
    database_exists = database.exists()
    if (database_exists or pdf_exists) and not overwrite:
        raise BackupError("目标位置已有数据；如需替换，请先备份并显式指定 --overwrite")

    database.parent.mkdir(parents=True, exist_ok=True)
    pdf_root.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".dailypaper-restore-", dir=database.parent) as temp_name:
        stage = Path(temp_name)
        manifest, _ = _validated_entries(archive_path, stage)
        staged_database = stage / DATABASE_ENTRY
        staged_pdf = stage / "pdfs"
        if dry_run:
            return {
                "ok": True,
                "dryRun": True,
                "database": str(database),
                "pdfDir": str(pdf_root),
                "pdfFiles": manifest.get("pdfCount", 0),
            }

        rollback: Path | None = None
        if database_exists or pdf_exists:
            if not database_exists:
                raise BackupError("目标 PDF 目录已有数据但数据库缺失，无法生成完整回滚备份")
            rollback = database.with_name(f"{database.name}.rollback.zip")
            if rollback.exists():
                raise BackupError(f"回滚备份已存在，不覆盖：{rollback}")
            create_backup(rollback, database, pdf_root)

        staged_pdf.mkdir(parents=True, exist_ok=True)
        old_pdf = pdf_root.with_name(f".{pdf_root.name}.dailypaper-rollback")
        if old_pdf.exists():
            raise BackupError(f"回滚目录已存在：{old_pdf}")
        pdf_stage_parent = Path(tempfile.mkdtemp(prefix=".dailypaper-restore-", dir=pdf_root.parent))
        install_pdf = pdf_stage_parent / "pdfs"
        try:
            shutil.copytree(staged_pdf, install_pdf)
        except OSError as exc:
            shutil.rmtree(pdf_stage_parent, ignore_errors=True)
            raise BackupError(f"无法准备 PDF 恢复文件：{exc}") from exc

        dispose_engine(database)
        old_database = stage / "database.previous"
        db_wal = Path(f"{database}-wal")
        db_shm = Path(f"{database}-shm")
        old_wal = stage / "database.previous-wal"
        old_shm = stage / "database.previous-shm"
        database_installed = False
        pdf_installed = False
        try:
            if database_exists:
                os.replace(database, old_database)
            if db_wal.exists():
                os.replace(db_wal, old_wal)
            if db_shm.exists():
                os.replace(db_shm, old_shm)
            if pdf_target_exists:
                os.replace(pdf_root, old_pdf)
            os.replace(staged_database, database)
            database_installed = True
            os.replace(install_pdf, pdf_root)
            pdf_installed = True
            if os.name == "posix":
                database.chmod(stat.S_IRUSR | stat.S_IWUSR)
            if old_pdf.exists():
                shutil.rmtree(old_pdf, ignore_errors=True)
        except OSError as exc:
            if pdf_installed and pdf_root.exists():
                shutil.rmtree(pdf_root)
            if old_pdf.exists():
                os.replace(old_pdf, pdf_root)
            if database_installed and database.exists():
                database.unlink()
            if old_database.exists():
                os.replace(old_database, database)
            if old_wal.exists():
                os.replace(old_wal, db_wal)
            if old_shm.exists():
                os.replace(old_shm, db_shm)
            shutil.rmtree(pdf_stage_parent, ignore_errors=True)
            raise BackupError(f"恢复失败：{exc}; 原数据回滚备份：{rollback or '无'}") from exc
        finally:
            shutil.rmtree(pdf_stage_parent, ignore_errors=True)

    return {
        "ok": True,
        "dryRun": False,
        "database": str(database),
        "pdfDir": str(pdf_root),
        "pdfFiles": manifest.get("pdfCount", 0),
        "rollback": str(rollback) if rollback else None,
    }
