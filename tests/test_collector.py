"""Offline collector tests: normalization, dedup, retry, isolation and apply."""

from __future__ import annotations

import json
import tempfile
import unittest
import urllib.error
from pathlib import Path
from typing import Any

from dailypaper.collector.config import load_config
from dailypaper.collector.http import CollectorHTTPError, fetch_json, fetch_raw
from dailypaper.collector.normalize import (
    auto_tags,
    dedup_keys,
    html_to_text,
    make_paper_id,
    normalize_doi,
    normalize_title,
    parse_pubmed_date,
    require_abstract,
)
from dailypaper.collector.providers import EuropePmcProvider, PubMedProvider
from dailypaper.collector.service import collect, resolve_window
from dailypaper.collector.state import load_state
from dailypaper.db import Keyword, Paper, PaperKeyword, dispose_engine, init_db, open_session

FIXTURES = Path(__file__).resolve().parent / "fixtures"


class FakeFetcher:
    """Returns fixture payloads by URL substring; records requested URLs."""

    def __init__(self, *, epmc_pages: int = 1, fail_epmc: bool = False, fail_pubmed: bool = False) -> None:
        self.urls: list[str] = []
        self.epmc_pages = epmc_pages
        self.fail_epmc = fail_epmc
        self.fail_pubmed = fail_pubmed
        self.epmc_payload = json.loads((FIXTURES / "europepmc_search.json").read_text(encoding="utf-8"))
        self.pubmed_xml = (FIXTURES / "pubmed_efetch.xml").read_text(encoding="utf-8")

    def json(self, url: str) -> Any:
        self.urls.append(url)
        if self.fail_epmc and "europepmc" in url:
            raise CollectorHTTPError("simulated Europe PMC failure")
        if "europepmc" in url:
            from urllib.parse import parse_qs, urlparse
            params = parse_qs(urlparse(url).query)
            page = int(params.get("page", ["1"])[0])
            payload = json.loads(json.dumps(self.epmc_payload))
            if page > self.epmc_pages:
                payload["resultList"]["result"] = []
            return payload
        if "esearch" in url:
            if self.fail_pubmed:
                raise CollectorHTTPError("simulated PubMed failure")
            return {"esearchresult": {"idlist": ["40123456", "40123458"]}}
        raise AssertionError(f"unexpected JSON URL: {url}")

    def text(self, url: str) -> str:
        self.urls.append(url)
        if self.fail_pubmed:
            raise CollectorHTTPError("simulated PubMed failure")
        return self.pubmed_xml


class NormalizeTests(unittest.TestCase):
    def test_doi_and_title_normalization(self) -> None:
        self.assertEqual(normalize_doi("https://doi.org/10.1093/NAR/GKAG1089."), "10.1093/nar/gkag1089")
        self.assertEqual(normalize_doi("doi: 10.1038/s41592-026-09999-9"), "10.1038/s41592-026-09999-9")
        self.assertEqual(normalize_title("A Long-read, Genome Assembly!"), "a long read genome assembly")

    def test_dedup_keys_include_doi_and_title(self) -> None:
        keys = dedup_keys("10.1093/nar/gkag1089", "mV2G atlas")
        self.assertIn("doi:10.1093/nar/gkag1089", keys)
        self.assertIn("title:mv2g atlas", keys)

    def test_stable_id_across_sources(self) -> None:
        first = make_paper_id("https://doi.org/10.1093/NAR/gkag1089", "title", "pubmed", "111")
        second = make_paper_id("10.1093/nar/gkag1089", "different title", "europepmc", "222")
        self.assertEqual(first, second)
        self.assertTrue(first.startswith("pool-"))

    def test_pubmed_date_and_auto_tags(self) -> None:
        self.assertEqual(parse_pubmed_date({"year": "2026", "month": "Dec", "day": "18"}), "2026-12-18")
        self.assertEqual(parse_pubmed_date({"year": "2026", "month": "3"}), "2026-03-01")
        config = load_config()
        tags = auto_tags("long-read nanopore assembly foundation model", config.tag_rules)
        self.assertIn("长读长", tags)
        self.assertIn("基因组基础模型", tags)
        self.assertEqual(auto_tags("nothing matching", config.tag_rules), ["基因组分析"])

    def test_html_to_text_strips_markup_entities_and_keeps_math(self) -> None:
        raw = (
            "Risk<sup>1-3</sup>; <h4>Results</h4>By <i>TP53</i> &amp; p&lt;0.05. "
            "Compare 3 < 5 and 7 > 2; x<y and z>w; FPs + FNs."
        )
        self.assertEqual(
            html_to_text(raw),
            "Risk1-3; Results By TP53 & p<0.05. Compare 3 < 5 and 7 > 2; x<y and z>w; FPs + FNs.",
        )
        self.assertEqual(html_to_text("<p>One</p><p>Two<br/>Three</p>"), "One Two Three")
        self.assertEqual(
            html_to_text("&lt;h4&gt;Encoded&lt;/h4&gt;Body &nbsp;tail"), "Encoded Body tail"
        )
        self.assertEqual(html_to_text("<!-- note -->Visible"), "Visible")
        self.assertEqual(html_to_text("plain <unknown> text"), "plain <unknown> text")
        self.assertEqual(html_to_text(None), "")

    def test_require_abstract_strips_markup_before_length_check(self) -> None:
        self.assertEqual(require_abstract("<p>   </p>", minimum=1), "")
        cleaned = require_abstract(
            "<h4>Background</h4>" + "word " * 30 + "<sup>1-3</sup>", minimum=20
        )
        self.assertTrue(cleaned.startswith("Background word"))
        self.assertIn("1-3", cleaned)
        self.assertNotIn("<h4>", cleaned)
        self.assertNotIn("<sup>", cleaned)


class HttpTests(unittest.TestCase):
    def test_fetch_json_retries_transient_then_succeeds(self) -> None:
        attempts = {"n": 0}

        class Response:
            def __enter__(self): return self
            def __exit__(self, *args): return False
            def read(self): return b'{"ok": true}'

        def transport(request: Any, timeout: int) -> Response:
            attempts["n"] += 1
            if attempts["n"] == 1:
                raise OSError("transient")
            return Response()

        sleeps: list[float] = []
        result = fetch_json("https://example.org/api", retries=2, backoff=0.1, transport=transport, sleep=sleeps.append)
        self.assertEqual(result, {"ok": True})
        self.assertEqual(attempts["n"], 2)
        self.assertEqual(sleeps, [0.1])

    def test_fetch_rejects_non_http_url(self) -> None:
        with self.assertRaises(CollectorHTTPError):
            fetch_raw("file:///etc/passwd")

    def test_post_form_encoding_and_retry_on_request_timeout(self) -> None:
        attempts: list[dict[str, Any]] = []
        sleeps: list[float] = []

        class Response:
            def __enter__(self): return self
            def __exit__(self, *args): return False
            def read(self): return b'{"ok": true}'

        def transport(request: Any, timeout: int) -> Response:
            attempts.append({
                "method": request.get_method(),
                "body": request.data,
                "content_type": request.get_header("Content-type"),
            })
            if len(attempts) == 1:
                raise urllib.error.HTTPError(
                    request.full_url, 408, "Request Timeout", hdrs=None, fp=None,
                )
            return Response()

        result = fetch_json(
            "https://example.org/api",
            data={"query": "genome sequencing", "page": 1},
            retries=1,
            backoff=0.5,
            transport=transport,
            sleep=sleeps.append,
        )
        self.assertEqual(result, {"ok": True})
        self.assertEqual(len(attempts), 2)
        self.assertEqual(attempts[0]["method"], "POST")
        self.assertEqual(attempts[0]["body"], b"query=genome+sequencing&page=1")
        self.assertEqual(attempts[0]["content_type"], "application/x-www-form-urlencoded")
        self.assertEqual(sleeps, [0.5])

    def test_post_json_and_text_use_form_body(self) -> None:
        from dailypaper.collector.http import Fetcher

        seen: list[tuple[str, bytes]] = []

        class Response:
            def __enter__(self): return self
            def __exit__(self, *args): return False
            def read(self): return b'{"ok": true}'

        def transport(request: Any, timeout: int) -> Response:
            seen.append((request.get_method(), request.data or b""))
            return Response()

        fetcher = Fetcher(transport=transport, rate_limit=0.0, sleep=lambda _: None)
        self.assertEqual(fetcher.post_json("https://example.org/json", {"q": "a b"}), {"ok": True})
        self.assertEqual(fetcher.post_text("https://example.org/text", {"id": "1,2"}), '{"ok": true}')
        self.assertEqual([method for method, _ in seen], ["POST", "POST"])
        self.assertEqual(seen[0][1], b"q=a+b")
        self.assertEqual(seen[1][1], b"id=1%2C2")


class ProviderTests(unittest.TestCase):
    def setUp(self) -> None:
        self.config = load_config()

    def test_europepmc_maps_tracked_journals_and_tags(self) -> None:
        fetcher = FakeFetcher()
        config = self.config.with_journals(["Nucleic Acids Research", "Nature Methods"])
        provider = EuropePmcProvider(config, fetcher)  # type: ignore[arg-type]
        report = provider.collect(since="2026-12-01", until="2026-12-18", limit=25, collected_date="2026-12-18")
        self.assertEqual(report.requests, 1)
        self.assertEqual(report.raw_hits, 2)
        self.assertEqual(len(report.candidates), 2)
        first = report.candidates[0]
        self.assertEqual(first.journal, "Nucleic Acids Research")
        self.assertEqual(first.journal_group, config.tracked_journals["Nucleic Acids Research"])
        self.assertEqual(first.doi, "10.1093/nar/gkag9001")
        self.assertIn("长读长", first.tags)

    def test_europepmc_abstract_markup_is_cleaned_before_validation(self) -> None:
        fetcher = FakeFetcher()
        first = fetcher.epmc_payload["resultList"]["result"][0]
        first["abstractText"] = (
            "<h4>Background</h4>" + first["abstractText"] + " <sup>1-3</sup> &amp; benchmark."
        )
        config = self.config.with_journals(["Nucleic Acids Research"])
        provider = EuropePmcProvider(config, fetcher)  # type: ignore[arg-type]
        report = provider.collect(
            since="2026-12-01", until="2026-12-18", limit=25, collected_date="2026-12-18"
        )
        self.assertTrue(report.ok)
        self.assertEqual(len(report.candidates), 1)
        abstract = report.candidates[0].abstract
        self.assertTrue(abstract.startswith("Background "))
        self.assertIn("1-3 & benchmark.", abstract)
        self.assertNotIn("<h4>", abstract)
        self.assertNotIn("</h4>", abstract)
        self.assertNotIn("<sup>", abstract)
        self.assertNotIn("&amp;", abstract)

    def test_europepmc_partitions_long_query_into_bounded_urls(self) -> None:
        class UrlRecordingFetcher(FakeFetcher):
            def json(self, url: str) -> Any:
                if len(url) > EuropePmcProvider.max_single_query_url:
                    raise CollectorHTTPError("long URL rejected")
                return super().json(url)

        fetcher = UrlRecordingFetcher()
        provider = EuropePmcProvider(self.config, fetcher)  # type: ignore[arg-type]
        report = provider.collect(since="2026-12-01", until="2026-12-18", limit=25, collected_date="2026-12-18")
        self.assertTrue(report.ok)
        self.assertGreater(report.requests, 1)
        self.assertEqual(len(report.candidates), 2)  # identical fixtures deduped across chunks
        self.assertTrue(fetcher.urls)
        self.assertTrue(all(len(url) <= EuropePmcProvider.max_single_query_url for url in fetcher.urls))

    def test_pubmed_uses_post_when_available_and_sends_tool(self) -> None:
        calls: list[tuple[str, str, dict[str, Any]]] = []

        class PostFetcher(FakeFetcher):
            def post_json(self, url: str, data: dict[str, Any]) -> Any:
                calls.append(("json", url, dict(data)))
                if "esearch" in url:
                    return {"esearchresult": {"idlist": ["40123456"]}}
                raise AssertionError(url)

            def post_text(self, url: str, data: dict[str, Any]) -> str:
                calls.append(("text", url, dict(data)))
                return self.pubmed_xml

            def json(self, url: str) -> Any:  # pragma: no cover - must not be called
                raise AssertionError("GET json should not be used when POST is available")

            def text(self, url: str) -> str:  # pragma: no cover - must not be used
                raise AssertionError("GET text should not be used when POST is available")

        fetcher = PostFetcher()
        provider = PubMedProvider(self.config, fetcher)  # type: ignore[arg-type]
        report = provider.collect(since="2026-12-01", until="2026-12-18", limit=25, collected_date="2026-12-18")
        self.assertTrue(report.ok)
        self.assertEqual([kind for kind, _, _ in calls], ["json", "text"])
        self.assertTrue(all(data.get("tool") == "DailyPaper" for _, _, data in calls))
        self.assertEqual(calls[1][2]["id"], "40123456")

    def test_pubmed_falls_back_to_get_after_post_http_error(self) -> None:
        class PostFailingFetcher(FakeFetcher):
            def post_json(self, url: str, data: dict[str, Any]) -> Any:
                raise CollectorHTTPError("HTTP 502（重试 2 次后失败）")

            def post_text(self, url: str, data: dict[str, Any]) -> str:
                raise CollectorHTTPError("HTTP 502（重试 2 次后失败）")

        fetcher = PostFailingFetcher()
        provider = PubMedProvider(self.config, fetcher)  # type: ignore[arg-type]
        report = provider.collect(since="2026-12-01", until="2026-12-18", limit=25, collected_date="2026-12-18")
        self.assertTrue(report.ok)
        self.assertEqual(report.requests, 2)
        self.assertEqual(len(report.candidates), 1)
    def test_pubmed_parses_markup_title_and_doi_fallback(self) -> None:
        fetcher = FakeFetcher()
        provider = PubMedProvider(self.config, fetcher)  # type: ignore[arg-type]
        report = provider.collect(since="2026-12-01", until="2026-12-18", limit=25, collected_date="2026-12-18")
        self.assertEqual(report.requests, 2)
        self.assertEqual(report.raw_hits, 2)
        self.assertEqual(len(report.candidates), 1)  # untracked journal dropped
        paper = report.candidates[0]
        self.assertIn("long-read", paper.title)
        self.assertEqual(paper.doi, "10.1093/nar/gkag9002")

    def test_europepmc_pagination(self) -> None:
        """Two pages are requested when page 1 is full but yields too few valid papers."""
        base = json.loads((FIXTURES / "europepmc_search.json").read_text(encoding="utf-8"))
        original = base["resultList"]["result"][0]

        class PagingFetcher:
            def __init__(self) -> None:
                self.calls = 0

            def json(self, url: str) -> Any:
                from urllib.parse import parse_qs, urlparse
                self.calls += 1
                page = int(parse_qs(urlparse(url).query).get("page", ["1"])[0])
                if page == 1:
                    # 3 raw items but only 1 usable (others have short abstracts).
                    items = [dict(original)]
                    for n in range(2):
                        item = json.loads(json.dumps(original))
                        item["id"] = f"raw-{n}"
                        item["doi"] = f"10.1234/raw.{n}"
                        item["abstractText"] = "too short"
                        items.append(item)
                    return {"resultList": {"result": items}}
                item = json.loads(json.dumps(original))
                item["id"] = "page2-valid"
                item["doi"] = "10.1093/nar/gkag9003"
                return {"resultList": {"result": [item]}}

            def text(self, url: str) -> str:  # pragma: no cover
                raise AssertionError("not used")

        fetcher = PagingFetcher()
        config = self.config.with_journals(["Nucleic Acids Research"])
        provider = EuropePmcProvider(config, fetcher)  # type: ignore[arg-type]
        report = provider.collect(since="2026-12-01", until="2026-12-18", limit=3, collected_date="2026-12-18")
        self.assertEqual(report.requests, 2)
        self.assertEqual(len(report.candidates), 2)


class ServiceTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.db = self.root / "empty.db"
        init_db(self.db)
        self.state_path = self.root / "collector-state.json"
        self.staging_path = self.root / "staging.json"

    def tearDown(self) -> None:
        dispose_engine(self.db)
        self.tmp.cleanup()

    def _collect(self, **kwargs: Any):
        return collect(
            db_path=self.db,
            fetcher=kwargs.pop("fetcher"),
            state_path=self.state_path,
            staging_path=self.staging_path,
            **kwargs,
        )

    def test_journal_selection_filters_collection(self) -> None:
        config = load_config()
        selected = ["Nature Methods"]
        filtered = config.with_journals(selected)
        self.assertEqual(filtered.all_journals, ["Nature Methods"])
        self.assertEqual(len(config.all_journals), 77)
        self.assertEqual(config.all_journals, config.with_journals(None).all_journals)

        fetcher = FakeFetcher()
        report = self._collect(fetcher=fetcher, dry_run=True, journals=selected)
        # Fixture journals (NAR / Nature Methods); only Nature Methods survives.
        for paper in report.new_candidates:
            self.assertEqual(paper.journal, "Nature Methods")
        self.assertIn("Nature Methods", report.journals)
        self.assertNotIn("Nucleic Acids Research", report.journals)

    def test_resolve_window_defaults_to_latest_run(self) -> None:
        since, until, collected = resolve_window(
            since=None, until=None, collected_date=None,
            latest_run=None, config=load_config(),
        )
        self.assertTrue(until)
        self.assertNotEqual(since, until)
        self.assertEqual(collected, until)

    def test_dry_run_does_not_write_papers(self) -> None:
        report = self._collect(fetcher=FakeFetcher(), dry_run=True)
        self.assertTrue(report.dry_run)
        self.assertTrue(self.staging_path.exists())
        self.assertGreater(len(report.new_candidates), 0)
        with open_session(self.db) as session:
            self.assertEqual(session.query(Paper).count(), 0)
        state = load_state(self.state_path)
        self.assertIsNotNone(state["lastRunAt"])

    def test_apply_is_idempotent_and_dedups_existing(self) -> None:
        first = self._collect(fetcher=FakeFetcher(), apply=True)
        self.assertGreater(first.applied, 0)
        with open_session(self.db) as session:
            count = session.query(Paper).count()
            self.assertEqual(count, first.applied)
            self.assertTrue(all(paper.pool_only for paper in session.query(Paper).all()))
            self.assertGreater(session.query(Keyword).count(), 0)
            self.assertGreater(session.query(PaperKeyword).count(), 0)
            for paper in session.query(Paper).all():
                tags = json.loads(paper.tags_json)
                links = session.query(PaperKeyword).filter_by(paper_id=paper.id).all()
                normalized = {
                    session.get(Keyword, link.keyword_id).normalized for link in links
                }
                self.assertTrue({tag.strip().lower() for tag in tags}.issubset(normalized))
        from dailypaper.store import ensure_daily_recommendation, set_feedback

        recommendation = ensure_daily_recommendation(first.collected_date, db_path=self.db)
        self.assertTrue(recommendation["created"])
        self.assertGreater(len(recommendation["recommendedIds"]), 0)
        set_feedback(recommendation["recommendedIds"][0], 5, self.db)

        second = self._collect(fetcher=FakeFetcher(), apply=True)
        self.assertEqual(second.applied, 0)
        with open_session(self.db) as session:
            self.assertEqual(session.query(Paper).count(), count)

    def test_single_source_failure_is_isolated(self) -> None:
        report = self._collect(fetcher=FakeFetcher(fail_epmc=True), dry_run=True)
        by_name = {source.source: source for source in report.sources}
        self.assertFalse(by_name["europepmc"].ok)
        self.assertTrue(by_name["pubmed"].ok)
        self.assertGreater(len(report.new_candidates), 0)

class CollectorApiTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.db = Path(self.tmp.name) / "test.db"
        init_db(self.db)

    def tearDown(self) -> None:
        from dailypaper.db import dispose_engine
        dispose_engine(self.db)
        self.tmp.cleanup()

    def test_status_and_journal_endpoints(self) -> None:
        from unittest.mock import patch
        from dailypaper.api import create_app
        from dailypaper.collector import state as collector_state
        from fastapi.testclient import TestClient

        journal_file = Path(self.tmp.name) / "journals.json"
        orig_load = collector_state.load_journal_selection
        orig_save = collector_state.save_journal_selection
        with patch.object(collector_state, "_journals_path", lambda: journal_file), \
             patch.object(collector_state, "load_journal_selection", lambda p=None: orig_load(journal_file)), \
             patch.object(collector_state, "save_journal_selection", lambda j, p=None: orig_save(j, journal_file)):
            client = TestClient(create_app(self.db))
            status = client.get("/api/collect/status").json()
            self.assertTrue(status["ok"])
            self.assertIn("scheduledHour", status)

            journals = client.get("/api/collect/journals").json()
            self.assertEqual(len(journals["available"]), 77)
            self.assertEqual(journals["selected"], journals["available"])

            saved = client.post("/api/collect/journals", json={"journals": ["Nature Methods", "Cell Genomics"]}).json()
            self.assertEqual(saved["selected"], ["Nature Methods", "Cell Genomics"])
            current = client.get("/api/collect/journals").json()
            self.assertEqual(current["selected"], ["Nature Methods", "Cell Genomics"])

            bad = client.post("/api/collect/journals", json={"journals": ["Fake Journal"]})
            self.assertEqual(bad.status_code, 400)

    def test_manual_trigger_and_conflict(self) -> None:
        from dailypaper.api import create_app
        from fastapi.testclient import TestClient

        with TestClient(create_app(self.db)) as client:
            manager = client.app.state.collector_manager
            # Block collections by holding the lock to test the 409 path.
            with manager._lock:
                conflict = client.post("/api/collect/run", json={"apply": False})
                self.assertEqual(conflict.status_code, 409)
            bad_source = client.post("/api/collect/run", json={"apply": False, "source": "bogus"})
            self.assertEqual(bad_source.status_code, 400)


class AbstractRepairTests(unittest.TestCase):
    def setUp(self) -> None:
        from tests.factories import seed_test_database

        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.db = Path(self.tmp.name) / "test.db"
        seed_test_database(self.db)
        self.addCleanup(dispose_engine, self.db)

    def test_startup_repair_cleans_stored_abstracts_and_translations_idempotently(self) -> None:
        from fastapi.testclient import TestClient
        from sqlalchemy import select

        from dailypaper import store
        from dailypaper.api import create_app
        from dailypaper.db import Paper

        with open_session(self.db) as session:
            paper = session.scalars(select(Paper).order_by(Paper.position)).first()
            self.assertIsNotNone(paper)
            paper_id = paper.id
            paper.abstract = "Finding<sup>1-3</sup> &amp; method."
            paper.abstract_zh = "发现<sup>1-3</sup> &amp; 方法。"
            paper.translated_at = "2026-12-19T00:00:00Z"
            paper.translation_model = "model-x"
            paper.method = "existing method"
            session.commit()

        with TestClient(create_app(self.db)):
            pass

        with open_session(self.db) as session:
            paper = session.get(Paper, paper_id)
            self.assertEqual(paper.abstract, "Finding1-3 & method.")
            self.assertEqual(paper.abstract_zh, "发现1-3 & 方法。")
            self.assertEqual(paper.translated_at, "2026-12-19T00:00:00Z")
            self.assertEqual(paper.translation_model, "model-x")
            self.assertEqual(paper.method, "existing method")

        self.assertEqual(store.repair_abstract_markup(self.db), 0)
        self.assertEqual(store.repair_abstract_markup(self.db), 0)


if __name__ == "__main__":
    unittest.main()
