"""Offline tests for local open-access PDF download, validation and serving.

All HTTP traffic is replaced by an injected opener; no test reaches the network.
"""

from __future__ import annotations

import os
import socket
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from fastapi.testclient import TestClient
from sqlalchemy import select

from dailypaper import pdf as pdf_lookup, pdfstore, store
from dailypaper.api import create_app
from dailypaper.db import Paper, dispose_engine, open_session
from tests.factories import seed_test_database

PDF_BODY = b"%PDF-1.4\n1 0 obj\n" + b"x" * 240 + b"\n%%EOF\n"


class FakeResponse:
    def __init__(self, body: bytes = PDF_BODY, content_type: str = "application/pdf") -> None:
        self._body = body
        self._pos = 0
        self.headers = {"Content-Type": content_type}

    def read(self, size: int = -1) -> bytes:
        if size is None or size < 0:
            chunk, self._pos = self._body[self._pos:], len(self._body)
            return chunk
        chunk = self._body[self._pos:self._pos + size]
        self._pos += len(chunk)
        return chunk

    def __enter__(self) -> "FakeResponse":
        return self

    def __exit__(self, *_args: object) -> bool:
        return False


class FakeOpener:
    def __init__(self, response: FakeResponse | None = None, error: Exception | None = None) -> None:
        self.response = response or FakeResponse()
        self.error = error
        self.calls: list[str] = []

    def open(self, request: object, timeout: int | None = None) -> FakeResponse:
        self.calls.append(getattr(request, "full_url", ""))
        if self.error:
            raise self.error
        return self.response


class PdfTestBase(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.db = str(Path(self.tmp.name) / "test.db")
        self.pdf_root = Path(self.tmp.name) / "pdfs"
        seed_test_database(self.db)
        env = patch.dict(os.environ, {"DAILYPAPER_PDF_DIR": str(self.pdf_root)})
        env.start()
        self.addCleanup(env.stop)
        self.addCleanup(dispose_engine, self.db)
        with open_session(self.db) as session:
            self.paper_id = session.scalars(select(Paper)).first().id
        self.url = "https://example.org/open-access/paper.pdf"

    def file_path(self) -> Path:
        return pdfstore.resolve_pdf_path(pdfstore.safe_file_name(self.paper_id))


class PdfStoreUnitTests(PdfTestBase):
    def test_safe_file_name_and_path_rejects_traversal(self) -> None:
        name = pdfstore.safe_file_name(self.paper_id)
        self.assertRegex(name, r"^[a-f0-9]{24}\.pdf$")
        self.assertEqual(name, pdfstore.safe_file_name(self.paper_id))
        self.assertEqual(self.pdf_root / name, pdfstore.resolve_pdf_path(name))
        for bad in ("../escape.pdf", "sub/evil.pdf", "z" * 24 + ".pdf", "a" * 23 + ".pdf", ""):
            with self.assertRaises(pdfstore.PdfDownloadError):
                pdfstore.resolve_pdf_path(bad)

    def test_is_safe_url_rejects_schemes_and_local_hosts(self) -> None:
        self.assertTrue(pdfstore.is_safe_url(self.url))
        for bad in ("ftp://example.org/a.pdf", "file:///tmp/a.pdf", "https://",
                    "https://user:pw@example.org/a.pdf", "http://127.0.0.1/a.pdf",
                    "http://localhost/a.pdf", "http://10.0.0.3/a.pdf",
                    "http://192.168.1.2/a.pdf", "http://172.20.1.2/a.pdf", "x" * 3000):
            self.assertFalse(pdfstore.is_safe_url(bad), bad)

    def test_download_success_writes_valid_pdf(self) -> None:
        opener = FakeOpener()
        result = pdfstore.download_pdf(self.url, self.file_path(), opener=opener)
        self.assertEqual(result["size"], len(PDF_BODY))
        self.assertEqual(self.file_path().read_bytes(), PDF_BODY)
        self.assertEqual(opener.calls, [self.url])
        self.assertEqual(list(self.pdf_root.iterdir()), [self.file_path()])

    def test_download_accepts_files_above_former_thirty_megabyte_cap(self) -> None:
        body = b"%PDF-1.4\n" + b"x" * (30 * 1024 * 1024 + 1)
        opener = FakeOpener(FakeResponse(body))
        result = pdfstore.download_pdf(self.url, self.file_path(), opener=opener)
        self.assertEqual(result["size"], len(body))
        self.assertEqual(self.file_path().stat().st_size, len(body))
        with self.file_path().open("rb") as handle:
            self.assertEqual(handle.read(5), b"%PDF-")

    def test_download_rejects_html_content_type(self) -> None:
        opener = FakeOpener(FakeResponse(b"<html>nope</html>", "text/html; charset=utf-8"))
        with self.assertRaises(pdfstore.PdfDownloadError) as ctx:
            pdfstore.download_pdf(self.url, self.file_path(), opener=opener)
        self.assertEqual(ctx.exception.category, "content-type")
        self.assertFalse(self.file_path().exists())

    def test_download_rejects_non_pdf_header(self) -> None:
        opener = FakeOpener(FakeResponse(b"not a pdf at all", "application/octet-stream"))
        with self.assertRaises(pdfstore.PdfDownloadError) as ctx:
            pdfstore.download_pdf(self.url, self.file_path(), opener=opener)
        self.assertEqual(ctx.exception.category, "content")
        self.assertFalse(self.file_path().exists())

    def test_download_timeout_keeps_existing_pdf(self) -> None:
        self.pdf_root.mkdir(parents=True, exist_ok=True)
        self.file_path().write_bytes(PDF_BODY)
        opener = FakeOpener(error=socket.timeout("timed out"))
        with self.assertRaises(pdfstore.PdfDownloadError) as ctx:
            pdfstore.download_pdf(self.url, self.file_path(), opener=opener)
        self.assertEqual(ctx.exception.category, "timeout")
        self.assertEqual(self.file_path().read_bytes(), PDF_BODY)
        self.assertEqual(list(self.pdf_root.iterdir()), [self.file_path()])

    def test_redirect_limit_and_target_validation(self) -> None:
        handler = pdfstore.LimitedRedirectHandler()
        handler.count = pdfstore.MAX_REDIRECTS
        with self.assertRaises(pdfstore.PdfDownloadError) as ctx:
            handler.redirect_request(None, None, 302, "", {}, "https://example.org/next.pdf")
        self.assertEqual(ctx.exception.category, "redirect")
        handler.count = 0
        with self.assertRaises(pdfstore.PdfDownloadError) as ctx:
            handler.redirect_request(None, None, 302, "", {}, "http://127.0.0.1/next.pdf")
        self.assertEqual(ctx.exception.category, "redirect")

    def test_ensure_download_is_idempotent(self) -> None:
        opener = FakeOpener()
        first = pdfstore.ensure_download(self.paper_id, self.url, self.db, opener=opener)
        second = pdfstore.ensure_download(self.paper_id, self.url, self.db, opener=FakeOpener())
        self.assertFalse(first["cached"])
        self.assertTrue(second["cached"])
        self.assertEqual(len(opener.calls), 1)
        state = pdfstore.local_pdfs_state(self.db)
        self.assertEqual(list(state), [self.paper_id])
        self.assertEqual(state[self.paper_id]["sizeBytes"], len(PDF_BODY))
        self.assertNotIn("path", state[self.paper_id])

    def test_ensure_download_failure_keeps_existing_pdf(self) -> None:
        pdfstore.ensure_download(self.paper_id, self.url, self.db, opener=FakeOpener())
        failing = FakeOpener(error=socket.timeout("timed out"))
        with self.assertRaises(pdfstore.PdfDownloadError):
            pdfstore.ensure_download(self.paper_id, "https://example.org/other.pdf", self.db,
                                    opener=failing, force=True)
        self.assertEqual(self.file_path().read_bytes(), PDF_BODY)
        self.assertIn(self.paper_id, pdfstore.local_pdfs_state(self.db))

    def test_auto_download_setting_default_and_toggle(self) -> None:
        self.assertTrue(pdfstore.auto_download_enabled(self.db))
        self.assertFalse(pdfstore.set_auto_download(False, self.db))
        self.assertFalse(pdfstore.auto_download_enabled(self.db))
        self.assertTrue(pdfstore.set_auto_download(True, self.db))

    def test_state_includes_local_pdfs(self) -> None:
        pdfstore.ensure_download(self.paper_id, self.url, self.db, opener=FakeOpener())
        state = store.get_state(self.db)
        self.assertIn(self.paper_id, state["localPdfs"])
        self.assertEqual(state["localPdfs"][self.paper_id]["sourceUrl"], self.url)


class PdfApiTests(PdfTestBase):
    def setUp(self) -> None:
        super().setUp()
        self.client = TestClient(create_app(Path(self.db)))
        with open_session(self.db) as session:
            paper = session.get(Paper, self.paper_id)
            paper.pdf_url = self.url
            paper.pdf_checked_at = "2026-12-18T00:00:00Z"
            session.commit()

    def test_settings_endpoint_toggle(self) -> None:
        response = self.client.get("/api/pdf/settings")
        self.assertTrue(response.json()["autoDownload"])
        self.assertEqual(response.json()["dir"], str(self.pdf_root))
        self.assertFalse(self.client.post("/api/pdf/settings", json={"autoDownload": False}).json()["autoDownload"])
        self.assertFalse(self.client.get("/api/pdf/settings").json()["autoDownload"])

    def test_download_and_file_endpoints(self) -> None:
        opener = FakeOpener()
        with patch.object(pdfstore, "_default_opener", return_value=opener):
            response = self.client.post(f"/api/papers/{self.paper_id}/pdf/download")
        self.assertEqual(response.status_code, 200, response.text)
        body = response.json()
        self.assertFalse(body["cached"])
        self.assertIsNotNone(body["localPdf"])
        self.assertEqual(body["localPdf"]["paperId"], self.paper_id)
        self.assertEqual(len(opener.calls), 1)
        head = self.client.head(f"/api/papers/{self.paper_id}/pdf")
        self.assertEqual(head.status_code, 200)
        file_response = self.client.get(f"/api/papers/{self.paper_id}/pdf")
        self.assertEqual(file_response.status_code, 200)
        self.assertEqual(file_response.content, PDF_BODY)
        self.assertEqual(file_response.headers["content-type"], "application/pdf")
        self.assertIn("inline", file_response.headers["content-disposition"])
        # Repeating the trigger does not download again.
        with patch.object(pdfstore, "_default_opener", return_value=opener):
            again = self.client.post(f"/api/papers/{self.paper_id}/pdf/download")
        self.assertTrue(again.json()["cached"])
        self.assertEqual(len(opener.calls), 1)

    def test_file_endpoint_404_when_missing(self) -> None:
        response = self.client.get(f"/api/papers/{self.paper_id}/pdf")
        self.assertEqual(response.status_code, 404)
        self.assertIn("本地", response.json()["error"])
        self.assertEqual(self.client.head(f"/api/papers/{self.paper_id}/pdf").status_code, 404)
        self.assertEqual(self.client.get("/api/papers/unknown-id/pdf").status_code, 404)

    def test_download_endpoint_rejects_unsafe_url_and_missing_pdf(self) -> None:
        bad = self.client.post(f"/api/papers/{self.paper_id}/pdf/download",
                               json={"url": "file:///tmp/evil.pdf"})
        self.assertEqual(bad.status_code, 400)
        with open_session(self.db) as session:
            paper = session.get(Paper, self.paper_id)
            paper.pdf_url = None
            paper.pdf_checked_at = None
            session.commit()
        missing = self.client.post(f"/api/papers/{self.paper_id}/pdf/download")
        self.assertEqual(missing.status_code, 400)
        self.assertEqual(self.client.post("/api/papers/nope/pdf/download").status_code, 404)

    def test_download_failure_is_retryable(self) -> None:
        failing = FakeOpener(error=socket.timeout("timed out"))
        with patch.object(pdfstore, "_default_opener", return_value=failing):
            first = self.client.post(f"/api/papers/{self.paper_id}/pdf/download")
        self.assertEqual(first.status_code, 502)
        self.assertFalse(self.file_path().exists())
        good = FakeOpener()
        with patch.object(pdfstore, "_default_opener", return_value=good):
            second = self.client.post(f"/api/papers/{self.paper_id}/pdf/download")
        self.assertEqual(second.status_code, 200)
        self.assertTrue(self.file_path().is_file())

    def test_favorites_pdf_triggers_auto_download_once(self) -> None:
        with open_session(self.db) as session:
            paper = session.get(Paper, self.paper_id)
            paper.pdf_url = None
            paper.pdf_checked_at = None
            session.commit()
        opener = FakeOpener()
        lookup = {"ok": True, "isOa": True, "pdfUrl": self.url, "oaUrl": None, "source": "OpenAlex"}
        with patch.object(pdf_lookup, "lookup_open_access", return_value=lookup), \
             patch.object(pdfstore, "_default_opener", return_value=opener):
            first = self.client.post("/api/favorites/pdf", json={"paperId": self.paper_id})
            second = self.client.post("/api/favorites/pdf", json={"paperId": self.paper_id})
        self.assertEqual(first.status_code, 200, first.text)
        self.assertTrue(first.json()["found"])
        self.assertIsNotNone(first.json()["localPdf"])
        self.assertEqual(first.json()["localPdf"]["paperId"], self.paper_id)
        self.assertEqual(second.json()["cached"], True)
        self.assertEqual(len(opener.calls), 1)
        self.assertTrue(self.file_path().is_file())

    def test_auto_download_can_be_disabled(self) -> None:
        with open_session(self.db) as session:
            paper = session.get(Paper, self.paper_id)
            paper.pdf_checked_at = None
            session.commit()
        self.client.post("/api/pdf/settings", json={"autoDownload": False})
        lookup = {"ok": True, "isOa": True, "pdfUrl": self.url, "oaUrl": None, "source": "OpenAlex"}
        with patch.object(pdf_lookup, "lookup_open_access", return_value=lookup):
            response = self.client.post("/api/favorites/pdf", json={"paperId": self.paper_id})
        self.assertEqual(response.status_code, 200)
        self.assertIsNone(response.json()["localPdf"])
