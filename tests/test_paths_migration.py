"""Offline tests for DP-005: path configuration and explicit, verifiable migration."""

from __future__ import annotations

import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from fastapi.testclient import TestClient
from sqlalchemy import select

from dailypaper import content, migration, paths, pdfstore, store
from dailypaper.api import create_app
from dailypaper.config import CONTENT_PATH, DEFAULT_DB_PATH, RUNTIME_DIR
from dailypaper.db import Favorite, Feedback, LocalPdf, Paper, dispose_engine, open_session

PDF_BODY = b"%PDF-1.4\n" + b"x" * 180 + b"\n%%EOF\n"


class MigrationTestBase(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.config = self.root / "paths.json"
        env = patch.dict(os.environ, {
            paths.ENV_CONFIG: str(self.config),
            paths.ENV_DB_PATH: "",
            paths.ENV_PDF_DIR: "",
        })
        env.start()
        self.addCleanup(env.stop)
        self.db = self.root / "source.db"
        self.pdf_dir = self.root / "pdfs"
        self.pdf_dir.mkdir()
        content.sync_from_json(json.loads(CONTENT_PATH.read_text(encoding="utf-8")), self.db)
        with open_session(self.db) as session:
            self.paper_id = session.scalars(select(Paper)).first().id
            session.add(Feedback(paper_id=self.paper_id, rating=5, updated_at="2026-12-18T00:00:00Z"))
            session.add(Favorite(paper_id=self.paper_id, folder="待精读", note="迁移前的笔记",
                                created_at="x", updated_at="x"))
            session.commit()
        self.file_name = pdfstore.safe_file_name(self.paper_id)
        (self.pdf_dir / self.file_name).write_bytes(PDF_BODY)
        (self.pdf_dir / pdfstore.safe_file_name("another-paper")).write_bytes(PDF_BODY)
        with open_session(self.db) as session:
            session.add(LocalPdf(
                paper_id=self.paper_id, file_name=self.file_name,
                source_url="https://example.org/open.pdf", downloaded_at="2026-12-18T00:00:00Z",
                size_bytes=len(PDF_BODY), status="ready",
            ))
            session.commit()
        paths.write_config(db_to=self.db, pdf_to=self.pdf_dir)
        self.addCleanup(dispose_engine, self.db)


class PathConfigTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.config = self.root / "paths.json"
        env = patch.dict(os.environ, {
            paths.ENV_CONFIG: str(self.config),
            paths.ENV_DB_PATH: "",
            paths.ENV_PDF_DIR: "",
        })
        env.start()
        self.addCleanup(env.stop)

    def test_priority_default_config_environment(self) -> None:
        self.assertEqual(paths.resolve_db_path(), DEFAULT_DB_PATH.resolve())
        self.assertEqual(paths.resolve_pdf_dir(), (RUNTIME_DIR / "pdfs").resolve())
        custom_db = self.root / "custom" / "radar.db"
        custom_pdf = self.root / "custom" / "pdfs"
        paths.write_config(db_to=custom_db, pdf_to=custom_pdf)
        self.assertEqual(paths.resolve_db_path(), custom_db.resolve())
        self.assertEqual(paths.resolve_pdf_dir(), custom_pdf.resolve())
        with patch.dict(os.environ, {
            paths.ENV_DB_PATH: str(self.root / "env.db"),
            paths.ENV_PDF_DIR: str(self.root / "env-pdfs"),
        }):
            self.assertEqual(paths.resolve_db_path(), (self.root / "env.db").resolve())
            self.assertEqual(paths.resolve_pdf_dir(), (self.root / "env-pdfs").resolve())
            self.assertEqual(paths.describe()["dbSource"], "environment")
        self.assertEqual(paths.describe()["dbSource"], "config")
        self.assertEqual(paths.describe()["pdfSource"], "config")
        self.assertTrue(paths.describe()["configExists"])

    def test_explicit_argument_wins_and_invalid_config_fails(self) -> None:
        paths.write_config(db_to=self.root / "configured.db", pdf_to=self.root / "configured-pdfs")
        self.assertEqual(paths.resolve_db_path(self.root / "argument.db"), (self.root / "argument.db").resolve())
        self.config.write_text("not-json", encoding="utf-8")
        with self.assertRaises(paths.PathConfigError):
            paths.load_config()
        self.config.write_text(json.dumps({"dbPath": 123}), encoding="utf-8")
        with self.assertRaises(paths.PathConfigError):
            paths.load_config()


class MigrationTests(MigrationTestBase):
    def test_plan_reports_source_target_and_impact(self) -> None:
        target = self.root / "new" / "radar.db"
        preview = migration.plan(db_to=target, pdf_to=self.root / "new-pdfs")
        self.assertEqual(preview["source"]["dbPath"], str(self.db))
        self.assertEqual(preview["source"]["pdfDir"], str(self.pdf_dir))
        self.assertEqual(preview["target"]["dbPath"], str(target.resolve()))
        self.assertEqual(preview["impact"]["database"], 1)
        self.assertEqual(preview["impact"]["pdfFiles"], 2)
        with self.assertRaises(migration.MigrationError):
            migration.plan()

    def test_migrate_db_verifies_wal_data_and_keeps_source(self) -> None:
        target = self.root / "moved" / "radar.db"
        result = migration.migrate_db(self.db, target)
        self.assertTrue(result["verified"])
        self.assertTrue(result["backupKept"])
        self.assertEqual(result["counts"]["papers"], 100)
        self.assertEqual(result["counts"]["feedback"], 1)
        self.assertEqual(result["counts"]["local_pdfs"], 1)
        self.assertEqual(migration._counts(target), migration._counts(self.db))
        state = store.get_state(target)
        self.assertEqual(state["feedback"]["ratings"][self.paper_id], 5)
        self.assertEqual(state["favorites"][0]["note"], "迁移前的笔记")
        self.assertTrue(self.db.is_file())
        dispose_engine(target)

    def test_migrate_db_refuses_existing_target_without_touching_source(self) -> None:
        target = self.root / "existing.db"
        target.write_bytes(b"do not overwrite")
        with self.assertRaises(migration.MigrationError):
            migration.migrate_db(self.db, target)
        self.assertEqual(target.read_bytes(), b"do not overwrite")
        self.assertEqual(migration._counts(self.db)["papers"], 100)
        with self.assertRaises(migration.MigrationError):
            migration.migrate_db(self.root / "missing.db", self.root / "new.db")

    def test_migrate_pdfs_copies_verifies_and_switches(self) -> None:
        target = self.root / "moved-pdfs"
        result = migration.migrate_pdfs(self.pdf_dir, target)
        self.assertEqual(result["files"], 2)
        self.assertTrue(result["verified"])
        self.assertEqual((target / self.file_name).read_bytes(), PDF_BODY)
        self.assertEqual(len(list(target.iterdir())), 2)
        self.assertTrue((self.pdf_dir / self.file_name).is_file())
        self.assertFalse(target.with_name(target.name + ".migrating").exists())

    def test_migrate_pdfs_conflict_and_non_pdf_preserve_source(self) -> None:
        occupied = self.root / "occupied"
        occupied.mkdir()
        (occupied / "other.pdf").write_bytes(PDF_BODY)
        with self.assertRaises(migration.MigrationError):
            migration.migrate_pdfs(self.pdf_dir, occupied)
        self.assertEqual((occupied / "other.pdf").read_bytes(), PDF_BODY)
        (self.pdf_dir / "notes.txt").write_text("not a pdf", encoding="utf-8")
        target = self.root / "clean-target"
        with self.assertRaises(migration.MigrationError):
            migration.migrate_pdfs(self.pdf_dir, target)
        self.assertFalse(target.exists())
        self.assertFalse(target.with_name(target.name + ".migrating").exists())
        self.assertTrue((self.pdf_dir / self.file_name).is_file())

    def test_purge_old_only_after_verified_switch(self) -> None:
        new_db = self.root / "purged.db"
        new_pdf = self.root / "purged-pdfs"
        db_result = migration.migrate_db(self.db, new_db, purge_old=True)
        pdf_result = migration.migrate_pdfs(self.pdf_dir, new_pdf, purge_old=True)
        self.assertTrue(db_result["sourceRemoved"])
        self.assertTrue(pdf_result["sourceRemoved"])
        self.assertFalse(self.db.is_file())
        self.assertEqual(list(self.pdf_dir.iterdir()), [])
        self.assertEqual((new_pdf / self.file_name).read_bytes(), PDF_BODY)
        dispose_engine(new_db)

    def test_run_migration_writes_config_and_app_opens_migrated_pdf(self) -> None:
        new_db = self.root / "final" / "radar.db"
        new_pdf = self.root / "final-pdfs"
        report = migration.run_migration(db_to=new_db, pdf_to=new_pdf)
        self.assertTrue(report["db"]["verified"])
        self.assertTrue(report["pdfs"]["verified"])
        self.assertEqual(paths.describe()["dbPath"], str(new_db.resolve()))
        self.assertEqual(paths.describe()["pdfDir"], str(new_pdf.resolve()))
        self.assertEqual(pdfstore.pdf_dir(), new_pdf.resolve())
        with TestClient(create_app(new_db)) as client:
            state = client.get("/api/data").json()
            self.assertIn(self.paper_id, state["localPdfs"])
            self.assertEqual(state["feedback"]["ratings"][self.paper_id], 5)
            response = client.get(f"/api/papers/{self.paper_id}/pdf")
            self.assertEqual(response.status_code, 200)
            self.assertEqual(response.content, PDF_BODY)
        # Old database is no longer written to.
        with open_session(self.db) as session:
            self.assertEqual(len(session.scalars(select(Feedback)).all()), 1)
        dispose_engine(new_db)

    def test_api_paths_endpoint_shows_current_paths(self) -> None:
        with TestClient(create_app(self.db)) as client:
            body = client.get("/api/paths").json()
        self.assertTrue(body["ok"])
        self.assertEqual(body["dbPath"], str(self.db))
        self.assertEqual(body["pdfDir"], str(self.pdf_dir))
        self.assertEqual(body["configPath"], str(self.config))
        self.assertIn("migrate", body["hint"])


if __name__ == "__main__":
    unittest.main()
