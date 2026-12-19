from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import AsyncMock, patch

from fastapi.testclient import TestClient
from sqlalchemy import select

from dailypaper import store
from dailypaper.ai import TranslationError, _parse_recommendation_json
from dailypaper.api import create_app
from dailypaper.db import Paper, dispose_engine, open_session
from dailypaper.recommend import RecommendationModel
from tests.factories import seed_test_database


def _model_papers() -> list[dict]:
    return [
        {
            "id": "a", "title": "Long-read genome assembly with nanopore sequencing",
            "shortTitle": "Long-read assembly", "journal": "Nature Methods",
            "tags": ["genome assembly", "long-read sequencing"],
            "method": "nanopore assembly", "contribution": "assembles genomes",
            "abstract": "long read sequencing genome assembly", "published": "2026-12-01",
        },
        {
            "id": "b", "title": "Single-cell RNA clustering benchmark",
            "shortTitle": "Single-cell clustering", "journal": "Cell",
            "tags": ["single-cell", "clustering"], "method": "benchmark clustering",
            "contribution": "rna clustering", "abstract": "single cell rna clustering benchmark",
            "published": "2026-01-01",
        },
        {
            "id": "c", "title": "Genome assembly quality evaluation",
            "shortTitle": "Assembly QC", "journal": "Genome Research",
            "tags": ["genome assembly", "quality"], "method": "evaluation",
            "contribution": "assembly quality", "abstract": "genome assembly quality metrics",
            "published": "2025-06-01",
        },
        {
            "id": "d", "title": "Spatial transcriptomics atlas",
            "shortTitle": "Spatial atlas", "journal": "Nature",
            "tags": ["spatial transcriptomics"], "method": "atlas",
            "contribution": "spatial map", "abstract": "spatial transcriptomics atlas",
            "published": "2026-11-01",
        },
    ]


class RecommendationModelV2Tests(unittest.TestCase):
    def setUp(self) -> None:
        self.model = RecommendationModel(_model_papers())

    def test_multi_signal_scores_have_dimensions_and_plain_reasons(self) -> None:
        result = self.model.recommend({"a": 5})
        self.assertTrue(result["hasSignal"])
        score = result["scores"]["c"]
        self.assertEqual(score["tone"], "positive")
        self.assertGreater(score["score"], 0)
        keys = {dim["key"] for dim in score["dimensions"]}
        self.assertTrue({"topic", "journal", "freshness", "explore"} <= keys)
        self.assertTrue(score["reasons"])
        self.assertIn("方向相近", " ".join(reasons := score["reasons"]))
        self.assertTrue(all(isinstance(text, str) and text for text in reasons))
        for dim in score["dimensions"]:
            self.assertTrue(f"{dim['percent']}" and 0 <= dim["percent"] <= 100)
            self.assertNotIn(":", dim["label"])

    def test_negative_rating_lowers_similar_paper_and_marks_negative(self) -> None:
        positive = self.model.recommend({"a": 5})["scores"]["c"]
        negative = self.model.recommend({"a": 1})["scores"]["c"]
        self.assertGreater(positive["score"], negative["score"])
        self.assertEqual(negative["tone"], "negative")
        self.assertTrue(any("低分" in text for text in negative["reasons"]))

    def test_keyword_matching_uses_ai_keywords_only_when_ai_enabled(self) -> None:
        local = self.model.recommend({}, {
            "keywords": ["long-read"],
            "description": "",
            "aiEnabled": False,
            "aiKeywords": ["spatial transcriptomics"],
        })
        self.assertEqual(local["scores"]["a"]["tone"], "positive")
        self.assertEqual(local["scores"]["d"]["tone"], "neutral")
        self.assertFalse(local["signals"]["ai"])
        keyword_dim = next(item for item in local["scores"]["a"]["dimensions"] if item["key"] == "keyword")
        self.assertIn("long-read", keyword_dim["note"])

        assisted = self.model.recommend({}, {
            "keywords": ["long-read"],
            "description": "",
            "aiEnabled": True,
            "aiKeywords": ["spatial transcriptomics"],
        })
        self.assertTrue(assisted["signals"]["ai"])
        self.assertEqual(assisted["scores"]["d"]["tone"], "positive")
        self.assertIn("AI 扩展匹配", " ".join(assisted["scores"]["d"]["reasons"]))

    def test_description_matching_gives_separate_dimension(self) -> None:
        result = self.model.recommend({}, {
            "keywords": [],
            "description": "single cell RNA clustering",
            "aiEnabled": False,
            "aiKeywords": [],
        })
        score = result["scores"]["b"]
        self.assertEqual(score["tone"], "positive")
        keys = {dim["key"] for dim in score["dimensions"]}
        self.assertIn("description", keys)
        self.assertIn("描述", " ".join(score["reasons"]))

    def test_exploration_and_diversity_promote_unseen_journal(self) -> None:
        papers = [
            {
                "id": f"same-{index}",
                "title": f"Genome assembly pipeline variant {index}",
                "journal": "Nature Methods",
                "tags": ["genome assembly"],
                "method": "assembly", "contribution": "assembly", "abstract": "",
                "published": "2026-12-01",
            }
            for index in range(4)
        ] + [{
            "id": "different",
            "title": "Genome assembly in wild isolates",
            "journal": "Genome Biology",
            "tags": ["genome assembly"],
            "method": "assembly", "contribution": "assembly", "abstract": "",
            "published": "2026-12-01",
        }]
        model = RecommendationModel(papers)
        result = model.recommend({}, {
            "keywords": ["assembly"], "description": "", "aiEnabled": False, "aiKeywords": [],
        })
        top_same = max(result["scores"][f"same-{index}"]["score"] for index in range(4))
        self.assertGreater(result["scores"]["different"]["score"], top_same)
        different_dim = next(
            item for item in result["scores"]["different"]["dimensions"] if item["key"] == "explore"
        )
        self.assertIn("较少", different_dim["note"])

    def test_cold_start_has_no_signal_and_no_fabricated_reason(self) -> None:
        result = self.model.recommend({})
        self.assertFalse(result["hasSignal"])
        for score in result["scores"].values():
            self.assertFalse(score["signal"])
            self.assertEqual(score["tone"], "neutral")
            self.assertEqual(score["dimensions"], [])
            self.assertEqual(score["reasons"], [])

    def test_collection_hints_include_custom_profile(self) -> None:
        hints = self.model.collection_hints({"a": 5}, {
            "keywords": ["long-read"], "description": "关注组装",
            "aiEnabled": False, "aiKeywords": [],
        })
        self.assertEqual(hints["customKeywords"], ["long-read"])
        self.assertEqual(hints["customDescription"], "关注组装")
        self.assertEqual(hints["aiKeywords"], [])

    def test_ai_reply_parser_strips_fences_and_rejects_bad_shapes(self) -> None:
        parsed = _parse_recommendation_json(
            '```json\n{"keywords": ["long-read", "Long-read", "assembly"], "summary": "关注组装"}\n```'
        )
        self.assertEqual(parsed["keywords"], ["long-read", "assembly"])
        self.assertEqual(parsed["summary"], "关注组装")
        with self.assertRaises(TranslationError):
            _parse_recommendation_json("not json")
        with self.assertRaises(TranslationError):
            _parse_recommendation_json('{"keywords": [], "summary": "x"}')


class RecommendationApiV2Tests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.db = Path(self.tmp.name) / "test.db"
        seed_test_database(self.db)
        self.app = create_app(self.db)
        self.client = TestClient(self.app)

    def tearDown(self) -> None:
        self.client.close()
        dispose_engine(self.db)
        self.tmp.cleanup()

    def _create_provider(self) -> dict:
        response = self.client.post("/api/ai/providers", json={
            "name": "Test AI",
            "providerType": "openai-compatible",
            "baseUrl": "https://example.com/v1",
            "model": "test-model",
            "apiKey": "sk-secret-9876",
            "isDefault": True,
        })
        self.assertEqual(response.status_code, 200, response.text)
        return response.json()

    def _set_paper_titles(self, updates: dict[str, str]) -> None:
        with open_session(self.db) as session:
            for paper_id, phrase in updates.items():
                row = session.get(Paper, paper_id)
                self.assertIsNotNone(row)
                row.title = f"{phrase} study"
                row.abstract = f"{phrase} detailed abstract for matching"
                row.method = phrase
                row.contribution = phrase
            session.commit()

    def test_profile_validation_and_keyword_mode(self) -> None:
        bad_count = self.client.post("/api/recommendation/profile", json={
            "keywords": [f"word-{index}" for index in range(21)],
            "description": "", "aiEnabled": False,
        })
        self.assertEqual(bad_count.status_code, 400)
        bad_length = self.client.post("/api/recommendation/profile", json={
            "keywords": ["x" * 41], "description": "", "aiEnabled": False,
        })
        self.assertEqual(bad_length.status_code, 400)
        bad_description = self.client.post("/api/recommendation/profile", json={
            "keywords": ["genome"], "description": "x" * 1001, "aiEnabled": False,
        })
        self.assertEqual(bad_description.status_code, 400)
        missing_input = self.client.post("/api/recommendation/profile", json={
            "keywords": [], "description": "", "aiEnabled": True,
        })
        self.assertEqual(missing_input.status_code, 400)
        missing_provider = self.client.post("/api/recommendation/profile", json={
            "keywords": ["genome"], "description": "", "aiEnabled": True,
        })
        self.assertEqual(missing_provider.status_code, 400)
        self.assertIn("AI", missing_provider.json()["error"])

        saved = self.client.post("/api/recommendation/profile", json={
            "keywords": ["Synthetic", "Synthetic"],
            "description": "research paper",
            "aiEnabled": False,
        })
        self.assertEqual(saved.status_code, 200, saved.text)
        body = saved.json()
        self.assertIsNone(body["aiStatus"])
        profile = body["profile"]
        self.assertEqual(profile["keywords"], ["Synthetic"])
        self.assertEqual(profile["mode"], "keyword")
        self.assertFalse(profile["aiEnabled"])
        self.assertTrue(profile["hasIntent"])
        page = self.client.get("/api/archive?scope=all&pageSize=100").json()
        score = page["recommendation"]["scores"]["test-paper-010"]
        self.assertEqual(score["tone"], "positive")
        self.assertTrue(any(dim["key"] in ("keyword", "description") for dim in score["dimensions"]))
        got = self.client.get("/api/recommendation/profile")
        self.assertEqual(got.status_code, 200)
        self.assertEqual(got.json()["profile"]["description"], "research paper")

    def test_ai_profile_success_and_safe_fallback(self) -> None:
        self._create_provider()
        with patch(
            "dailypaper.api.analyze_recommendation_profile",
            new=AsyncMock(return_value={"keywords": ["long-read", "assembly"], "summary": "关注组装"}),
        ) as mock:
            response = self.client.post("/api/recommendation/profile", json={
                "keywords": ["Synthetic"], "description": "关注组装", "aiEnabled": True,
            })
            mock.assert_awaited_once()
        self.assertEqual(response.status_code, 200, response.text)
        body = response.json()
        self.assertTrue(body["aiStatus"]["applied"])
        self.assertFalse(body["aiStatus"]["fallback"])
        profile = body["profile"]
        self.assertEqual(profile["mode"], "ai")
        self.assertEqual(profile["aiKeywords"], ["long-read", "assembly"])
        self.assertEqual(profile["aiSummary"], "关注组装")
        page = self.client.get("/api/archive?scope=all&pageSize=100").json()
        self.assertTrue(page["recommendation"]["signals"]["ai"])
        self.assertNotIn("sk-secret-9876", response.text)

        with patch(
            "dailypaper.api.analyze_recommendation_profile",
            new=AsyncMock(side_effect=Exception("upstream failed with sk-secret-9876")),
        ):
            fallback = self.client.post("/api/recommendation/profile", json={
                "keywords": ["Synthetic"], "description": "关注组装", "aiEnabled": True,
            })
        self.assertEqual(fallback.status_code, 200, fallback.text)
        fallback_body = fallback.json()
        self.assertTrue(fallback_body["aiStatus"]["fallback"])
        self.assertFalse(fallback_body["aiStatus"]["applied"])
        fallback_profile = fallback_body["profile"]
        self.assertEqual(fallback_profile["mode"], "keyword")
        self.assertEqual(fallback_profile["aiKeywords"], [])
        self.assertIn("AI 推荐服务暂时不可用", fallback_profile["aiError"])
        self.assertNotIn("sk-secret-9876", fallback.text)
        self.assertIn("error", fallback_body["aiStatus"])

    def test_archive_restore_resets_and_delete_preserve_history(self) -> None:
        self.client.post("/api/feedback", json={"paperId": "echosv", "rating": 5})
        self.client.post("/api/feedback", json={"paperId": "fibra-plus", "rating": 2})
        archived = self.client.post("/api/feedback/archives", json={})
        self.assertEqual(archived.status_code, 200, archived.text)
        body = archived.json()
        archive = body["archive"]
        self.assertEqual(archive["count"], 2)
        self.assertEqual(archive["stats"], {"positive": 1, "negative": 1, "neutral": 0})
        self.assertNotIn("feedback", body)
        prefs = self.client.get("/api/preferences").json()
        self.assertEqual(len(prefs["archives"]), 1)
        page = self.client.get("/api/archive?scope=all&pageSize=100").json()
        self.assertNotIn("echosv", page["ratings"])

        # Re-enable restores the ratings but keeps the archive available.
        restored = self.client.post(f"/api/feedback/archives/{archive['id']}/restore")
        self.assertEqual(restored.status_code, 200, restored.text)
        restored_body = restored.json()
        self.assertIsNone(restored_body["archivedCurrent"])
        self.assertEqual(len(restored_body["restoredArchive"]["ratings"]), 2)
        page = self.client.get("/api/archive?scope=all&pageSize=100").json()
        self.assertEqual(page["ratings"], {"echosv": 5, "fibra-plus": 2})
        prefs = self.client.get("/api/preferences").json()
        self.assertEqual(len(prefs["archives"]), 1)

        # Changing active ratings then re-enabling auto-archives the current set first.
        self.client.post("/api/feedback", json={"paperId": "echosv", "rating": 1})
        restored_again = self.client.post(f"/api/feedback/archives/{archive['id']}/restore").json()
        self.assertIsNotNone(restored_again["archivedCurrent"])
        self.assertEqual(restored_again["archivedCurrent"]["source"], "auto")
        self.assertEqual(restored_again["archivedCurrent"]["ratings"]["echosv"], 1)
        prefs = self.client.get("/api/preferences").json()
        self.assertEqual(len(prefs["archives"]), 2)
        page = self.client.get("/api/archive?scope=all&pageSize=100").json()
        self.assertEqual(page["ratings"], {"echosv": 5, "fibra-plus": 2})

        # Reset also archives rather than silently discarding history.
        reset = self.client.post("/api/feedback/reset").json()
        self.assertEqual(reset["archive"]["source"], "reset")
        prefs = self.client.get("/api/preferences").json()
        self.assertEqual(len(prefs["archives"]), 3)
        page = self.client.get("/api/archive?scope=all&pageSize=100").json()
        self.assertEqual(page["ratings"], {})

        # Empty archive request is rejected; delete removes only that archive.
        empty = self.client.post("/api/feedback/archives", json={})
        self.assertEqual(empty.status_code, 400)
        deleted = self.client.delete(f"/api/feedback/archives/{archive['id']}")
        self.assertEqual(deleted.status_code, 200, deleted.text)
        self.assertEqual(deleted.json()["deletedId"], archive["id"])
        prefs = self.client.get("/api/preferences").json()
        self.assertEqual(len(prefs["archives"]), 2)
        missing = self.client.post("/api/feedback/archives/arch-missing/restore")
        self.assertEqual(missing.status_code, 400)
        listed = self.client.get("/api/feedback/archives").json()
        self.assertEqual(len(listed["archives"]), 2)

    def test_profile_drives_daily_snapshot_and_rebuild_truncates_on_completion(self) -> None:
        # Move two later papers on 2026-12-17 into distinct keyword clusters.
        self._set_paper_titles({
            "test-paper-050": "longreadunique genome assembly",
            "test-paper-060": "spatialunique cell atlas",
        })
        self.client.post("/api/recommendation/profile", json={
            "keywords": ["longreadunique"], "description": "", "aiEnabled": False,
        })
        first = self.client.post("/api/daily-recommendations/ensure", json={"date": "2026-12-17"})
        self.assertEqual(first.status_code, 200, first.text)
        payload = first.json()
        self.assertTrue(payload["created"])
        self.assertEqual(payload["recommendedIds"][0], "test-paper-050")
        self.assertNotEqual(payload["recommendedIds"][0], "test-paper-060")

        # Saving a new preference and rebuilding an incomplete snapshot refreshes its selection.
        saved = self.client.post("/api/recommendation/profile", json={
            "keywords": ["spatialunique"], "description": "", "aiEnabled": False,
        })
        self.assertEqual(saved.status_code, 200, saved.text)
        rebuilt = self.client.post("/api/daily-recommendations/rebuild", json={"date": "2026-12-17"})
        self.assertEqual(rebuilt.status_code, 200, rebuilt.text)
        rebuilt_body = rebuilt.json()
        self.assertTrue(rebuilt_body["rebuilt"])
        self.assertEqual(rebuilt_body["recommendedIds"][0], "test-paper-060")
        self.assertNotEqual(rebuilt_body["recommendedIds"][0], "test-paper-050")

        # Once every recommended paper is rated the snapshot is frozen.
        frozen_ids = rebuilt_body["recommendedIds"]
        for paper_id in frozen_ids:
            self.client.post("/api/feedback", json={"paperId": paper_id, "rating": 4})
        frozen = self.client.post("/api/daily-recommendations/rebuild", json={"date": "2026-12-17"})
        self.assertEqual(frozen.status_code, 200, frozen.text)
        self.assertFalse(frozen.json()["rebuilt"])
        self.assertEqual(frozen.json()["recommendedIds"], frozen_ids)


if __name__ == "__main__":
    unittest.main()
