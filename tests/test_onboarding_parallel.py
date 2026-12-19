"""DP-009 tests: onboarding setup, parallel collection and progress reporting."""

from __future__ import annotations

import os
import tempfile
import threading
import time
import unittest
from pathlib import Path
from typing import Any
from unittest.mock import patch

from fastapi.testclient import TestClient

from dailypaper import paths
from dailypaper.api import create_app
from dailypaper.collector.config import load_config
from dailypaper.collector.models import ProviderReport, RunReport
from dailypaper.collector.progress import CollectionProgress
from dailypaper.collector.providers import PubMedProvider
from dailypaper.collector.scheduler import CollectorManager
from dailypaper.collector.service import _collect_from_providers, collect
from dailypaper.db import dispose_engine, init_db
from tests.factories import seed_test_database

FIXTURES = Path(__file__).resolve().parent / "fixtures"


class FakeCollectorFetcher:
    def __init__(self, **kwargs: Any) -> None:
        self.urls: list[str] = []
        self.fail_pubmed = bool(kwargs.get("fail_pubmed"))

    def json(self, url: str) -> Any:
        import json

        self.urls.append(url)
        if "europepmc" in url:
            return json.loads((FIXTURES / "europepmc_search.json").read_text(encoding="utf-8"))
        if "esearch" in url:
            return {"esearchresult": {"idlist": ["40123456", "40123458"]}}
        raise AssertionError(url)

    def text(self, url: str) -> str:
        self.urls.append(url)
        return (FIXTURES / "pubmed_efetch.xml").read_text(encoding="utf-8")


class OnboardingApiTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.current = self.root / "current-data"
        self.current.mkdir()
        self.target = self.root / "chosen-data"
        self.db = self.current / "radar.db"
        env = patch.dict(os.environ, {
            paths.ENV_DATA_DIR: str(self.current),
            paths.ENV_CONFIG: "",
            paths.ENV_DB_PATH: "",
            paths.ENV_PDF_DIR: "",
        })
        env.start()
        self.addCleanup(env.stop)
        self.addCleanup(dispose_engine, self.db)
        self.addCleanup(dispose_engine, self.target / "radar.db")

    def test_first_run_status_switches_empty_data_dir_and_completes(self) -> None:
        app = create_app(self.db)
        with TestClient(app) as client:
            status = client.get("/api/setup/status").json()
            self.assertTrue(status["ok"])
            self.assertTrue(status["firstRun"])
            self.assertFalse(status["hasPapers"])
            self.assertEqual(status["dataDir"], str(self.current.resolve()))
            self.assertEqual(len(status["journals"]["available"]), 77)
            self.assertEqual(status["journals"]["selected"], status["journals"]["available"])
            self.assertIn("Nature Methods", status["journals"]["groups"]["core"])
            self.assertIn("Cell Genomics", status["journals"]["groups"]["extended"])

            moved = client.post("/api/setup/data-dir", json={"dataDir": str(self.target)})
            self.assertEqual(moved.status_code, 200, moved.text)
            body = moved.json()
            self.assertTrue(body["changed"])
            self.assertEqual(body["dataDir"], str(self.target.resolve()))
            self.assertEqual(body["dbPath"], str((self.target / "radar.db").resolve()))
            self.assertTrue((self.target / "radar.db").is_file())
            self.assertTrue((self.target / "paths.json").is_file())
            self.assertTrue((self.target / "config" / "collector.json").is_file())
            self.assertEqual(client.get("/api/data").json()["db"]["path"], str((self.target / "radar.db").resolve()))
            self.assertEqual(client.get("/api/paths").json()["dataDir"], str(self.target.resolve()))

            journals = client.get("/api/collect/journals").json()
            self.assertIn("groups", journals)
            self.assertEqual(len(journals["groups"]["core"]), 12)

            done = client.post("/api/setup/complete", json={"skipped": False})
            self.assertEqual(done.status_code, 200)
            final = done.json()
            self.assertTrue(final["onboardingCompleted"])
            self.assertFalse(final["firstRun"])
            self.assertFalse(final["onboardingSkipped"])

    def test_skipped_onboarding_does_not_reappear(self) -> None:
        app = create_app(self.db)
        with TestClient(app) as client:
            skipped = client.post("/api/setup/complete", json={"skipped": True}).json()
            self.assertTrue(skipped["onboardingCompleted"])
            self.assertTrue(skipped["onboardingSkipped"])
            self.assertFalse(skipped["firstRun"])
            status = client.get("/api/setup/status").json()
            self.assertFalse(status["firstRun"])

    def test_data_dir_switch_refuses_installation_with_reader_data(self) -> None:
        seed_test_database(self.db)
        app = create_app(self.db)
        with TestClient(app) as client:
            status = client.get("/api/setup/status").json()
            self.assertFalse(status["firstRun"])
            refused = client.post("/api/setup/data-dir", json={"dataDir": str(self.target)})
            self.assertEqual(refused.status_code, 400)
            self.assertIn("migrate", refused.json()["error"])
            self.assertFalse((self.target / "radar.db").exists())
            self.assertEqual(client.get("/api/data").json()["summary"]["paperCount"], 100)

    def test_data_dir_rejects_relative_path_and_existing_database(self) -> None:
        app = create_app(self.db)
        with TestClient(app) as client:
            relative = client.post("/api/setup/data-dir", json={"dataDir": "relative/data"})
            self.assertEqual(relative.status_code, 400)
            self.target.mkdir()
            (self.target / "radar.db").write_bytes(b"existing")
            existing = client.post("/api/setup/data-dir", json={"dataDir": str(self.target)})
            self.assertEqual(existing.status_code, 400)
            self.assertEqual((self.target / "radar.db").read_bytes(), b"existing")


class ParallelCollectionTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.db = self.root / "test.db"
        init_db(self.db)
        self.addCleanup(dispose_engine, self.db)
        self.state_path = self.root / "state.json"
        self.staging_path = self.root / "staging.json"

    def test_providers_run_concurrently_and_report_progress(self) -> None:
        barrier = threading.Barrier(2)

        class BarrierProvider:
            def __init__(self, name: str) -> None:
                self.name = name

            def collect(self, *, since: str, until: str, limit: int, collected_date: str,
                        progress: CollectionProgress | None = None) -> ProviderReport:
                if progress is not None:
                    progress.begin_source(self.name)
                    progress.update_source(self.name, percent=50, message="halfway")
                barrier.wait(timeout=2)
                return ProviderReport(source=self.name, raw_hits=1)

        progress = CollectionProgress()
        providers = [BarrierProvider("europepmc"), BarrierProvider("pubmed")]
        reports = _collect_from_providers(
            providers,  # type: ignore[arg-type]
            since="2026-12-01", until="2026-12-18", limit=5, collected_date="2026-12-18",
            progress=progress,
        )
        self.assertEqual([report.source for report in reports], ["europepmc", "pubmed"])
        self.assertTrue(all(report.ok for report in reports))
        snapshot = progress.snapshot()
        self.assertEqual(snapshot["stage"], "collecting")
        self.assertEqual([source["status"] for source in snapshot["sources"]], ["done", "done"])
        self.assertEqual(snapshot["percent"], 85)

    def test_full_collection_progress_reaches_done_with_source_statuses(self) -> None:
        progress = CollectionProgress()
        report = collect(
            db_path=self.db,
            fetcher=FakeCollectorFetcher(),  # type: ignore[arg-type]
            state_path=self.state_path,
            staging_path=self.staging_path,
            dry_run=True,
            progress=progress,
        )
        self.assertGreater(len(report.new_candidates), 0)
        snapshot = progress.snapshot()
        self.assertFalse(snapshot["active"])
        self.assertEqual(snapshot["stage"], "done")
        self.assertEqual(snapshot["percent"], 100)
        self.assertEqual({source["status"] for source in snapshot["sources"]}, {"done"})

    def test_pubmed_batches_fetch_concurrently(self) -> None:
        barrier = threading.Barrier(2)
        xml = (FIXTURES / "pubmed_efetch.xml").read_text(encoding="utf-8")

        class ParallelFetcher:
            def json(self, url: str) -> Any:
                return {"esearchresult": {"idlist": ["40123456", "40123458"]}}

            def text(self, url: str) -> str:
                barrier.wait(timeout=2)
                return xml

        provider = PubMedProvider(load_config(), ParallelFetcher())  # type: ignore[arg-type]
        provider.batch_size = 1
        report = provider.collect(
            since="2026-12-01", until="2026-12-18", limit=2, collected_date="2026-12-18",
        )
        self.assertEqual(report.requests, 3)
        self.assertEqual(report.raw_hits, 2)
        self.assertEqual(len(report.candidates), 2)

    def test_scheduler_status_exposes_live_progress(self) -> None:
        env = patch.dict(os.environ, {
            paths.ENV_DATA_DIR: str(self.root),
            paths.ENV_CONFIG: "",
            paths.ENV_DB_PATH: "",
            paths.ENV_PDF_DIR: "",
        })
        env.start()
        self.addCleanup(env.stop)
        manager = CollectorManager(load_config(), db_path=self.db)
        started = threading.Event()
        release = threading.Event()

        def fake_collect(*, progress: CollectionProgress, **kwargs: Any) -> RunReport:
            progress.set_sources(["europepmc", "pubmed"])
            progress.begin_source("europepmc")
            progress.update_source("europepmc", percent=50, message="正在抓取 Europe PMC")
            started.set()
            release.wait(timeout=2)
            report = RunReport(dry_run=False, since="2026-12-01", until="2026-12-18", collected_date="2026-12-18")
            progress.finish_source("europepmc", ProviderReport(source="europepmc", raw_hits=2))
            progress.set_stage("deduplicating", "正在去重", percent=90)
            progress.complete()
            return report

        with patch("dailypaper.collector.scheduler.collect", side_effect=fake_collect):
            result = manager.trigger(apply=True)
            self.assertTrue(result["ok"])
            self.assertTrue(started.wait(timeout=2))
            live = manager.status()
            self.assertTrue(live["running"])
            self.assertIsNotNone(live["progress"])
            self.assertEqual(live["progress"]["sources"][0]["message"], "正在抓取 Europe PMC")
            self.assertGreater(live["progress"]["percent"], 0)
            release.set()
            for _ in range(100):
                status = manager.status()
                if not status["running"]:
                    break
                time.sleep(0.02)
            self.assertFalse(status["running"])
            self.assertFalse(status["progress"]["active"])
            self.assertEqual(status["progress"]["stage"], "done")


if __name__ == "__main__":
    unittest.main()
