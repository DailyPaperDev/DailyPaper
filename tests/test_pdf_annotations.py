"""Annotation CRUD tests for locally stored PDFs (offline, synthetic data)."""

from __future__ import annotations

import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from fastapi.testclient import TestClient

from dailypaper import pdfstore
from dailypaper.api import create_app
from dailypaper.db import LocalPdf, dispose_engine, open_session
from tests.factories import seed_test_database

PDF_BODY = b"%PDF-1.4\n1 0 obj\n<<>>\nendobj\n%%EOF\n"


class PdfAnnotationTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.db = Path(self.tmp.name) / "test.db"
        self.pdf_root = Path(self.tmp.name) / "pdfs"
        self.pdf_root.mkdir()
        env = patch.dict(os.environ, {"DAILYPAPER_PDF_DIR": str(self.pdf_root)})
        env.start()
        self.addCleanup(env.stop)
        self.ids = seed_test_database(self.db)
        self.paper_id = self.ids[0]
        self.other_id = self.ids[1]
        self.client = TestClient(create_app(self.db))
        self.addCleanup(dispose_engine, self.db)
        self._add_local_pdf(self.paper_id)

    def _add_local_pdf(self, paper_id: str) -> Path:
        file_name = pdfstore.safe_file_name(paper_id)
        path = self.pdf_root / file_name
        path.write_bytes(PDF_BODY)
        with open_session(self.db) as session:
            session.add(LocalPdf(
                paper_id=paper_id,
                file_name=file_name,
                source_url="https://example.org/paper.pdf",
                downloaded_at="2026-12-20T00:00:00Z",
                size_bytes=len(PDF_BODY),
                status="ready",
            ))
            session.commit()
        return path

    def _payload(self, **overrides: object) -> dict[str, object]:
        payload: dict[str, object] = {
            "pageIndex": 0,
            "kind": "highlight",
            "color": "#FFD24A",
            "quads": [[10.123456, 20, 110.123456, 20, 110.123456, 36, 10.123456, 36]],
            "quote": "  Selected sentence.  ",
            "prefix": "lead ",
            "suffix": " trail",
            "note": "  Important result  ",
        }
        payload.update(overrides)
        return payload

    def test_create_list_update_delete_round_trip(self) -> None:
        original_pdf = (self.pdf_root / pdfstore.safe_file_name(self.paper_id)).read_bytes()
        empty = self.client.get(f"/api/papers/{self.paper_id}/annotations")
        self.assertEqual(empty.status_code, 200)
        self.assertEqual(empty.json(), {"ok": True, "paperId": self.paper_id, "annotations": []})

        created = self.client.post(f"/api/papers/{self.paper_id}/annotations", json=self._payload())
        self.assertEqual(created.status_code, 200, created.text)
        body = created.json()
        self.assertTrue(body["ok"])
        item = body["annotation"]
        self.assertEqual(item["paperId"], self.paper_id)
        self.assertEqual(item["kind"], "highlight")
        self.assertEqual(item["color"], "#ffd24a")
        self.assertEqual(item["quads"], [[10.1235, 20.0, 110.1235, 20.0, 110.1235, 36.0, 10.1235, 36.0]])
        self.assertEqual(item["pages"], [{"pageIndex": 0, "quads": [[10.1235, 20.0, 110.1235, 20.0, 110.1235, 36.0, 10.1235, 36.0]]}])
        self.assertEqual(item["quote"], "Selected sentence.")
        self.assertEqual(item["prefix"], "lead ")
        self.assertEqual(item["suffix"], " trail")
        self.assertEqual(item["note"], "Important result")
        annotation_id = item["id"]

        second = self.client.post(
            f"/api/papers/{self.paper_id}/annotations",
            json=self._payload(pageIndex=2, kind="underline", color="#00aa88", note="", quads=[[1, 2, 3, 2, 3, 4, 1, 4]]),
        )
        self.assertEqual(second.status_code, 200)
        listed = self.client.get(f"/api/papers/{self.paper_id}/annotations").json()["annotations"]
        self.assertEqual([row["pageIndex"] for row in listed], [0, 2])
        self.assertEqual([row["kind"] for row in listed], ["highlight", "underline"])

        updated = self.client.patch(
            f"/api/papers/{self.paper_id}/annotations/{annotation_id}",
            json={"note": "  Revised note\nsecond line  ", "color": "#ABCDEF"},
        )
        self.assertEqual(updated.status_code, 200, updated.text)
        self.assertEqual(updated.json()["annotation"]["note"], "Revised note\nsecond line")
        self.assertEqual(updated.json()["annotation"]["color"], "#abcdef")
        self.assertEqual(updated.json()["annotation"]["quote"], "Selected sentence.")

        after_update = self.client.get(f"/api/papers/{self.paper_id}/annotations").json()["annotations"]
        first = next(row for row in after_update if row["id"] == annotation_id)
        self.assertEqual(first["note"], "Revised note\nsecond line")

        deleted = self.client.delete(f"/api/papers/{self.paper_id}/annotations/{annotation_id}")
        self.assertEqual(deleted.status_code, 200)
        self.assertEqual(deleted.json(), {"ok": True, "annotationId": annotation_id})
        remaining = self.client.get(f"/api/papers/{self.paper_id}/annotations").json()["annotations"]
        self.assertEqual(len(remaining), 1)
        self.assertNotEqual(remaining[0]["id"], annotation_id)
        self.assertEqual(self.client.delete(f"/api/papers/{self.paper_id}/annotations/{annotation_id}").status_code, 404)

        # Original PDF bytes are never modified by annotations.
        self.assertEqual((self.pdf_root / pdfstore.safe_file_name(self.paper_id)).read_bytes(), original_pdf)

    def test_create_requires_local_pdf_and_existing_paper(self) -> None:
        no_pdf = self.client.post(f"/api/papers/{self.other_id}/annotations", json=self._payload())
        self.assertEqual(no_pdf.status_code, 404)
        missing = self.client.post("/api/papers/does-not-exist/annotations", json=self._payload())
        self.assertEqual(missing.status_code, 404)
        missing_list = self.client.get("/api/papers/does-not-exist/annotations")
        self.assertEqual(missing_list.status_code, 404)

    def test_annotation_validation_errors_are_safe(self) -> None:
        url = f"/api/papers/{self.paper_id}/annotations"
        bad_payloads = [
            self._payload(kind="ink"),
            self._payload(color="red"),
            self._payload(color="#12345"),
            self._payload(quads=[]),
            self._payload(quads=[[1, 2, 3]]),
            self._payload(quads=[[1, 2, 3, 4, 5, 6, 7, -1]]),
            self._payload(quads=[[1, 2, 3, 4, 5, 6, 7, 1000001]]),
            self._payload(pageIndex=-1),
            self._payload(note="x" * 10001),
            self._payload(quote="x" * 4001),
            self._payload(prefix="x" * 257),
            self._payload(suffix="x" * 257),
        ]
        for payload in bad_payloads:
            response = self.client.post(url, json=payload)
            self.assertEqual(response.status_code, 400, f"{payload}: {response.text}")
            self.assertNotIn("Traceback", response.text)
        extra = self._payload(extra="unexpected")
        self.assertEqual(self.client.post(url, json=extra).status_code, 422)

        missing = self.client.patch(f"{url}/missing-id", json={"note": "x"})
        self.assertEqual(missing.status_code, 404)
        created = self.client.post(url, json=self._payload()).json()["annotation"]
        self.assertEqual(self.client.patch(f"{url}/{created['id']}", json={"color": "blue"}).status_code, 400)
        self.assertEqual(self.client.patch(f"{url}/{created['id']}", json={"note": "x" * 10001}).status_code, 400)
        self.assertEqual(self.client.patch(f"{url}/{created['id']}", json={"unknown": 1}).status_code, 422)


    def test_cross_page_annotation_round_trip(self) -> None:
        created = self.client.post(
            f"/api/papers/{self.paper_id}/annotations",
            json={
                "kind": "highlight",
                "color": "#7FD68A",
                "quote": "  first page ... second page  ",
                "note": "  cross page note  ",
                "pages": [
                    {"pageIndex": 2, "quads": [[1, 2, 3, 2, 3, 4, 1, 4]]},
                    {"pageIndex": 0, "quads": [[10, 20, 110, 20, 110, 36, 10, 36], [10, 40, 80, 40, 80, 56, 10, 56]]},
                ],
            },
        )
        self.assertEqual(created.status_code, 200, created.text)
        item = created.json()["annotation"]
        self.assertEqual(item["pageIndex"], 0)
        self.assertEqual(item["quads"], [[10.0, 20.0, 110.0, 20.0, 110.0, 36.0, 10.0, 36.0], [10.0, 40.0, 80.0, 40.0, 80.0, 56.0, 10.0, 56.0]])
        self.assertEqual(item["pages"], [
            {"pageIndex": 0, "quads": [[10.0, 20.0, 110.0, 20.0, 110.0, 36.0, 10.0, 36.0], [10.0, 40.0, 80.0, 40.0, 80.0, 56.0, 10.0, 56.0]]},
            {"pageIndex": 2, "quads": [[1.0, 2.0, 3.0, 2.0, 3.0, 4.0, 1.0, 4.0]]},
        ])
        self.assertEqual(item["quote"], "first page ... second page")
        self.assertEqual(item["note"], "cross page note")

        listed = self.client.get(f"/api/papers/{self.paper_id}/annotations").json()["annotations"]
        self.assertEqual(len(listed), 1)
        self.assertEqual(listed[0]["pages"], item["pages"])

        updated = self.client.patch(
            f"/api/papers/{self.paper_id}/annotations/{item['id']}",
            json={"color": "#71B7FF", "note": "updated"},
        )
        self.assertEqual(updated.status_code, 200)
        self.assertEqual(updated.json()["annotation"]["pages"], item["pages"])
        self.assertEqual(updated.json()["annotation"]["color"], "#71b7ff")
        self.assertEqual(updated.json()["annotation"]["note"], "updated")

        deleted = self.client.delete(f"/api/papers/{self.paper_id}/annotations/{item['id']}")
        self.assertEqual(deleted.status_code, 200)

    def test_cross_page_annotation_validation_bounds(self) -> None:
        url = f"/api/papers/{self.paper_id}/annotations"
        too_many_pages = [{"pageIndex": i, "quads": [[1, 2, 3, 2, 3, 4, 1, 4]]} for i in range(101)]
        too_many_quads = [{"pageIndex": 0, "quads": [[1, 2, 3, 2, 3, 4, 1, 4]] * 2001}]
        bad_payloads = [
            self._payload(pageIndex=None, quads=None),
            self._payload(pageIndex=None, quads=None, pages=[]),
            self._payload(pageIndex=None, quads=None, pages=[
                {"pageIndex": 1, "quads": [[1, 2, 3, 2, 3, 4, 1, 4]]},
                {"pageIndex": 1, "quads": [[5, 6, 7, 6, 7, 8, 5, 8]]},
            ]),
            self._payload(pageIndex=None, quads=None, pages=too_many_pages),
            self._payload(pageIndex=None, quads=None, pages=too_many_quads),
            self._payload(pageIndex=0, quads=[[1, 2, 3, 2, 3, 4, 1, 4]], pages=[
                {"pageIndex": 1, "quads": [[1, 2, 3, 2, 3, 4, 1, 4]]},
            ]),
            self._payload(pageIndex=None, quads=None, pages=[{"pageIndex": -1, "quads": [[1, 2, 3, 2, 3, 4, 1, 4]]}]),
            self._payload(pageIndex=None, quads=None, pages=[{"pageIndex": 0, "quads": []}]),
        ]
        for payload in bad_payloads:
            response = self.client.post(url, json=payload)
            self.assertEqual(response.status_code, 400, f"{response.text}")
            self.assertNotIn("Traceback", response.text)
        created = self.client.post(
            url,
            json={
                **self._payload(),
                "pages": [
                    {"pageIndex": 0, "quads": [[10.1235, 20.0, 110.1235, 20.0, 110.1235, 36.0, 10.1235, 36.0]]},
                    {"pageIndex": 1, "quads": [[1, 2, 3, 2, 3, 4, 1, 4]]},
                ],
            },
        )
        self.assertEqual(created.status_code, 200, created.text)
        self.assertEqual([p["pageIndex"] for p in created.json()["annotation"]["pages"]], [0, 1])

    def test_annotations_are_scoped_to_their_paper(self) -> None:
        created = self.client.post(f"/api/papers/{self.paper_id}/annotations", json=self._payload()).json()["annotation"]
        self.assertEqual(
            self.client.patch(f"/api/papers/{self.other_id}/annotations/{created['id']}", json={"note": "hijack"}).status_code,
            404,
        )
        self.assertEqual(
            self.client.delete(f"/api/papers/{self.other_id}/annotations/{created['id']}").status_code,
            404,
        )
        listed = self.client.get(f"/api/papers/{self.other_id}/annotations").json()["annotations"]
        self.assertEqual(listed, [])
        own = self.client.get(f"/api/papers/{self.paper_id}/annotations").json()["annotations"]
        self.assertEqual(len(own), 1)
        self.assertEqual(own[0]["note"], "Important result")
