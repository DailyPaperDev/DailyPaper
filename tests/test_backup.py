from __future__ import annotations

import os
import sqlite3
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch

from sqlalchemy import select

from dailypaper.backup import BackupError, create_backup, inspect_backup, restore_backup
from dailypaper.db import AiProvider, Favorite, Feedback, LocalPdf, Meta, Paper, dispose_engine, open_session
from tests.factories import seed_test_database

PDF_BODY = b"%PDF-1.4\nsynthetic pdf fixture\n%%EOF\n"


class BackupTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.source_db = self.root / "source" / "radar.db"
        self.source_pdfs = self.root / "source" / "pdfs"
        self.source_pdfs.mkdir(parents=True)
        self.paper_ids = seed_test_database(self.source_db, count=3)
        self.paper_id = self.paper_ids[0]
        self.pdf_name = "paper.pdf"
        (self.source_pdfs / self.pdf_name).write_bytes(PDF_BODY)
        with open_session(self.source_db) as session, session.begin():
            session.add(Feedback(paper_id=self.paper_id, rating=5, updated_at="2026-12-18T00:00:00Z"))
            session.add(Favorite(
                paper_id=self.paper_id, folder="Read later", note="private note",
                created_at="2026-12-18T00:00:00Z", updated_at="2026-12-18T00:00:00Z",
            ))
            session.add(AiProvider(
                id="provider-test", name="Test", provider_type="openai-compatible",
                base_url="https://example.org/v1", model="test-model", api_key="fixture-secret",
                is_default=True, created_at="2026-12-18T00:00:00Z", updated_at="2026-12-18T00:00:00Z",
            ))
            session.add(LocalPdf(
                paper_id=self.paper_id, file_name=self.pdf_name, source_url="https://example.org/paper.pdf",
                downloaded_at="2026-12-18T00:00:00Z", size_bytes=len(PDF_BODY), status="ready",
            ))
        self.addCleanup(dispose_engine, self.source_db)

    def test_backup_verify_and_restore_private_data_and_pdf(self) -> None:
        archive = self.root / "backups" / "snapshot.zip"
        result = create_backup(archive, self.source_db, self.source_pdfs)
        self.assertEqual(result["pdfFiles"], 1)
        self.assertTrue(inspect_backup(archive)["ok"])
        self.assertEqual(
            restore_backup(archive, self.root / "restored" / "radar.db", self.root / "restored" / "pdfs")["pdfFiles"],
            1,
        )

        restored_db = self.root / "restored" / "radar.db"
        self.addCleanup(dispose_engine, restored_db)
        with open_session(restored_db) as session:
            self.assertEqual(session.get(Feedback, self.paper_id).rating, 5)
            self.assertEqual(session.get(Favorite, self.paper_id).note, "private note")
            self.assertEqual(session.get(AiProvider, "provider-test").api_key, "fixture-secret")
            self.assertEqual(len(session.scalars(select(Paper)).all()), 3)
        self.assertEqual((self.root / "restored" / "pdfs" / self.pdf_name).read_bytes(), PDF_BODY)

    def test_backup_includes_committed_wal_data(self) -> None:
        connection = sqlite3.connect(self.source_db)
        try:
            connection.execute("PRAGMA wal_autocheckpoint=0")
            connection.execute("INSERT INTO meta (key, value) VALUES (?, ?)", ("wal-fixture", "committed"))
            connection.commit()
            self.assertTrue(Path(f"{self.source_db}-wal").exists())
            archive = self.root / "wal-snapshot.zip"
            create_backup(archive, self.source_db, self.source_pdfs)
        finally:
            connection.close()

        restored_db = self.root / "wal-restored" / "radar.db"
        self.addCleanup(dispose_engine, restored_db)
        restore_backup(archive, restored_db, self.root / "wal-restored" / "pdfs")
        with open_session(restored_db) as session:
            self.assertEqual(session.get(Meta, "wal-fixture").value, "committed")

    def test_default_conflict_dry_run_and_explicit_overwrite_rollback(self) -> None:
        archive = self.root / "snapshot.zip"
        create_backup(archive, self.source_db, self.source_pdfs)
        target_db = self.root / "target" / "radar.db"
        target_pdfs = self.root / "target" / "pdfs"
        seed_test_database(target_db, count=1)
        target_pdfs.mkdir(parents=True)
        (target_pdfs / "old.pdf").write_bytes(PDF_BODY)
        self.addCleanup(dispose_engine, target_db)

        with self.assertRaises(BackupError):
            restore_backup(archive, target_db, target_pdfs)
        self.assertTrue(restore_backup(archive, target_db, target_pdfs, overwrite=True, dry_run=True)["dryRun"])
        result = restore_backup(archive, target_db, target_pdfs, overwrite=True)
        rollback = Path(result["rollback"])
        self.assertTrue(inspect_backup(rollback)["ok"])
        self.assertEqual((target_pdfs / self.pdf_name).read_bytes(), PDF_BODY)
        self.assertFalse((target_pdfs / "old.pdf").exists())

    def test_failed_install_restores_original_database_and_pdfs(self) -> None:
        archive = self.root / "snapshot.zip"
        create_backup(archive, self.source_db, self.source_pdfs)
        target_db = self.root / "target" / "radar.db"
        target_pdfs = self.root / "target" / "pdfs"
        target_ids = seed_test_database(target_db, count=1)
        target_pdfs.mkdir(parents=True)
        (target_pdfs / "old.pdf").write_bytes(PDF_BODY)
        self.addCleanup(dispose_engine, target_db)
        real_replace = os.replace

        def fail_pdf_install(source: str | Path, destination: str | Path) -> None:
            source_path = Path(source)
            if Path(destination) == target_pdfs and source_path.parent.name.startswith(".dailypaper-restore-"):
                raise OSError("simulated PDF switch failure")
            real_replace(source, destination)

        with patch("dailypaper.backup.os.replace", side_effect=fail_pdf_install):
            with self.assertRaisesRegex(BackupError, "simulated PDF switch failure"):
                restore_backup(archive, target_db, target_pdfs, overwrite=True)

        self.assertEqual((target_pdfs / "old.pdf").read_bytes(), PDF_BODY)
        self.assertFalse((target_pdfs / self.pdf_name).exists())
        with open_session(target_db) as session:
            self.assertEqual(len(session.scalars(select(Paper)).all()), 1)
            self.assertIsNotNone(session.get(Paper, target_ids[0]))
        self.assertTrue((target_db.with_name(f"{target_db.name}.rollback.zip")).is_file())

    def test_corrupt_archive_fails_without_restoring_target(self) -> None:
        archive = self.root / "snapshot.zip"
        create_backup(archive, self.source_db, self.source_pdfs)
        corrupted = self.root / "corrupted.zip"
        with zipfile.ZipFile(archive) as source, zipfile.ZipFile(corrupted, "w") as target:
            for name in source.namelist():
                data = source.read(name)
                target.writestr(name, data + b"corruption" if name == "database.sqlite" else data)
        target_db = self.root / "untouched" / "radar.db"
        target_pdfs = self.root / "untouched" / "pdfs"
        with self.assertRaises(BackupError):
            restore_backup(corrupted, target_db, target_pdfs)
        self.assertFalse(target_db.exists())
        self.assertFalse(target_pdfs.exists())

    def test_malformed_manifest_fails_with_user_facing_backup_error(self) -> None:
        archive = self.root / "malformed.zip"
        with zipfile.ZipFile(archive, "w") as bundle:
            bundle.writestr("manifest.json", "[]")
        with self.assertRaisesRegex(BackupError, "清单格式无效"):
            inspect_backup(archive)
if __name__ == "__main__":
    unittest.main()
