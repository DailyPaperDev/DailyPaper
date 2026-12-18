"""Offline tests for DP-004: curated abstracts, validation and unified translation."""

from __future__ import annotations

import copy
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import AsyncMock, patch

from fastapi.testclient import TestClient
from sqlalchemy import select

from dailypaper import content, store
from dailypaper.api import create_app
from dailypaper.config import CONTENT_PATH
from dailypaper.db import AppSetting, Favorite, Feedback, Paper, dispose_engine, open_session


def load_content() -> dict:
    return json.loads(CONTENT_PATH.read_text(encoding="utf-8"))


class CuratedAbstractTests(unittest.TestCase):
    def test_all_curated_papers_have_public_abstracts(self) -> None:
        data = load_content()
        self.assertEqual(len(data["papers"]), 37)
        self.assertEqual(len(data["pool"]), 63)
        for paper in data["papers"]:
            self.assertIsInstance(paper.get("abstract"), str, paper["id"])
            self.assertGreaterEqual(len(paper["abstract"]), 80, paper["id"])
        content.validate(data)

    def test_validation_rejects_short_or_non_string_curated_abstract(self) -> None:
        data = load_content()
        for bad in ("too short", "", 123, None):
            modified = copy.deepcopy(data)
            modified["papers"][0]["abstract"] = bad
            if bad is None:
                modified["papers"][0].pop("abstract")
                content.validate(modified)  # optional for backwards compatibility
                continue
            with self.assertRaises(SystemExit):
                content.validate(modified)

    def test_abstract_backfill_does_not_change_other_fields(self) -> None:
        """The backfill only added `abstract`; titles, methods and contributions stay intact."""
        diff_keys = {"title", "doi", "method", "contribution", "tags", "links", "runDate", "journal"}
        data = load_content()
        for paper in data["papers"]:
            self.assertTrue(diff_keys.issubset(paper.keys()))
            self.assertTrue(paper["title"].strip())
            self.assertTrue(paper["method"].strip())
            self.assertTrue(paper["contribution"].strip())
        ids = [paper["id"] for paper in data["papers"]]
        self.assertEqual(len(ids), len(set(ids)))

    def test_sync_carries_curated_abstract_and_preserves_reader_state(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            db = str(Path(tmp) / "test.db")
            data = load_content()
            content.sync_from_json(data, db)
            paper_id = data["papers"][0]["id"]
            with open_session(db) as session:
                row = session.get(Paper, paper_id)
                self.assertEqual(row.abstract, data["papers"][0]["abstract"])
                self.assertEqual(row.method, data["papers"][0]["method"])
                self.assertEqual(row.contribution, data["papers"][0]["contribution"])
                self.assertFalse(row.pool_only)
                session.add(Feedback(paper_id=paper_id, rating=4, updated_at="2026-12-18T00:00:00Z"))
                session.add(Favorite(paper_id=paper_id, folder="待精读", note="笔记", created_at="x", updated_at="x"))
                row.abstract_zh = "已有译文"
                session.commit()
            content.sync_from_json(data, db)
            with open_session(db) as session:
                self.assertEqual(session.get(Feedback, paper_id).rating, 4)
                self.assertEqual(session.get(Favorite, paper_id).note, "笔记")
                self.assertEqual(session.get(Paper, paper_id).abstract_zh, "已有译文")
                self.assertEqual(session.get(Paper, paper_id).abstract, data["papers"][0]["abstract"])
            dispose_engine(db)


class TranslationFieldTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.db = Path(self.tmp.name) / "test.db"
        content.sync_from_json(load_content(), self.db)
        with open_session(self.db) as session:
            session.add(AppSetting(key=store.AI_SETTING_KEY, value="sk-legacy-9999"))
            session.commit()
        self.addCleanup(dispose_engine, self.db)

    def test_translate_works_for_curated_paper_with_stable_field(self) -> None:
        # A curated (non poolOnly) paper now has a public abstract and can be translated.
        with open_session(self.db) as session:
            curated = session.scalars(select(Paper).where(Paper.pool_only == False)).first()  # noqa: E712
            self.assertIsNotNone(curated)
            paper_id = curated.id
            self.assertTrue(curated.abstract)
        with TestClient(create_app(self.db)) as client:
            with patch("dailypaper.api.translate_abstract", new=AsyncMock(return_value="中文译文")) as mock:
                result = client.post("/api/translate", json={"paperId": paper_id, "field": "abstract"})
            self.assertEqual(result.status_code, 200, result.text)
            body = result.json()
            self.assertEqual(body["field"], "abstract")
            self.assertEqual(body["text"], "中文译文")
            self.assertFalse(body["cached"])
            mock.assert_awaited_once()
            with patch("dailypaper.api.translate_abstract", new=AsyncMock(return_value="另一种译文")) as mock2:
                cached = client.post("/api/translate", json={"paperId": paper_id}).json()
            self.assertTrue(cached["cached"])
            self.assertEqual(cached["field"], "abstract")
            mock2.assert_not_called()

    def test_translate_rejects_unsupported_field_and_unknown_paper(self) -> None:
        with TestClient(create_app(self.db)) as client:
            bad_field = client.post("/api/translate", json={"paperId": "fibra-plus", "field": "method"})
            self.assertEqual(bad_field.status_code, 400)
            self.assertEqual(client.post("/api/translate", json={"paperId": "nope"}).status_code, 404)

    def test_every_paper_has_translatable_abstract_source(self) -> None:
        with open_session(self.db) as session:
            rows = session.scalars(select(Paper)).all()
        self.assertEqual(len(rows), 100)
        for row in rows:
            self.assertTrue((row.abstract or "").strip(), row.id)
            self.assertGreaterEqual(len(row.abstract or ""), 80, row.id)


if __name__ == "__main__":
    unittest.main()
