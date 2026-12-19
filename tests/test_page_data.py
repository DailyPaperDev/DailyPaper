from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from fastapi.testclient import TestClient

from dailypaper import store
from dailypaper.api import create_app
from dailypaper.db import Paper, dispose_engine, open_session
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

    def test_pool_page_is_complete_paginated_filtered_and_sorted(self) -> None:
        response = self.client.get("/api/pool")
        self.assertEqual(response.status_code, 200, response.text)
        body = response.json()
        self.assertEqual(body["baseTotal"], 100)
        self.assertEqual(body["eligibleTotal"], 100)
        self.assertEqual(body["poolTotal"], 100)
        self.assertEqual(body["total"], 100)
        self.assertEqual(body["totalPages"], 10)
        self.assertEqual(len(body["items"]), 10)
        self.assertEqual(body["scope"], "all")
        self.assertIsNone(body["date"])
        self.assertEqual(body["sort"], "published")
        self.assertEqual(body["dateOptions"][0]["value"], "")
        self.assertEqual(body["dateOptions"][0]["count"], 100)
        self.assertTrue(body["dateOptions"][1]["label"].startswith("2026-12-18"))
        self.assertTrue(set(body["ratings"]).issubset({item["id"] for item in body["items"]}))
        self.assertTrue(body["ratingsLabels"])
        self.assertNotIn("papers", body)

        # Full pool includes both regular and poolOnly papers.
        everything = self.client.get("/api/pool", params={"page": 1, "pageSize": 100}).json()
        ids = {item["id"] for item in everything["items"]}
        self.assertEqual(len(ids), 100)
        self.assertIn(self.ids[37], ids)
        self.assertTrue(any(item.get("poolOnly") for item in everything["items"]))
        self.assertTrue(any(not item.get("poolOnly") for item in everything["items"]))

        # Page 2 is disjoint and keeps the same server-side order.
        first_page = self.client.get("/api/pool", params={"page": 1, "pageSize": 2}).json()
        page2 = self.client.get("/api/pool", params={"page": 2, "pageSize": 2}).json()
        self.assertEqual(page2["page"], 2)
        self.assertEqual(len(page2["items"]), 2)
        self.assertTrue({item["id"] for item in page2["items"]}.isdisjoint({item["id"] for item in first_page["items"]}))

        # Day filter includes poolOnly papers collected that day.
        day = self.client.get("/api/pool", params={"date": "2026-12-17", "pageSize": 100}).json()
        self.assertEqual(day["date"], "2026-12-17")
        self.assertEqual(day["scope"], "day")
        self.assertEqual(day["baseTotal"], 81)
        self.assertEqual(day["total"], 81)
        self.assertEqual(day["poolTotal"], 100)
        self.assertIn(self.ids[37], {item["id"] for item in day["items"]})
        self.assertIn("2026-12-17", day["runLine"])

        day18 = self.client.get("/api/pool", params={"date": "2026-12-18", "pageSize": 10}).json()
        self.assertEqual(day18["baseTotal"], 6)
        self.assertEqual(day18["total"], 6)
        self.assertEqual(len(day18["items"]), 6)

        # Journal filter and per-day journal option counts.
        by_journal = self.client.get("/api/pool", params={"journal": "Nature Methods", "pageSize": 100}).json()
        self.assertEqual(by_journal["baseTotal"], 100)
        self.assertEqual(by_journal["total"], 50)
        self.assertTrue(all(item["journal"] == "Nature Methods" for item in by_journal["items"]))
        option_map = {option["value"]: option["label"] for option in by_journal["journalOptions"]}
        self.assertIn("全部期刊（100）", option_map["all"])
        self.assertIn("Nature Methods（50）", option_map["Nature Methods"])
        day_journals = {
            option["value"]: option["label"]
            for option in day18["journalOptions"]
        }
        self.assertIn("全部期刊（6）", day_journals["all"])
        self.assertIn("Nature Methods（3）", day_journals["Nature Methods"])

        # Search tokens match title text; quoted multi-word tokens work.
        searched = self.client.get("/api/pool", params={"q": '"Paper 1"', "pageSize": 100}).json()
        self.assertEqual(searched["tokens"], ["Paper 1"])
        self.assertTrue(searched["items"])
        self.assertTrue(all("paper 1" in item["shortTitle"].lower() for item in searched["items"]))
        self.assertEqual(searched["baseTotal"], 100)

        # Published-date sorting (desc and asc, missing dates last, stable ties).
        with open_session(self.db) as session:
            pick = [self.ids[2], self.ids[5], self.ids[40], self.ids[41]]
            for paper_id, published in zip(pick, ("2026-01-01", "2026-12-31", "2026-06-15", "")):
                row = session.get(Paper, paper_id)
                self.assertIsNotNone(row)
                row.published = published
            session.commit()
        published_desc = self.client.get("/api/pool", params={"sort": "published", "pageSize": 100}).json()
        ordered_ids = [item["id"] for item in published_desc["items"]]
        self.assertEqual(ordered_ids[0], self.ids[5])
        self.assertEqual(ordered_ids[-3:], [self.ids[40], self.ids[2], self.ids[41]])
        published_values = [item["published"] or "" for item in published_desc["items"]]
        self.assertEqual(published_values, sorted(published_values, reverse=True))
        published_page2 = self.client.get("/api/pool", params={
            "sort": "published", "page": 2, "pageSize": 2,
        }).json()
        self.assertEqual(
            [item["id"] for item in published_page2["items"]],
            ordered_ids[2:4],
        )

        published_asc = self.client.get("/api/pool", params={"sort": "published_asc", "pageSize": 100}).json()
        asc_ids = [item["id"] for item in published_asc["items"]]
        self.assertEqual(asc_ids[0], self.ids[2])
        self.assertEqual(asc_ids[1], self.ids[40])
        self.assertEqual(asc_ids[-2], self.ids[5])
        self.assertEqual(asc_ids[-1], self.ids[41])
        asc_values = [item["published"] or "" for item in published_asc["items"][:-1]]
        self.assertEqual(asc_values, sorted(asc_values))

        # Collection-time sort puts the newest collection day first, including poolOnly.
        collected = self.client.get("/api/pool", params={"sort": "collected", "pageSize": 100}).json()
        self.assertEqual(collected["items"][0]["collectedDate"], "2026-12-18")
        self.assertEqual(collected["items"][-1]["collectedDate"], "2026-12-16")

        # Interest sort still works and includes 1-star papers.
        target = self.ids[3]
        self.client.post("/api/feedback", json={"paperId": target, "rating": 5})
        interested = self.client.get("/api/pool", params={
            "date": "2026-12-18", "sort": "interest", "pageSize": 10,
        }).json()
        self.assertEqual(interested["items"][0]["id"], target)
        self.assertEqual(interested["ratings"], {target: 5})

        # 1-star ("不感兴趣") papers remain visible in the complete pool.
        hidden_id = self.ids[2]
        self.client.post("/api/feedback", json={"paperId": hidden_id, "rating": 1})
        hidden = self.client.get("/api/pool", params={
            "date": "2026-12-18", "pageSize": 10,
        }).json()
        self.assertEqual(hidden["baseTotal"], 6)
        self.assertEqual(hidden["eligibleTotal"], 6)
        self.assertEqual(hidden["total"], 6)
        self.assertEqual(hidden["hiddenScope"], 1)
        self.assertIn(hidden_id, {item["id"] for item in hidden["items"]})
        self.assertEqual(hidden["ratings"].get(hidden_id), 1)
        # Legacy /api/archive is the same complete pool (never hides 1-star papers).
        legacy = self.client.get("/api/archive", params={
            "scope": "day", "date": "2026-12-18", "pageSize": 10,
        }).json()
        self.assertEqual(legacy["total"], 6)
        self.assertEqual(legacy["eligibleTotal"], 6)
        self.assertIn(hidden_id, {item["id"] for item in legacy["items"]})
        legacy_all = self.client.get("/api/archive", params={"scope": "all", "pageSize": 100}).json()
        self.assertEqual(legacy_all["total"], 100)
        legacy_latest = self.client.get("/api/archive", params={"pageSize": 10}).json()
        self.assertEqual(legacy_latest["date"], "2026-12-18")
        self.assertEqual(legacy_latest["baseTotal"], 6)

    def test_pool_and_archive_reject_invalid_pagination(self) -> None:
        for path in ("/api/pool", "/api/archive", "/api/recommendations", "/api/favorites/page"):
            self.assertEqual(self.client.get(path, params={"page": 0}).status_code, 400)
            self.assertEqual(self.client.get(path, params={"pageSize": 0}).status_code, 400)
            self.assertEqual(self.client.get(path, params={"pageSize": 101}).status_code, 400)
        self.assertEqual(self.client.get("/api/pool", params={"date": "bad-date"}).status_code, 400)
        self.assertEqual(self.client.get("/api/archive", params={"date": "bad-date"}).status_code, 400)

    def test_pool_candidates_feed_daily_recommendations(self) -> None:
        pool_only_id = self.ids[0]
        hidden_id = self.ids[1]
        with open_session(self.db) as session:
            row = session.get(Paper, pool_only_id)
            self.assertIsNotNone(row)
            row.pool_only = True
            row.pool_added_at = "2026-12-18T00:00:00Z"
            row.method = ""
            row.contribution = ""
            session.commit()

        feedback = self.client.post("/api/feedback", json={"paperId": hidden_id, "rating": 1})
        self.assertEqual(feedback.status_code, 200)

        pool_day = self.client.get("/api/pool", params={"date": "2026-12-18", "pageSize": 100}).json()
        pool_ids = {item["id"] for item in pool_day["items"]}
        self.assertEqual(pool_day["baseTotal"], 6)
        self.assertIn(pool_only_id, pool_ids)
        self.assertIn(hidden_id, pool_ids)
        self.assertIn(self.ids[0], pool_ids)

        pending = self.client.get("/api/recommendations", params={"date": "2026-12-18"}).json()
        record_pool_ids = set(pending["record"]["poolIds"])
        self.assertEqual(record_pool_ids, pool_ids)
        self.assertEqual(pending["record"]["poolCount"], 6)

        ensured = self.client.post("/api/daily-recommendations/ensure", json={"date": "2026-12-18"})
        self.assertEqual(ensured.status_code, 200, ensured.text)
        recommended_ids = ensured.json()["recommendedIds"]
        self.assertEqual(set(recommended_ids), pool_ids)
        self.assertIn(pool_only_id, recommended_ids)
        self.assertIn(hidden_id, recommended_ids)
        self.assertTrue(set(recommended_ids).issubset(record_pool_ids))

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
