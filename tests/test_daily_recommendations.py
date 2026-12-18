from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path

from fastapi.testclient import TestClient

from dailypaper import content, store
from dailypaper.api import create_app
from dailypaper.config import CONTENT_PATH
from dailypaper.db import Base, dispose_engine


class DailyRecommendationTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.db = Path(self.tmp.name) / "test.db"
        self.data = json.loads(CONTENT_PATH.read_text(encoding="utf-8"))
        content.sync_from_json(self.data, self.db)

    def tearDown(self) -> None:
        dispose_engine(self.db)
        self.tmp.cleanup()

    def test_collection_days_and_daily_pool_partition(self) -> None:
        state = store.get_state(self.db)
        days = [(item["date"], item["poolCount"]) for item in state["dailyRecommendations"]]
        self.assertEqual(days, [("2026-12-18", 6), ("2026-12-17", 81), ("2026-12-16", 13)])
        self.assertTrue(all(item["recommendedIds"] is None for item in state["dailyRecommendations"]))
        self.assertEqual(len(state["papers"]), 100)
        self.assertEqual(len(state["feedback"]["ratings"]), 0)
        self.assertNotIn("recommendation_batches", Base.metadata.tables)

    def test_daily_recommendation_completion_and_idempotency(self) -> None:
        first = store.ensure_daily_recommendation("2026-12-18", db_path=self.db)
        day = next(item for item in first["dailyRecommendations"] if item["date"] == "2026-12-18")
        self.assertTrue(first["created"])
        self.assertEqual(len(day["recommendedIds"]), 6)
        self.assertFalse(day["completed"])

        for paper_id in day["recommendedIds"][:-1]:
            state = store.set_feedback(paper_id, 4, self.db)
        day = next(item for item in state["dailyRecommendations"] if item["date"] == "2026-12-18")
        self.assertFalse(day["completed"])

        store.set_feedback(day["recommendedIds"][-1], 1, self.db)
        state = store.get_state(self.db)
        day = next(item for item in state["dailyRecommendations"] if item["date"] == "2026-12-18")
        self.assertTrue(day["completed"])
        self.assertEqual(state["feedback"]["ratings"][day["recommendedIds"][-1]], 1)

        again = store.ensure_daily_recommendation("2026-12-18", db_path=self.db)
        self.assertFalse(again["created"])
        self.assertEqual(again["recommendedIds"], day["recommendedIds"])

    def test_api_daily_endpoint_and_smoke(self) -> None:
        app = create_app(self.db)
        client = TestClient(app)
        health = client.get("/api/health")
        self.assertEqual(health.status_code, 200)
        self.assertTrue(health.json()["ok"])
        data = client.get("/api/data").json()
        self.assertEqual(len(data["dailyRecommendations"]), 3)
        response = client.post("/api/daily-recommendations/ensure", json={"date": "2026-12-17"})
        self.assertEqual(response.status_code, 200)
        self.assertTrue(response.json()["created"])
        self.assertEqual(len(response.json()["recommendedIds"]), 20)
        bad = client.post("/api/daily-recommendations/ensure", json={"date": "not-a-date"})
        self.assertEqual(bad.status_code, 400)
        # Backend is API-only; the Vue app is a separate Vite project.
        self.assertEqual(client.get("/").status_code, 404)
        cors = client.get("/api/health", headers={"Origin": "http://127.0.0.1:5173"})
        self.assertEqual(cors.headers.get("access-control-allow-origin"), "http://127.0.0.1:5173")

    def test_resync_preserves_reader_state(self) -> None:
        store.set_feedback("echosv", 4, self.db)
        store.set_favorite("echosv", True, self.db)
        store.set_favorite_note("echosv", "test note", self.db)
        store.ensure_daily_recommendation("2026-12-18", db_path=self.db)
        before = store.get_state(self.db)
        content.sync_from_json(self.data, self.db)
        after = store.get_state(self.db)
        self.assertEqual(after["feedback"]["ratings"], before["feedback"]["ratings"])
        self.assertEqual(after["favorites"], before["favorites"])
        self.assertEqual(after["dailyRecommendations"], before["dailyRecommendations"])


if __name__ == "__main__":
    unittest.main()
