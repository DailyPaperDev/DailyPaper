"""Offline tests for AI provider migration, CRUD, masking and API endpoints."""

from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from fastapi.testclient import TestClient

from dailypaper import aiproviders as ap
from dailypaper import store
from dailypaper.ai import _classify
from dailypaper.api import create_app
from dailypaper.db import AppSetting, dispose_engine, open_session
from tests.factories import seed_test_database


class ProviderUnitTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.db = str(Path(self.tmp.name) / "test.db")
        seed_test_database(self.db)
        with open_session(self.db) as session:
            session.add(AppSetting(key=store.AI_SETTING_KEY, value="sk-legacy-9999"))
            session.commit()

    def tearDown(self) -> None:
        dispose_engine(self.db)
        self.tmp.cleanup()

    def _legacy_key(self) -> str | None:
        with open_session(self.db) as session:
            row = session.get(AppSetting, store.AI_SETTING_KEY)
            return row.value if row is not None else None

    def test_url_and_field_validation(self) -> None:
        self.assertEqual(ap.validate_url("  https://api.example.com/v1/ "), "https://api.example.com/v1")
        for bad in ("", "ftp://x.com", "https://", "http://" + "a" * 3000):
            with self.assertRaises(ap.ProviderError):
                ap.validate_url(bad)
        with self.assertRaises(ap.ProviderError):
            ap.validate_field("", "名称")
        with self.assertRaises(ap.ProviderError):
            ap.validate_provider_type("unknown")

    def test_mask_never_shows_full_key(self) -> None:
        self.assertEqual(ap.mask_key("sk-12345678"), "…5678")
        self.assertEqual(ap.mask_key(""), "")
        self.assertNotIn("1234", ap.mask_key("sk-12345678")[:2])

    def test_legacy_migration_preserves_key_and_is_idempotent(self) -> None:
        # setUp already seeded the legacy key.
        self.assertTrue(ap.migrate_legacy(self.db))
        # second call must not duplicate
        self.assertFalse(ap.migrate_legacy(self.db))
        providers = ap.list_providers(self.db)["providers"]
        self.assertEqual(len(providers), 1)
        active = ap.get_active(self.db)
        self.assertEqual(active["apiKey"], "sk-legacy-9999")
        self.assertEqual(active["model"], "deepseek-v4.1-flash")
        self.assertEqual(self._legacy_key(), "sk-legacy-9999")

    def test_crud_default_switch_and_delete_fallback(self) -> None:
        ap.migrate_legacy(self.db)
        created = ap.create_provider({
            "name": "OpenAI", "providerType": "openai-compatible",
            "baseUrl": "https://api.openai.com/v1", "model": "gpt-4o",
            "apiKey": "sk-new-1111", "isDefault": True,
        }, self.db)
        self.assertTrue(created["isDefault"])
        self.assertEqual(ap.get_active(self.db)["apiKey"], "sk-new-1111")
        self.assertEqual(self._legacy_key(), "sk-new-1111")

        # legacy provider no longer default; switching back keeps keys separate
        providers = ap.list_providers(self.db)["providers"]
        legacy = next(p for p in providers if p["name"] == "OpenCode Go")
        ap.set_default_provider(legacy["id"], self.db)
        self.assertEqual(ap.get_active(self.db)["apiKey"], "sk-legacy-9999")
        self.assertEqual(self._legacy_key(), "sk-legacy-9999")

        # updating apiKey empty keeps existing key
        ap.update_provider(created["id"], {"apiKey": ""}, self.db)
        self.assertEqual(ap.get_private(created["id"], self.db)["apiKey"], "sk-new-1111")
        ap.update_provider(created["id"], {"clearApiKey": True}, self.db)
        self.assertEqual(ap.get_private(created["id"], self.db)["apiKey"], "")

        # delete default falls back to remaining provider
        ap.delete_provider(legacy["id"], self.db)
        remaining = ap.list_providers(self.db)["providers"]
        self.assertEqual(len(remaining), 1)
        self.assertTrue(remaining[0]["isDefault"])

    def test_no_plaintext_key_in_public_view(self) -> None:
        ap.migrate_legacy(self.db)
        public = ap.list_providers(self.db)
        blob = json.dumps(public, ensure_ascii=False)
        self.assertNotIn("sk-legacy-9999", blob)
        self.assertIn("…", public["providers"][0]["apiKeyHint"])

    def test_error_classification_hides_details(self) -> None:
        cases = [
            (RuntimeError("401 invalid api key configured"), "key"),
            (ValueError("model gpt-x not found"), "model"),
            (ConnectionError("connect timeout to host"), "connection"),
            (RuntimeError("unknown boom"), "unknown"),
        ]
        for exc, category in cases:
            result = _classify(exc)
            self.assertEqual(result.category, category)
            self.assertNotIn("sk-", result.message)
            self.assertNotIn("http", result.message)


class ProviderApiTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.db = Path(self.tmp.name) / "test.db"
        seed_test_database(self.db)
        with open_session(self.db) as session:
            session.add(AppSetting(key=store.AI_SETTING_KEY, value="sk-legacy-9999"))
            session.commit()

    def tearDown(self) -> None:
        dispose_engine(self.db)
        self.tmp.cleanup()

    def test_provider_endpoints_and_no_plaintext(self) -> None:
        with TestClient(create_app(self.db)) as client:
            settings = client.get("/api/ai/settings").json()
            self.assertTrue(settings["ok"])
            self.assertEqual(len(settings["providers"]), 1)
            blob = json.dumps(settings, ensure_ascii=False)
            self.assertNotIn("sk-legacy", blob)

            created = client.post("/api/ai/providers", json={
                "name": "Claude", "providerType": "anthropic",
                "baseUrl": "https://api.anthropic.com", "model": "claude-3",
                "apiKey": "sk-secret-abcdef", "isDefault": True,
            }).json()
            self.assertTrue(created["ok"])
            self.assertEqual(created["defaultId"], created["provider"]["id"])
            self.assertNotIn("sk-secret-abcdef", json.dumps(created, ensure_ascii=False))

            pid = created["provider"]["id"]
            self.assertTrue(client.post(f"/api/ai/providers/{pid}/default").json()["ok"])
            patched = client.patch(f"/api/ai/providers/{pid}", json={"apiKey": "sk-new", "isDefault": True}).json()
            self.assertTrue(patched["provider"]["configured"])
            deleted = client.delete(f"/api/ai/providers/{pid}").json()
            self.assertEqual(len(deleted["providers"]), 1)

            bad = client.post("/api/ai/providers", json={"name": "x", "providerType": "openai-compatible", "baseUrl": "ftp://x", "model": "m"})
            self.assertEqual(bad.status_code, 400)

    def test_test_endpoint_does_not_change_default(self) -> None:
        from unittest.mock import AsyncMock
        with TestClient(create_app(self.db)) as client:
            default_id = client.get("/api/ai/providers").json()["defaultId"]
            with patch("dailypaper.api.translate_abstract", new=AsyncMock(return_value="ok")):
                result = client.post(f"/api/ai/providers/{default_id}/test").json()
            self.assertTrue(result["ok"])
            self.assertEqual(client.get("/api/ai/providers").json()["defaultId"], default_id)

    def test_translate_uses_active_provider_model(self) -> None:
        from unittest.mock import AsyncMock
        target = None
        with TestClient(create_app(self.db)) as client:
            data = client.get("/api/pool?pageSize=100").json()
            target = next(p for p in data["items"] if p.get("abstract") and not p.get("abstractZh"))["id"]
            with patch("dailypaper.api.translate_abstract", new=AsyncMock(return_value="译文")) as mock:
                result = client.post("/api/translate", json={"paperId": target}).json()
            self.assertTrue(result["ok"])
            self.assertEqual(result["model"], "deepseek-v4.1-flash")
            # second call is cached, no extra provider call
            with patch("dailypaper.api.translate_abstract", new=AsyncMock(return_value="译文2")) as mock2:
                cached = client.post("/api/translate", json={"paperId": target}).json()
            self.assertTrue(cached["cached"])
            mock2.assert_not_called()


if __name__ == "__main__":
    unittest.main()
