"""Offline collector tests: normalization, dedup, retry, isolation and apply."""

from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path
from typing import Any

from dailypaper import content
from dailypaper.collector.config import CollectorConfig, load_config
from dailypaper.collector.http import CollectorHTTPError, fetch_json, fetch_raw
from dailypaper.collector.models import CollectedPaper
from dailypaper.collector.normalize import (
    auto_tags,
    dedup_keys,
    make_paper_id,
    normalize_doi,
    normalize_title,
    parse_pubmed_date,
)
from dailypaper.collector.providers import EuropePmcProvider, PubMedProvider
from dailypaper.collector.service import collect, content_keys, deduplicate, resolve_window
from dailypaper.collector.state import load_state
from dailypaper.config import CONTENT_PATH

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


class ProviderTests(unittest.TestCase):
    def setUp(self) -> None:
        self.config = load_config()

    def test_europepmc_maps_tracked_journals_and_tags(self) -> None:
        fetcher = FakeFetcher()
        provider = EuropePmcProvider(self.config, fetcher)  # type: ignore[arg-type]
        report = provider.collect(since="2026-12-01", until="2026-12-18", limit=25, collected_date="2026-12-18")
        self.assertEqual(report.requests, 1)
        self.assertEqual(report.raw_hits, 2)
        self.assertEqual(len(report.candidates), 2)
        first = report.candidates[0]
        self.assertEqual(first.journal, "Nucleic Acids Research")
        self.assertEqual(first.journal_group, self.config.tracked_journals["Nucleic Acids Research"])
        self.assertEqual(first.doi, "10.1093/nar/gkag9001")
        self.assertIn("长读长", first.tags)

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
        provider = EuropePmcProvider(self.config, fetcher)  # type: ignore[arg-type]
        report = provider.collect(since="2026-12-01", until="2026-12-18", limit=3, collected_date="2026-12-18")
        self.assertEqual(report.requests, 2)
        self.assertEqual(len(report.candidates), 2)


class ServiceTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.content_path = self.root / "papers.json"
        self.state_path = self.root / "collector-state.json"
        self.staging_path = self.root / "staging.json"
        self.data = json.loads(CONTENT_PATH.read_text(encoding="utf-8"))
        self.content_path.write_text(json.dumps(self.data, ensure_ascii=False), encoding="utf-8")

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def _collect(self, **kwargs: Any):
        return collect(
            content_data=json.loads(self.content_path.read_text(encoding="utf-8")),
            fetcher=kwargs.pop("fetcher"),
            content_path=self.content_path,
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

    def test_apply_adds_new_journals_to_tracked_set(self) -> None:
        # A journal outside the original papers.json set gets added so validation passes.
        config = load_config()
        selected = ["Cell Genomics"]
        self.assertIn("Cell Genomics", config.all_journals)
        report = self._collect(fetcher=FakeFetcher(), apply=True, journals=selected)
        merged = json.loads(self.content_path.read_text(encoding="utf-8"))
        content.validate(merged)
        self.assertIn("Cell Genomics", set(merged["journals"]["core"]) | set(merged["journals"]["extended"]))

    def test_resolve_window_defaults_to_latest_run(self) -> None:
        since, until, collected = resolve_window(
            since=None, until=None, collected_date=None,
            content_data=self.data, config=load_config(),
        )
        self.assertEqual(until, "2026-12-18")
        self.assertEqual(since, "2026-12-11")

    def test_dry_run_does_not_modify_content_or_db(self) -> None:
        before = self.content_path.read_text(encoding="utf-8")
        report = self._collect(fetcher=FakeFetcher())
        self.assertTrue(report.dry_run)
        self.assertTrue(self.staging_path.exists())
        self.assertEqual(self.content_path.read_text(encoding="utf-8"), before)
        self.assertGreater(len(report.new_candidates), 0)
        state = load_state(self.state_path)
        self.assertIsNotNone(state["lastRunAt"])

    def test_apply_is_idempotent_and_dedups_existing(self) -> None:
        first = self._collect(fetcher=FakeFetcher(), apply=True)
        self.assertGreater(first.applied, 0)
        after_first = json.loads(self.content_path.read_text(encoding="utf-8"))
        content.validate(after_first)
        pool_ids = {entry["id"] for entry in after_first["pool"]}
        self.assertEqual(len(pool_ids), len(after_first["pool"]))

        second = self._collect(fetcher=FakeFetcher(), apply=True)
        self.assertEqual(second.applied, 0)
        self.assertEqual(len(json.loads(self.content_path.read_text(encoding="utf-8"))["pool"]), len(after_first["pool"]))

    def test_single_source_failure_is_isolated(self) -> None:
        report = self._collect(fetcher=FakeFetcher(fail_epmc=True), dry_run=True)
        by_name = {source.source: source for source in report.sources}
        self.assertFalse(by_name["europepmc"].ok)
        self.assertTrue(by_name["pubmed"].ok)
        self.assertGreater(len(report.new_candidates), 0)

    def test_dedup_against_content_keys(self) -> None:
        keys = content_keys(self.data)
        self.assertIn("doi:10.1093/nar/gkag1089", keys)
        paper = CollectedPaper(
            id="pool-x", title="mV2G: a multiomic atlas for tissue-specific variant-to-gene prioritization.",
            doi="10.1093/nar/gkag1089", journal="Nucleic Acids Research", journal_group="extended",
            published="2026-11-02", abstract="x" * 100,
        )
        new, duplicates = deduplicate([paper], keys)
        self.assertEqual(new, [])
        self.assertEqual(duplicates, 1)


class CollectorApiTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.db = Path(self.tmp.name) / "test.db"
        content.sync_from_json(json.loads(CONTENT_PATH.read_text(encoding="utf-8")), self.db)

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
        with patch.object(collector_state, "JOURNALS_PATH", journal_file), \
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


if __name__ == "__main__":
    unittest.main()
