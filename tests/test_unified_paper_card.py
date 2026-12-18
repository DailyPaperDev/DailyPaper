"""Offline tests for local database initialization and on-demand translation."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path
from unittest.mock import AsyncMock, patch

from fastapi.testclient import TestClient
from sqlalchemy import select

from dailypaper import store
from dailypaper.api import create_app
from dailypaper.db import AppSetting, Favorite, Feedback, Paper, dispose_engine, init_db, open_session
from tests.factories import seed_test_database


class DatabaseInitializationTests(unittest.TestCase):
    def test_initializer_creates_schema_and_preserves_reader_state(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            db = str(Path(tmp) / "test.db")
            paper_id = seed_test_database(db)[0]
            with open_session(db) as session:
                row = session.get(Paper, paper_id)
                self.assertGreaterEqual(len(row.abstract), 80)
                self.assertFalse(row.pool_only)
                session.add(Feedback(paper_id=paper_id, rating=4, updated_at="2026-12-18T00:00:00Z"))
                session.add(Favorite(paper_id=paper_id, folder="待读", note="笔记", created_at="x", updated_at="x"))
                row.abstract_zh = "已有译文"
                session.commit()
            init_db(db)
            with open_session(db) as session:
                self.assertEqual(session.get(Feedback, paper_id).rating, 4)
                self.assertEqual(session.get(Favorite, paper_id).note, "笔记")
                self.assertEqual(session.get(Paper, paper_id).abstract_zh, "已有译文")
            dispose_engine(db)


class TranslationFieldTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.db = Path(self.tmp.name) / "test.db"
        seed_test_database(self.db)
        with open_session(self.db) as session:
            session.add(AppSetting(key=store.AI_SETTING_KEY, value="sk-legacy-9999"))
            session.commit()
        self.addCleanup(dispose_engine, self.db)

    def test_translate_works_for_database_paper_with_stable_field(self) -> None:
        with open_session(self.db) as session:
            paper = session.scalars(select(Paper).where(Paper.pool_only == False)).first()  # noqa: E712
            self.assertIsNotNone(paper)
            paper_id = paper.id
        with TestClient(create_app(self.db)) as client:
            with patch("dailypaper.api.translate_abstract", new=AsyncMock(return_value="中文译文")) as mock:
                response = client.post("/api/translate", json={"paperId": paper_id, "field": "abstract"})
            self.assertEqual(response.status_code, 200, response.text)
            self.assertEqual(response.json()["text"], "中文译文")
            self.assertFalse(response.json()["cached"])
            mock.assert_awaited_once()
            with patch("dailypaper.api.translate_abstract", new=AsyncMock(return_value="其他译文")) as mock2:
                cached = client.post("/api/translate", json={"paperId": paper_id}).json()
            self.assertTrue(cached["cached"])
            mock2.assert_not_called()

    def test_translate_rejects_unsupported_field_and_unknown_paper(self) -> None:
        with TestClient(create_app(self.db)) as client:
            self.assertEqual(
                client.post("/api/translate", json={"paperId": "test-paper-001", "field": "method"}).status_code,
                400,
            )
            self.assertEqual(client.post("/api/translate", json={"paperId": "nope"}).status_code, 404)

    def test_every_database_paper_has_abstract_source(self) -> None:
        with open_session(self.db) as session:
            rows = session.scalars(select(Paper)).all()
        self.assertEqual(len(rows), 100)
        for row in rows:
            self.assertGreaterEqual(len(row.abstract or ""), 80, row.id)


if __name__ == "__main__":
    unittest.main()
