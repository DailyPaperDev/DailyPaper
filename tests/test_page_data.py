from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from fastapi.testclient import TestClient

from dailypaper import store
from dailypaper.api import create_app
from dailypaper.db import dispose_engine
from tests.factories import seed_test_database


class PageDataApiTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.db = Path(self.tmp.name) / "test.db"
        self.ids = seed_test_database(self.db)
        self.app = create_app(self.db)
        self.client = TestClient(self.app)

    def tearDown(self) -> None:
        dispose_engine(self.db)
        self.tmp.cleanup()

    def test_bootstrap_is_lightweight_and_signature_tracks_mutations(self) -> None:
        response = self.client.get("/api/data")
        self.assertEqual(response.status_code, 200)
        payload = response.json()
        self.assertEqual(payload["summary"]["paperCount"], 100)
        self.assertEqual(payload["summary"]["dailyCount"], 37)
        self.assertEqual(payload["summary"]["poolOnlyCount"], 63)
        self.assertEqual(payload["summary"]["favoriteCount"], 0)
        self.assertEqual(payload["summary"]["ratingCount"], 0)
        self.assertEqual(len(payload["runs"]), 3)
        for forbidden in ("papers", "recommendation", "feedback", "dailyRecommendations", "favorites", "localPdfs"):
            self.assertNotIn(forbidden, payload)
        self.assertLess(len(response.content), 25000)
        signature = payload["signature"]
        self.assertTrue(signature)
        self.assertEqual(self.client.get("/api/data").json()["signature"], signature)

        rated = self.client.post("/api/feedback", json={"paperId": self.ids[0], "rating": 4})
        self.assertEqual(rated.status_code, 200)
        rated_body = rated.json()
        self.assertEqual(rated_body, {"ok": True, "paperId": self.ids[0], "rating": 4})
        fresh = self.client.get("/api/data").json()
        self.assertNotEqual(fresh["signature"], signature)
        self.assertEqual(fresh["summary"]["ratingCount"], 1)

    def test_archive_page_pagination_hidden_filter_query_and_sorts(self) -> None:
        response = self.client.get("/api/archive", params={
            "scope": "day", "date": "2026-12-18", "page": 1, "pageSize": 2,
        })
        self.assertEqual(response.status_code, 200, response.text)
        body = response.json()
        self.assertEqual(body["baseTotal"], 6)
        self.assertEqual(body["eligibleTotal"], 6)
        self.assertEqual(body["total"], 6)
        self.assertEqual(body["totalPages"], 3)
        self.assertEqual(len(body["items"]), 2)
        self.assertNotIn("papers", body)
        self.assertIn("ratingsLabels", body)
        self.assertTrue(set(body["ratings"]).issubset({item["id"] for item in body["items"]}))
        self.assertTrue(body["journalOptions"])
        self.assertIn("2026-12-18", body["runLine"])
        ids_page1 = [item["id"] for item in body["items"]]
        page2 = self.client.get("/api/archive", params={
            "scope": "day", "date": "2026-12-18", "page": 2, "pageSize": 2,
        }).json()
        self.assertEqual(page2["page"], 2)
        self.assertEqual(len(page2["items"]), 2)
        self.assertTrue(set(ids_page1).isdisjoint({item["id"] for item in page2["items"]}))

        # Journal filter and journal option counts.
        by_journal = self.client.get("/api/archive", params={
            "scope": "all", "journal": "Nature Methods", "pageSize": 100,
        }).json()
        self.assertTrue(by_journal["items"])
        self.assertTrue(all(item["journal"] == "Nature Methods" for item in by_journal["items"]))
        self.assertEqual(by_journal["total"], by_journal["eligibleTotal"] // 2)
        option_values = [option["value"] for option in by_journal["journalOptions"]]
        self.assertIn("Nature Methods", option_values)

        # Search tokens match title text; quoted multi-word tokens work.
        searched = self.client.get("/api/archive", params={
            "scope": "all", "q": '"Paper 1"', "pageSize": 100,
        }).json()
        self.assertEqual(searched["tokens"], ["Paper 1"])
        self.assertTrue(searched["items"])
        self.assertTrue(all("paper 1" in item["shortTitle"].lower() for item in searched["items"]))

        # Sorting options return distinct deterministic orderings on the same page size.
        interest = self.client.get("/api/archive", params={
            "scope": "all", "sort": "interest", "pageSize": 100,
        }).json()
        curated = self.client.get("/api/archive", params={
            "scope": "all", "sort": "curated", "pageSize": 100,
        }).json()
        self.assertEqual([item["id"] for item in curated["items"]], self.ids[:37])
        self.assertEqual(interest["total"], 37)
        # Rate a later paper highly so interest sort places it before lower-rated tier 3.5 papers.
        target = curated["items"][5]["id"]
        self.client.post("/api/feedback", json={"paperId": target, "rating": 5})
        rated_interest = self.client.get("/api/archive", params={
            "scope": "all", "sort": "interest", "pageSize": 100,
        }).json()
        self.assertEqual(rated_interest["items"][0]["id"], target)
        self.assertEqual(rated_interest["ratings"], {target: 5})

        # Hidden (1-star) papers are excluded unless showHidden is requested.
        self.client.post("/api/feedback", json={"paperId": self.ids[2], "rating": 1})
        hidden_off = self.client.get("/api/archive", params={
            "scope": "day", "date": "2026-12-18", "pageSize": 10,
        }).json()
        hidden_on = self.client.get("/api/archive", params={
            "scope": "day", "date": "2026-12-18", "pageSize": 10, "showHidden": "true",
        }).json()
        self.assertEqual(hidden_off["hiddenScope"], 1)
        self.assertEqual(hidden_off["eligibleTotal"], 5)
        self.assertEqual(hidden_on["eligibleTotal"], 6)
        self.assertEqual(hidden_on["hiddenScope"], 1)
        self.assertEqual(hidden_on["ratings"].get(self.ids[2]), 1)
        self.assertNotIn(self.ids[2], hidden_off["ratings"])

    def test_archive_and_favorites_reject_invalid_pagination(self) -> None:
        for path in ("/api/archive", "/api/recommendations", "/api/favorites/page"):
            self.assertEqual(self.client.get(path, params={"page": 0}).status_code, 400)
            self.assertEqual(self.client.get(path, params={"pageSize": 0}).status_code, 400)
            self.assertEqual(self.client.get(path, params={"pageSize": 101}).status_code, 400)
        self.assertEqual(self.client.get("/api/archive", params={"date": "bad-date"}).status_code, 400)

    def test_daily_recommendation_flow_and_pagination(self) -> None:
        pending = self.client.get("/api/recommendations", params={"date": "2026-12-18"}).json()
        self.assertIsNone(pending["record"]["recommendedIds"])
        self.assertEqual(pending["emptyKind"], "pending")
        self.assertEqual(pending["meta"], "当日收集 6 篇")

        ensured = self.client.post("/api/daily-recommendations/ensure", json={"date": "2026-12-18"})
        self.assertEqual(ensured.status_code, 200, ensured.text)
        ensured_body = ensured.json()
        self.assertTrue(ensured_body["created"])
        self.assertEqual(len(ensured_body["recommendedIds"]), 6)
        self.assertFalse(ensured_body["completed"])
        self.assertNotIn("papers", ensured_body)

        page = self.client.get("/api/recommendations", params={
            "date": "2026-12-18", "page": 1, "pageSize": 2,
        }).json()
        self.assertFalse(page["complete"])
        self.assertEqual(page["total"], 6)
        self.assertEqual(page["totalPages"], 3)
        page_items = [item for section in page["sections"] for item in section["items"]]
        self.assertEqual(len(page_items), 2)
        self.assertEqual([item["id"] for item in page_items], ensured_body["recommendedIds"][:2])
        self.assertEqual(page["sections"][0]["key"], "incomplete")
        self.assertEqual(page["hiddenRecommended"], 0)
        self.assertNotIn("papers", page)

        # Completing every recommended rating flips the page into frozen groups.
        for paper_id in ensured_body["recommendedIds"]:
            self.client.post("/api/feedback", json={"paperId": paper_id, "rating": 4})
        completed = self.client.get("/api/recommendations", params={
            "date": "2026-12-18", "page": 1, "pageSize": 4,
        }).json()
        self.assertTrue(completed["complete"])
        self.assertEqual(completed["sections"][0]["key"], "today")
        self.assertEqual(completed["todayVisible"], 6)
        self.assertEqual(completed["othersVisible"], 94)
        self.assertEqual(completed["total"], 100)
        self.assertEqual(completed["totalPages"], 25)
        self.assertEqual(completed["sections"][0]["items"][0]["id"], ensured_body["recommendedIds"][0])

        # Rebuild on a completed snapshot keeps the snapshot frozen and slim.
        frozen = self.client.post("/api/daily-recommendations/rebuild", json={"date": "2026-12-18"}).json()
        self.assertFalse(frozen["rebuilt"])
        self.assertEqual(frozen["recommendedIds"], ensured_body["recommendedIds"])
        self.assertNotIn("papers", frozen)

    def test_favorites_page_preferences_and_slim_mutations(self) -> None:
        first = self.client.post("/api/favorites", json={"paperId": self.ids[0], "favorite": True})
        self.assertEqual(first.status_code, 200)
        body = first.json()
        self.assertEqual(body["paperId"], self.ids[0])
        self.assertTrue(body["favorite"])
        self.assertEqual(body["favoriteRecord"]["paperId"], self.ids[0])
        self.assertNotIn("favorites", body)
        self.assertNotIn("papers", body)

        self.client.post("/api/favorites", json={"paperId": self.ids[1], "favorite": True})
        noted = self.client.post("/api/favorites/note", json={
            "paperId": self.ids[0], "note": "重点精读",
        }).json()
        self.assertEqual(noted["favoriteRecord"]["note"], "重点精读")
        self.assertNotIn("papers", noted)

        page1 = self.client.get("/api/favorites/page", params={"page": 1, "pageSize": 1}).json()
        self.assertEqual(page1["totalFavorites"], 2)
        self.assertEqual(page1["total"], 2)
        self.assertEqual(page1["totalPages"], 2)
        self.assertEqual(len(page1["favorites"]), 1)
        self.assertEqual(page1["favorites"][0]["paperId"], page1["items"][0]["id"])
        self.assertTrue(set(page1["ratings"]).issubset({page1["items"][0]["id"]}))
        self.assertFalse(page1["hiddenCount"])

        self.client.post("/api/feedback", json={"paperId": page1["items"][0]["id"], "rating": 1})
        hidden = self.client.get("/api/favorites/page", params={"page": 1, "pageSize": 1}).json()
        shown = self.client.get("/api/favorites/page", params={
            "page": 1, "pageSize": 1, "showHidden": "true",
        }).json()
        self.assertEqual(hidden["total"], 1)
        self.assertEqual(hidden["totalFavorites"], 2)
        self.assertEqual(hidden["hiddenCount"], 1)
        self.assertEqual(shown["total"], 2)

        # Preferences payload is compact and omits papers/scores.
        prefs_response = self.client.get("/api/preferences")
        self.assertEqual(prefs_response.status_code, 200)
        prefs = prefs_response.json()
        self.assertNotIn("papers", prefs)
        self.assertNotIn("scores", prefs["recommendation"])
        self.assertEqual(prefs["recommendation"]["stats"]["rated"], 1)
        self.assertEqual(prefs["hiddenCount"], 1)
        self.assertEqual(prefs["aiConfigured"], False)
        self.assertIn("archives", prefs)
        self.assertLess(len(prefs_response.content), 10000)

        # Export endpoint returns only Markdown built on the server.
        exported = self.client.get("/api/favorites/export")
        self.assertEqual(exported.status_code, 200)
        self.assertIn("# 论文收藏夹", exported.text)
        self.assertIn("重点精读", exported.text)
        self.assertIn("Synthetic research paper 0", exported.text)

    def test_feedback_archive_endpoints_return_slim_payloads(self) -> None:
        self.client.post("/api/feedback", json={"paperId": self.ids[0], "rating": 5})
        self.client.post("/api/feedback", json={"paperId": self.ids[1], "rating": 2})
        archived = self.client.post("/api/feedback/archives", json={"label": "阶段一"}).json()
        self.assertNotIn("papers", archived)
        archive = archived["archive"]
        self.assertEqual(archive["count"], 2)
        prefs = self.client.get("/api/preferences").json()
        self.assertEqual(len(prefs["archives"]), 1)
        restored = self.client.post(f"/api/feedback/archives/{archive['id']}/restore").json()
        self.assertNotIn("papers", restored)
        self.assertEqual(restored["restoredArchive"]["ratings"], {self.ids[0]: 5, self.ids[1]: 2})
        self.assertIsNone(restored["archivedCurrent"])


if __name__ == "__main__":
    unittest.main()
