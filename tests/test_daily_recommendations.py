from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from fastapi.testclient import TestClient

from dailypaper import store
from dailypaper.api import create_app
from dailypaper.db import Base, dispose_engine, init_db
from tests.factories import seed_test_database


class DailyRecommendationTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.db = Path(self.tmp.name) / "test.db"
        seed_test_database(self.db)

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
        self.assertTrue(first["created"])
        self.assertEqual(first["date"], "2026-12-18")
        self.assertEqual(len(first["recommendedIds"]), 6)
        self.assertFalse(first["completed"])
        day = next(item for item in store.get_state(self.db)["dailyRecommendations"] if item["date"] == "2026-12-18")
        self.assertEqual(day["recommendedIds"], first["recommendedIds"])
        self.assertFalse(day["completed"])

        for paper_id in day["recommendedIds"][:-1]:
            saved = store.set_feedback(paper_id, 4, self.db)
            self.assertEqual(saved, {"paperId": paper_id, "rating": 4})
        state = store.get_state(self.db)
        day = next(item for item in state["dailyRecommendations"] if item["date"] == "2026-12-18")
        self.assertFalse(day["completed"])

        last_id = day["recommendedIds"][-1]
        self.assertEqual(store.set_feedback(last_id, 1, self.db), {"paperId": last_id, "rating": 1})
        state = store.get_state(self.db)
        day = next(item for item in state["dailyRecommendations"] if item["date"] == "2026-12-18")
        self.assertTrue(day["completed"])
        self.assertEqual(state["feedback"]["ratings"][last_id], 1)

        again = store.ensure_daily_recommendation("2026-12-18", db_path=self.db)
        self.assertFalse(again["created"])
        self.assertTrue(again["completed"])
        self.assertEqual(again["recommendedIds"], day["recommendedIds"])

    def test_api_daily_endpoint_and_smoke(self) -> None:
        app = create_app(self.db)
        client = TestClient(app)
        health = client.get("/api/health")
        self.assertEqual(health.status_code, 200)
        self.assertTrue(health.json()["ok"])
        data = client.get("/api/recommendations").json()
        self.assertEqual(len(data["records"]), 3)
        response = client.post("/api/daily-recommendations/ensure", json={"date": "2026-12-17"})
        self.assertEqual(response.status_code, 200)
        self.assertTrue(response.json()["created"])
        self.assertEqual(len(response.json()["recommendedIds"]), 20)
        self.assertNotIn("papers", response.json())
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
        init_db(self.db)
        after = store.get_state(self.db)
        self.assertEqual(after["feedback"]["ratings"], before["feedback"]["ratings"])
        self.assertEqual(after["favorites"], before["favorites"])
        self.assertEqual(after["dailyRecommendations"], before["dailyRecommendations"])


if __name__ == "__main__":
    unittest.main()
