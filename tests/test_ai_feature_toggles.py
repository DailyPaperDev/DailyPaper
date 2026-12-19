"""Offline tests for configurable AI feature switches and backend gating."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path
from unittest.mock import AsyncMock, patch

from fastapi.testclient import TestClient
from sqlalchemy import select

from dailypaper import store
from dailypaper.api import create_app
from dailypaper.db import AppSetting, Paper, dispose_engine, open_session
from dailypaper.fulltext import FullTextResult
from tests.factories import seed_test_database

FULL_TEXT = "Full article methods and results. " * 20


class AiFeatureToggleTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.db = Path(self.tmp.name) / "test.db"
        seed_test_database(self.db)
        with open_session(self.db) as session:
            session.add(AppSetting(key=store.AI_SETTING_KEY, value="sk-legacy-9999"))
            session.commit()
        self.addCleanup(dispose_engine, self.db)
        self.app = create_app(self.db)
        self.client = TestClient(self.app)

    def tearDown(self) -> None:
        self.client.close()

    def _target_translation_id(self) -> str:
        page = self.client.get("/api/archive?scope=all&pageSize=100").json()
        return next(
            item["id"] for item in page["items"]
            if item.get("abstract") and not item.get("abstractZh")
        )

    def _pool_paper_id(self) -> str:
        with open_session(self.db) as session:
            row = session.scalars(
                select(Paper).where(Paper.pool_only.is_(True), Paper.method == "")
            ).first()
            self.assertIsNotNone(row)
            return row.id

    def test_defaults_persistence_validation_and_bootstrap_signature(self) -> None:
        expected = {"translation": True, "insights": True, "recommendation": True}
        self.assertEqual(store.get_ai_features(self.db), expected)
        body = self.client.get("/api/ai/features").json()
        self.assertTrue(body["ok"])
        self.assertEqual(body["features"], expected)
        bootstrap = self.client.get("/api/data").json()
        self.assertEqual(bootstrap["aiFeatures"], expected)
        signature = bootstrap["signature"]

        saved = self.client.post("/api/ai/features", json={"translation": False}).json()
        self.assertEqual(saved["features"], {
            "translation": False, "insights": True, "recommendation": True,
        })
        self.assertEqual(store.get_ai_features(self.db), {
            "translation": False, "insights": True, "recommendation": True,
        })
        fresh = self.client.get("/api/data").json()
        self.assertEqual(fresh["aiFeatures"]["translation"], False)
        self.assertNotEqual(fresh["signature"], signature)
        prefs = self.client.get("/api/preferences").json()
        self.assertEqual(prefs["aiFeatures"], saved["features"])

        # Partial update keeps other switches; persisted JSON survives a new store read.
        self.client.post("/api/ai/features", json={"insights": False})
        self.assertEqual(store.get_ai_features(self.db), {
            "translation": False, "insights": False, "recommendation": True,
        })
        # Empty update is a no-op; unexpected/typed-down payloads are rejected safely.
        noop = self.client.post("/api/ai/features", json={})
        self.assertEqual(noop.status_code, 200)
        self.assertFalse(noop.json()["features"]["translation"])
        invalid = self.client.post("/api/ai/features", json={"unknown": True})
        self.assertEqual(invalid.status_code, 422)
        with self.assertRaises(ValueError):
            store.set_ai_features({"translation": "yes"}, self.db)
        with self.assertRaises(ValueError):
            store.set_ai_features({"unknown": True}, self.db)

        # Corrupt stored JSON falls back to safe defaults instead of crashing.
        with open_session(self.db) as session:
            row = session.get(AppSetting, store.AI_FEATURES_KEY)
            row.value = "not-json"
            session.commit()
        self.assertEqual(store.get_ai_features(self.db), expected)

    def test_translation_toggle_hides_backend_work_and_preserves_cache(self) -> None:
        paper_id = self._target_translation_id()
        with patch(
            "dailypaper.api.translate_abstract", new=AsyncMock(return_value="中文译文")
        ) as mock:
            first = self.client.post("/api/translate", json={"paperId": paper_id})
        self.assertEqual(first.status_code, 200, first.text)
        self.assertEqual(first.json()["text"], "中文译文")
        mock.assert_awaited_once()

        off = self.client.post("/api/ai/features", json={"translation": False})
        self.assertEqual(off.status_code, 200)
        with patch(
            "dailypaper.api.translate_abstract", new=AsyncMock(return_value="不应调用")
        ) as blocked_mock:
            blocked = self.client.post("/api/translate", json={"paperId": paper_id})
        self.assertEqual(blocked.status_code, 400)
        self.assertIn("关闭", blocked.json()["error"])
        blocked_mock.assert_not_awaited()

        self.client.post("/api/ai/features", json={"translation": True})
        with patch(
            "dailypaper.api.translate_abstract", new=AsyncMock(return_value="不应调用")
        ) as cached_mock:
            cached = self.client.post("/api/translate", json={"paperId": paper_id})
        self.assertEqual(cached.status_code, 200, cached.text)
        self.assertTrue(cached.json()["cached"])
        self.assertEqual(cached.json()["text"], "中文译文")
        cached_mock.assert_not_awaited()

    def test_insights_toggle_blocks_generation_and_cached_content(self) -> None:
        paper_id = self._pool_paper_id()
        loaded = FullTextResult(text=FULL_TEXT, source="local_pdf")
        with (
            patch("dailypaper.fulltext.load_full_text", return_value=loaded),
            patch(
                "dailypaper.api.generate_insight",
                new=AsyncMock(return_value="方法解读：基于全文。"),
            ) as mock,
        ):
            first = self.client.post(
                "/api/interpret", json={"paperId": paper_id, "field": "method"}
            )
        self.assertEqual(first.status_code, 200, first.text)
        mock.assert_awaited_once()

        self.client.post("/api/ai/features", json={"insights": False})
        with (
            patch("dailypaper.fulltext.load_full_text") as loader,
            patch("dailypaper.api.generate_insight", new=AsyncMock()) as blocked_mock,
        ):
            blocked = self.client.post(
                "/api/interpret", json={"paperId": paper_id, "field": "method"}
            )
        self.assertEqual(blocked.status_code, 400)
        self.assertIn("关闭", blocked.json()["error"])
        loader.assert_not_called()
        blocked_mock.assert_not_awaited()

        self.client.post("/api/ai/features", json={"insights": True})
        with (
            patch("dailypaper.fulltext.load_full_text") as cached_loader,
            patch("dailypaper.api.generate_insight", new=AsyncMock()) as cached_mock,
        ):
            cached = self.client.post(
                "/api/interpret", json={"paperId": paper_id, "field": "method"}
            )
        self.assertEqual(cached.status_code, 200, cached.text)
        self.assertTrue(cached.json()["cached"])
        cached_loader.assert_not_called()
        cached_mock.assert_not_awaited()

    def test_recommendation_toggle_blocks_ai_save_and_uses_local_matching(self) -> None:
        store.set_recommendation_profile(["localterm"], "", True, self.db)
        store.set_recommendation_profile_ai(["aiunique"], "AI 摘要", "model", self.db)

        before = self.client.get("/api/archive?scope=all&pageSize=100").json()
        self.assertTrue(before["recommendation"]["signals"]["ai"])
        self.assertIn("aiunique", self.client.get("/api/collection-hints").json()["aiKeywords"])

        off = self.client.post("/api/ai/features", json={"recommendation": False})
        self.assertEqual(off.status_code, 200)
        after = self.client.get("/api/archive?scope=all&pageSize=100").json()
        self.assertFalse(after["recommendation"]["signals"]["ai"])
        self.assertEqual(after["recommendation"]["signals"]["intent"], True)
        # Stored profile remains visible for editing, but scoring ignores AI expansion.
        prefs = self.client.get("/api/preferences").json()
        self.assertTrue(prefs["recommendationProfile"]["aiEnabled"])
        self.assertFalse(prefs["aiFeatures"]["recommendation"])
        self.assertEqual(self.client.get("/api/collection-hints").json()["aiKeywords"], [])

        with patch(
            "dailypaper.api.analyze_recommendation_profile", new=AsyncMock()
        ) as analyze_mock:
            blocked = self.client.post("/api/recommendation/profile", json={
                "keywords": ["localterm"], "description": "", "aiEnabled": True,
            })
        self.assertEqual(blocked.status_code, 400)
        self.assertIn("关闭", blocked.json()["error"])
        analyze_mock.assert_not_awaited()

        local = self.client.post("/api/recommendation/profile", json={
            "keywords": ["localterm"], "description": "", "aiEnabled": False,
        })
        self.assertEqual(local.status_code, 200, local.text)
        self.assertFalse(local.json()["profile"]["aiEnabled"])
        self.assertEqual(local.json()["profile"]["aiKeywords"], [])

        # Re-enabling AI still works with a disabled provider gate only at the AI save call.
        self.client.post("/api/ai/features", json={"recommendation": True})
        self.assertTrue(self.client.get("/api/data").json()["aiFeatures"]["recommendation"])


if __name__ == "__main__":
    unittest.main()
