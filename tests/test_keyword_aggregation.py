from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path

from fastapi.testclient import TestClient
from sqlalchemy import func, select

from dailypaper.api import create_app
from dailypaper.db import (
    Keyword,
    Paper,
    PaperKeyword,
    dispose_engine,
    init_db,
    open_session,
)
from tests.factories import seed_test_database


class KeywordAggregationTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.db = Path(self.tmp.name) / "test.db"
        self.ids = seed_test_database(self.db)
        self.app = create_app(self.db)
        self.client = TestClient(self.app)

    def tearDown(self) -> None:
        dispose_engine(self.db)
        self.tmp.cleanup()

    def test_backfill_is_idempotent_and_tracks_tag_changes(self) -> None:
        with open_session(self.db) as session:
            keywords = session.scalars(select(Keyword)).all()
            self.assertEqual(
                {row.normalized for row in keywords},
                {"genomics", "topic-0", "topic-1", "topic-2", "topic-3", "topic-4"},
            )
            self.assertEqual(session.scalar(select(func.count()).select_from(PaperKeyword)), 200)
            genomics = session.scalar(select(Keyword).where(Keyword.normalized == "genomics"))
            self.assertIsNotNone(genomics)
            self.assertEqual(
                session.scalar(
                    select(func.count()).select_from(PaperKeyword).where(
                        PaperKeyword.keyword_id == genomics.id
                    )
                ),
                100,
            )

        init_db(self.db)
        with open_session(self.db) as session:
            self.assertEqual(session.scalar(select(func.count()).select_from(Keyword)), 6)
            self.assertEqual(session.scalar(select(func.count()).select_from(PaperKeyword)), 200)

        with open_session(self.db) as session:
            row = session.get(Paper, self.ids[0])
            self.assertIsNotNone(row)
            row.tags_json = json.dumps(
                ["  Genome   Assembly ", "Ｇｅｎｏｍｉｃｓ", "genomics", "新主题", ""],
                ensure_ascii=False,
            )
            session.commit()

        init_db(self.db)
        init_db(self.db)
        with open_session(self.db) as session:
            links = session.scalars(
                select(PaperKeyword)
                .join(Keyword, Keyword.id == PaperKeyword.keyword_id)
                .where(PaperKeyword.paper_id == self.ids[0])
                .order_by(PaperKeyword.position.asc())
            ).all()
            names = [session.get(Keyword, link.keyword_id).name for link in links]
            self.assertEqual(names, ["Genome Assembly", "genomics", "新主题"])
            self.assertEqual(session.scalar(select(func.count()).select_from(Keyword)), 8)
            # The stale topic-0 association for this paper is removed; others stay.
            self.assertEqual(
                session.scalar(
                    select(func.count()).select_from(PaperKeyword).where(
                        PaperKeyword.paper_id == self.ids[0]
                    )
                ),
                3,
            )
            self.assertEqual(
                session.scalar(
                    select(func.count()).select_from(PaperKeyword).where(
                        PaperKeyword.paper_id == self.ids[1]
                    )
                ),
                2,
            )

    def test_keywords_endpoint_returns_aggregated_counts(self) -> None:
        response = self.client.get("/api/keywords")
        self.assertEqual(response.status_code, 200)
        body = response.json()
        self.assertTrue(body["ok"])
        counts = {item["normalized"]: item for item in body["keywords"]}
        self.assertEqual(counts["genomics"]["count"], 100)
        self.assertEqual(counts["genomics"]["name"], "genomics")
        self.assertEqual(counts["topic-0"]["count"], 20)
        self.assertEqual(counts["topic-4"]["count"], 20)
        self.assertEqual(body["keywords"][0]["normalized"], "genomics")
        self.assertEqual(
            [item["count"] for item in body["keywords"][1:]],
            sorted((item["count"] for item in body["keywords"][1:]), reverse=True),
        )

    def test_pool_filters_by_normalized_keyword(self) -> None:
        response = self.client.get("/api/pool", params={"keyword": "Genomics", "pageSize": 100})
        self.assertEqual(response.status_code, 200, response.text)
        body = response.json()
        self.assertEqual(body["keyword"], "genomics")
        self.assertEqual(body["total"], 100)
        self.assertEqual(body["baseTotal"], 100)
        self.assertEqual(len(body["items"]), 100)
        self.assertTrue(all("genomics" in item["tags"] for item in body["items"]))

        topic_page = self.client.get(
            "/api/pool",
            params={"keyword": "TOPIC-0", "page": 2, "pageSize": 5},
        ).json()
        self.assertEqual(topic_page["keyword"], "topic-0")
        self.assertEqual(topic_page["total"], 20)
        self.assertEqual(topic_page["totalPages"], 4)
        self.assertEqual(topic_page["page"], 2)
        self.assertEqual(len(topic_page["items"]), 5)
        self.assertTrue(all("topic-0" in item["tags"] for item in topic_page["items"]))

        # Keyword filter combines with date, journal and search tokens.
        combined = self.client.get(
            "/api/pool",
            params={
                "keyword": "genomics",
                "date": "2026-12-18",
                "journal": "Nature Methods",
                "q": "Paper",
                "pageSize": 100,
            },
        ).json()
        self.assertEqual(combined["baseTotal"], 6)
        self.assertLessEqual(combined["total"], 6)
        self.assertTrue(all("genomics" in item["tags"] for item in combined["items"]))
        self.assertTrue(all(item["journal"] == "Nature Methods" for item in combined["items"]))
        self.assertTrue(all(item["collectedDate"] == "2026-12-18" for item in combined["items"]))

        # Unknown and blank keywords are safe.
        missing = self.client.get("/api/pool", params={"keyword": "not-a-keyword"}).json()
        self.assertEqual(missing["keyword"], "not-a-keyword")
        self.assertEqual(missing["total"], 0)
        self.assertEqual(missing["totalPages"], 1)
        self.assertEqual(missing["items"], [])
        blank = self.client.get("/api/pool", params={"keyword": "   "}).json()
        self.assertEqual(blank["keyword"], "")
        self.assertEqual(blank["total"], 100)
        too_long = self.client.get("/api/pool", params={"keyword": "x" * 201})
        self.assertEqual(too_long.status_code, 400)

    def test_duplicate_keyword_query_does_not_duplicate_papers(self) -> None:
        with open_session(self.db) as session:
            row = session.get(Paper, self.ids[0])
            row.tags_json = json.dumps(["genomics", "GENOMICS"], ensure_ascii=False)
            session.commit()
        init_db(self.db)
        response = self.client.get("/api/pool", params={"keyword": "genomics", "pageSize": 100}).json()
        ids = [item["id"] for item in response["items"]]
        self.assertEqual(len(ids), len(set(ids)))
        self.assertEqual(response["total"], 100)


if __name__ == "__main__":
    unittest.main()
