from __future__ import annotations

import os
import stat
import tempfile
import unittest
from pathlib import Path

from fastapi.testclient import TestClient

from dailypaper.api import create_app
from dailypaper.db import dispose_engine


class EmptyInstallTests(unittest.TestCase):
    def test_api_starts_with_fresh_schema_and_stable_empty_state(self) -> None:
        with tempfile.TemporaryDirectory() as temp_name:
            database = Path(temp_name) / "new-data" / "radar.db"
            app = create_app(database)
            try:
                with TestClient(app) as client:
                    health = client.get("/api/health")
                    data = client.get("/api/data")
                    collection = client.get("/api/collect/status")
                    providers = client.get("/api/ai/providers")
                    empty_recommendation = client.post(
                        "/api/daily-recommendations/ensure",
                        json={"date": "2026-12-18"},
                    )

                self.assertEqual(health.status_code, 200)
                self.assertTrue(health.json()["ok"])
                self.assertEqual(data.status_code, 200)
                payload = data.json()
                self.assertEqual(payload["meta"]["title"], "DailyPaper")
                self.assertNotIn("papers", payload)
                self.assertNotIn("recommendation", payload)
                self.assertEqual(payload["runs"], [])
                self.assertEqual(payload["summary"]["paperCount"], 0)
                self.assertEqual(payload["db"]["papers"], 0)
                self.assertEqual(collection.status_code, 200)
                self.assertFalse(collection.json()["hasPapers"])
                self.assertEqual(collection.json()["paperCount"], 0)
                self.assertEqual(len(providers.json()["providers"]), 1)
                self.assertTrue(providers.json()["providers"][0]["isDefault"])
                self.assertEqual(empty_recommendation.status_code, 400)
                if os.name == "posix":
                    # db.py only applies the POSIX 0600 mode; Windows protects
                    # local data through inherited ACLs instead.
                    self.assertEqual(stat.S_IMODE(database.stat().st_mode), 0o600)
            finally:
                dispose_engine(database)


if __name__ == "__main__":
    unittest.main()
