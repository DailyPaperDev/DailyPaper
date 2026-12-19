"""DP-010 tests: multiple collection times and data-directory migration."""

from __future__ import annotations

import datetime as dt
import json
import os
import tempfile
import threading
import time
import unittest
from pathlib import Path
from unittest.mock import patch

from fastapi.testclient import TestClient
from sqlalchemy import select

from dailypaper import paths, pdfstore
from dailypaper.api import create_app
from dailypaper.collector import scheduler as scheduler_module
from dailypaper.collector.config import (
    load_config,
    normalize_schedule_times,
    save_schedule_config,
    schedule_times_from_config,
)
from dailypaper.db import Favorite, Feedback, LocalPdf, Paper, dispose_engine, init_db, open_session
from tests.factories import seed_test_database

PDF_BODY = b"%PDF-1.4\n" + b"x" * 180 + b"\n%%EOF\n"
SHANGHAI = dt.timezone(dt.timedelta(hours=8))


def _utc_z(local: dt.datetime) -> str:
    return local.astimezone(dt.timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z")


class ScheduleConfigTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.data_dir = self.root / "data"
        env = patch.dict(os.environ, {
            paths.ENV_DATA_DIR: str(self.data_dir),
            paths.ENV_CONFIG: "",
            paths.ENV_DB_PATH: "",
            paths.ENV_PDF_DIR: "",
        })
        env.start()
        self.addCleanup(env.stop)

    def test_normalize_and_legacy_fallback(self) -> None:
        self.assertEqual(
            normalize_schedule_times(["18:30", "6:05", "06:05"]),
            ["06:05", "18:30"],
        )
        self.assertEqual(schedule_times_from_config({"hour": 9}), ["09:00"])
        self.assertEqual(schedule_times_from_config({"times": ["21:00", "7:15"]}), ["07:15", "21:00"])
        self.assertEqual(schedule_times_from_config({"times": ["bad"], "hour": 8}), ["08:00"])
        for invalid in ([], ["25:00"], ["12:60"], ["noon"], ["06:00", "bad"]):
            with self.assertRaises(ValueError):
                normalize_schedule_times(invalid)
        with self.assertRaises(ValueError):
            normalize_schedule_times([f"{hour:02d}:00" for hour in range(24)])

    def test_save_schedule_persists_to_local_config(self) -> None:
        saved = save_schedule_config(["18:30", "6:30"], True)
        self.assertEqual(saved, {"enabled": True, "times": ["06:30", "18:30"], "hour": 6})
        config_file = self.data_dir / "config" / "collector.json"
        self.assertTrue(config_file.is_file())
        stored = json.loads(config_file.read_text(encoding="utf-8"))
        self.assertEqual(stored["schedule"]["times"], ["06:30", "18:30"])
        self.assertEqual(stored["schedule"]["enabled"], True)
        self.assertTrue(stored["keywords"])
        loaded = load_config()
        self.assertEqual(loaded.schedule["times"], ["06:30", "18:30"])
        self.assertEqual(loaded.schedule["hour"], 6)
        with self.assertRaises(ValueError):
            save_schedule_config(["bad"])
        after = json.loads(config_file.read_text(encoding="utf-8"))
        self.assertEqual(after["schedule"]["times"], ["06:30", "18:30"])


class SchedulerScheduleTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.data_dir = self.root / "data"
        self.data_dir.mkdir()
        env = patch.dict(os.environ, {
            paths.ENV_DATA_DIR: str(self.data_dir),
            paths.ENV_CONFIG: "",
            paths.ENV_DB_PATH: "",
            paths.ENV_PDF_DIR: "",
        })
        env.start()
        self.addCleanup(env.stop)
        self.db = self.data_dir / "radar.db"
        init_db(self.db)
        self.addCleanup(dispose_engine, self.db)
        self.manager = scheduler_module.CollectorManager(load_config(), db_path=self.db)
        self.manager.update_schedule(["18:00", "06:00"], True)

    def _local(self, hour: int, minute: int) -> dt.datetime:
        return dt.datetime(2026, 12, 19, hour, minute, tzinfo=SHANGHAI)

    def test_multiple_daily_slots_trigger_without_duplicates(self) -> None:
        morning_after = self._local(6, 5)
        with patch.object(scheduler_module, "load_state", return_value={"lastRunAt": _utc_z(self._local(5, 55))}):
            with patch.object(scheduler_module, "_shanghai_now", return_value=morning_after):
                self.assertTrue(self.manager._due())
        with patch.object(scheduler_module, "load_state", return_value={"lastRunAt": _utc_z(self._local(6, 1))}):
            with patch.object(scheduler_module, "_shanghai_now", return_value=morning_after):
                self.assertFalse(self.manager._due())
        evening_after = self._local(18, 5)
        with patch.object(scheduler_module, "load_state", return_value={"lastRunAt": _utc_z(self._local(6, 1))}):
            with patch.object(scheduler_module, "_shanghai_now", return_value=evening_after):
                self.assertTrue(self.manager._due())
        with patch.object(scheduler_module, "load_state", return_value={"lastRunAt": _utc_z(self._local(18, 2))}):
            with patch.object(scheduler_module, "_shanghai_now", return_value=evening_after):
                self.assertFalse(self.manager._due())
        self.manager._last_scheduled_slot = ("2026-12-19", 18 * 60)
        with patch.object(scheduler_module, "load_state", return_value={"lastRunAt": None}):
            with patch.object(scheduler_module, "_shanghai_now", return_value=evening_after):
                self.assertFalse(self.manager._due())

    def test_next_run_uses_sorted_times_and_disabled_flag(self) -> None:
        with patch.object(scheduler_module, "_shanghai_now", return_value=self._local(7, 0)):
            self.assertEqual(self.manager._next_run_at(), "2026-12-19T18:00:00+08:00")
        with patch.object(scheduler_module, "_shanghai_now", return_value=self._local(19, 0)):
            self.assertEqual(self.manager._next_run_at(), "2026-12-20T06:00:00+08:00")
        self.manager.update_schedule(["06:00", "18:00"], False)
        self.assertFalse(self.manager.enabled)
        with patch.object(scheduler_module, "load_state", return_value={"lastRunAt": None}):
            with patch.object(scheduler_module, "_shanghai_now", return_value=self._local(18, 30)):
                self.assertFalse(self.manager._due())


class ScheduleApiTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.data_dir = self.root / "data"
        self.data_dir.mkdir()
        env = patch.dict(os.environ, {
            paths.ENV_DATA_DIR: str(self.data_dir),
            paths.ENV_CONFIG: "",
            paths.ENV_DB_PATH: "",
            paths.ENV_PDF_DIR: "",
        })
        env.start()
        self.addCleanup(env.stop)
        self.db = self.data_dir / "radar.db"
        self.addCleanup(dispose_engine, self.db)

    def test_schedule_endpoints_validate_and_persist_times(self) -> None:
        app = create_app(self.db)
        with TestClient(app) as client:
            initial = client.get("/api/collect/schedule").json()
            self.assertEqual(initial["times"], ["06:00"])
            self.assertTrue(initial["enabled"])
            self.assertTrue(initial["nextRunAt"])

            response = client.post(
                "/api/collect/schedule",
                json={"times": ["18:30", "06:00", "6:00"], "enabled": True},
            )
            self.assertEqual(response.status_code, 200, response.text)
            saved = response.json()
            self.assertEqual(saved["times"], ["06:00", "18:30"])
            self.assertTrue(saved["enabled"])
            self.assertEqual(client.get("/api/collect/status").json()["schedule"]["times"], ["06:00", "18:30"])

            config_file = self.data_dir / "config" / "collector.json"
            stored = json.loads(config_file.read_text(encoding="utf-8"))
            self.assertEqual(stored["schedule"]["times"], ["06:00", "18:30"])

            disabled = client.post(
                "/api/collect/schedule",
                json={"times": ["12:00"], "enabled": False},
            ).json()
            self.assertFalse(disabled["enabled"])
            self.assertEqual(disabled["times"], ["12:00"])

            for bad in ("", "24:00", "12:60", "bad"):
                invalid = client.post("/api/collect/schedule", json={"times": [bad]})
                self.assertEqual(invalid.status_code, 400, bad)
            self.assertEqual(client.post("/api/collect/schedule", json={"times": []}).status_code, 400)
            too_many = [f"{hour:02d}:00" for hour in range(24)]
            self.assertEqual(client.post("/api/collect/schedule", json={"times": too_many}).status_code, 400)


class DataMigrationApiTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.data_dir = self.root / "current-data"
        self.data_dir.mkdir()
        env = patch.dict(os.environ, {
            paths.ENV_DATA_DIR: str(self.data_dir),
            paths.ENV_CONFIG: "",
            paths.ENV_DB_PATH: "",
            paths.ENV_PDF_DIR: "",
        })
        env.start()
        self.addCleanup(env.stop)
        self.db = self.data_dir / "radar.db"
        self.pdf_dir = self.data_dir / "pdfs"
        self.pdf_dir.mkdir()
        seed_test_database(self.db)
        self.target = self.root / "moved-data"
        with open_session(self.db) as session:
            self.paper_id = session.scalars(select(Paper)).first().id
            session.add(Feedback(paper_id=self.paper_id, rating=5, updated_at="2026-12-18T00:00:00Z"))
            session.add(Favorite(
                paper_id=self.paper_id, folder="待精读", note="迁移前的笔记",
                created_at="2026-12-18T00:00:00Z", updated_at="2026-12-18T00:00:00Z",
            ))
            session.commit()
        self.file_name = pdfstore.safe_file_name(self.paper_id)
        (self.pdf_dir / self.file_name).write_bytes(PDF_BODY)
        with open_session(self.db) as session:
            session.add(LocalPdf(
                paper_id=self.paper_id, file_name=self.file_name,
                source_url="https://example.org/open.pdf", downloaded_at="2026-12-18T00:00:00Z",
                size_bytes=len(PDF_BODY), status="ready",
            ))
            session.commit()
        save_schedule_config(["06:00", "18:00"], True)
        from dailypaper.collector.state import save_journal_selection

        save_journal_selection(["Nature Methods"], self.data_dir / "collector-journals.json")
        (self.data_dir / "collector-state.json").write_text(
            json.dumps({"version": 1, "lastRunAt": "2026-12-18T00:00:00Z", "runs": [], "seenKeys": ["doi:test"]}),
            encoding="utf-8",
        )
        self.addCleanup(self._dispose, self.db)
        self.addCleanup(self._dispose, self.target / "radar.db")

    @staticmethod
    def _dispose(path: Path) -> None:
        if path.exists():
            dispose_engine(path)

    @staticmethod
    def _wait_migration(client: TestClient, timeout: float = 5.0) -> dict:
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            state = client.get("/api/paths/migrate/status").json()
            if not state["running"]:
                return state
            time.sleep(0.02)
        raise AssertionError("migration did not finish in time")

    def test_migrate_data_dir_endpoint_copies_data_and_switches_live(self) -> None:
        app = create_app(self.db)
        with TestClient(app) as client:
            self.assertEqual(client.get("/api/paths").json()["dataDir"], str(self.data_dir.resolve()))
            response = client.post("/api/paths/migrate", json={"dataDir": str(self.target)})
            self.assertEqual(response.status_code, 200, response.text)
            started = response.json()
            self.assertIn("progress", started)
            self.assertGreaterEqual(started["progress"]["percent"], 2)
            state = self._wait_migration(client)
            self.assertIsNone(state["error"])
            self.assertEqual(state["progress"]["stage"], "done")
            self.assertEqual(state["progress"]["percent"], 100)
            body = state["result"]
            self.assertTrue(body["changed"])
            self.assertEqual(body["dataDir"], str(self.target.resolve()))
            self.assertTrue(body["report"]["verified"])
            self.assertEqual(body["dbPath"], str((self.target / "radar.db").resolve()))
            self.assertEqual(body["pdfDir"], str((self.target / "pdfs").resolve()))

            self.assertTrue((self.target / "radar.db").is_file())
            self.assertTrue((self.target / "paths.json").is_file())
            self.assertTrue((self.target / "config" / "collector.json").is_file())
            self.assertTrue((self.target / "collector-journals.json").is_file())
            self.assertTrue((self.target / "collector-state.json").is_file())
            self.assertEqual((self.target / "pdfs" / self.file_name).read_bytes(), PDF_BODY)

            data = client.get("/api/data").json()
            self.assertEqual(data["summary"]["paperCount"], 100)
            self.assertEqual(data["db"]["path"], str((self.target / "radar.db").resolve()))
            favorites = client.get("/api/favorites/page?showHidden=true&pageSize=100").json()
            self.assertEqual(favorites["ratings"][self.paper_id], 5)
            self.assertEqual(favorites["favorites"][0]["note"], "迁移前的笔记")
            pdf_response = client.get(f"/api/papers/{self.paper_id}/pdf")
            self.assertEqual(pdf_response.status_code, 200)
            self.assertEqual(pdf_response.content, PDF_BODY)
            self.assertEqual(client.get("/api/paths").json()["dataDir"], str(self.target.resolve()))
            self.assertEqual(client.get("/api/collect/schedule").json()["times"], ["06:00", "18:00"])
            journals = client.get("/api/collect/journals").json()
            self.assertEqual(journals["selected"], ["Nature Methods"])

            # Old directory is retained as a rollback copy.
            self.assertTrue(self.db.is_file())
            self.assertEqual((self.pdf_dir / self.file_name).read_bytes(), PDF_BODY)

    def test_migration_reports_progress_and_blocks_concurrent_actions(self) -> None:
        real_migrate = __import__("dailypaper.migration", fromlist=["migrate_data_dir"]).migrate_data_dir
        started = threading.Event()
        release = threading.Event()
        seen: list[tuple[str, int, str]] = []

        def slow_migrate(*args, **kwargs):
            progress = kwargs.get("progress")
            if progress is not None:
                progress("pending", 20, "等待磁盘写入…")
            started.set()
            if not release.wait(5):
                raise AssertionError("release timeout")
            result = real_migrate(*args, **kwargs)
            seen.append(("done", 100, "ok"))
            return result

        app = create_app(self.db)
        with patch("dailypaper.api.migration.migrate_data_dir", side_effect=slow_migrate):
            with TestClient(app) as client:
                response = client.post("/api/paths/migrate", json={"dataDir": str(self.target)})
                self.assertEqual(response.status_code, 200, response.text)
                self.assertTrue(started.wait(2))
                live = client.get("/api/paths/migrate/status").json()
                self.assertTrue(live["running"])
                self.assertEqual(live["progress"]["message"], "等待磁盘写入…")
                self.assertGreaterEqual(live["progress"]["percent"], 20)
                conflict = client.post("/api/paths/migrate", json={"dataDir": str(self.root / "second")})
                self.assertEqual(conflict.status_code, 409)
                collect = client.post("/api/collect/run", json={"apply": False})
                self.assertEqual(collect.status_code, 409)
                release.set()
                final = self._wait_migration(client)
                self.assertIsNone(final["error"])
                self.assertTrue(final["result"]["changed"])
                self.assertEqual(final["progress"]["percent"], 100)
                self.assertEqual(final["progress"]["message"], "迁移完成")
                self.assertEqual([item[1] for item in seen], [100])

    def test_real_migration_reports_stage_progress(self) -> None:
        stages: list[tuple[str, int, str]] = []
        target = self.root / "progress-target"
        report = __import__("dailypaper.migration", fromlist=["migrate_data_dir"]).migrate_data_dir(
            self.db,
            self.pdf_dir,
            self.data_dir,
            str(target),
            progress=lambda stage, percent, message: stages.append((stage, percent, message)),
        )
        self.assertTrue(report["verified"])
        names = [stage for stage, _, _ in stages]
        for expected in ("prepare", "database", "pdfs", "config", "switch", "finalize"):
            self.assertIn(expected, names)
        percents = [percent for _, percent, _ in stages]
        self.assertEqual(percents, sorted(percents))
        self.assertEqual(percents[-1], 99)

    def test_invalid_targets_are_rejected_without_touching_source(self) -> None:
        app = create_app(self.db)
        with TestClient(app) as client:
            occupied = self.root / "occupied"
            occupied.mkdir()
            (occupied / "keep.txt").write_text("keep", encoding="utf-8")
            nested = self.data_dir / "nested"
            cases = [
                ("", 400),
                ("relative/data", 400),
                (str(self.data_dir), 400),
                (str(nested), 400),
                (str(occupied), 400),
            ]
            for value, expected in cases:
                response = client.post("/api/paths/migrate", json={"dataDir": value})
                self.assertEqual(response.status_code, expected, f"{value!r}: {response.text}")
            self.assertEqual((occupied / "keep.txt").read_text(encoding="utf-8"), "keep")
            self.assertFalse(nested.exists())
            self.assertEqual(client.get("/api/data").json()["db"]["path"], str(self.db.resolve()))

            with patch.dict(os.environ, {paths.ENV_DB_PATH: str(self.root / "override.db")}):
                env_response = client.post("/api/paths/migrate", json={"dataDir": str(self.target)})
                self.assertEqual(env_response.status_code, 400)
            self.assertFalse((self.target / "radar.db").exists())

            client.app.state.collector_manager._running = True
            busy = client.post("/api/paths/migrate", json={"dataDir": str(self.target)})
            self.assertEqual(busy.status_code, 409)
            client.app.state.collector_manager._running = False
            self.assertFalse(self.target.exists())


if __name__ == "__main__":
    unittest.main()
