"""Offline tests for full-text AI insights and supplementary metadata."""

from __future__ import annotations

import asyncio
import json
import os
import tempfile
import unittest
import urllib.parse
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import AsyncMock, MagicMock, patch

from fastapi.testclient import TestClient
from sqlalchemy import select

from dailypaper import aiproviders, fulltext, store
from dailypaper.ai import TranslationError, generate_insight
from dailypaper.api import create_app
from dailypaper.db import AppSetting, Paper, PaperInsight, dispose_engine, open_session
from dailypaper.fulltext import FullTextError, FullTextResult
from tests.factories import seed_test_database

FULL_TEXT = "Full article methods and results. " * 20


class InsightApiTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.db = Path(self.tmp.name) / "test.db"
        seed_test_database(self.db)
        with open_session(self.db) as session:
            session.add(AppSetting(key=store.AI_SETTING_KEY, value="sk-legacy-9999"))
            session.commit()
        self.addCleanup(dispose_engine, self.db)

    def _candidate_id(self) -> str:
        with open_session(self.db) as session:
            row = session.scalars(
                select(Paper).where(Paper.pool_only.is_(True), Paper.method == "")
            ).first()
            self.assertIsNotNone(row)
            return row.id

    def test_interpret_generates_from_full_text_and_caches_without_reordering(self) -> None:
        paper_id = self._candidate_id()
        local_pdf = {"paperId": paper_id, "fileName": "cached.pdf", "status": "ready"}
        loaded = FullTextResult(text=FULL_TEXT, source="local_pdf", local_pdf=local_pdf)
        with TestClient(create_app(self.db)) as client:
            before = store.get_state(self.db)
            daily = client.post(
                "/api/daily-recommendations/ensure", json={"date": "2026-12-18"}
            ).json()
            ids_before = [paper["id"] for paper in before["papers"]]
            snapshot_before = daily["recommendedIds"]
            recommendation_before = before["recommendation"]
            hints_before = before["hints"]
            target_before = next(paper for paper in before["papers"] if paper["id"] == paper_id)
            self.assertEqual(target_before["method"], "")
            self.assertEqual(target_before["contribution"], "")

            with (
                patch("dailypaper.fulltext.load_full_text", return_value=loaded) as load_mock,
                patch(
                    "dailypaper.api.generate_insight",
                    new=AsyncMock(return_value="方法解读：基于全文中的算法与实验设计。"),
                ) as mock,
            ):
                response = client.post(
                    "/api/interpret", json={"paperId": paper_id, "field": "method"}
                )
            self.assertEqual(response.status_code, 200, response.text)
            payload = response.json()
            self.assertTrue(payload["ok"])
            self.assertFalse(payload["cached"])
            self.assertEqual(payload["field"], "method")
            self.assertEqual(payload["text"], "方法解读：基于全文中的算法与实验设计。")
            self.assertEqual(payload["model"], "deepseek-v4.1-flash")
            self.assertEqual(payload["source"], "local_pdf")
            self.assertEqual(payload["localPdf"], local_pdf)
            load_mock.assert_called_once()
            mock.assert_awaited_once()
            args = mock.await_args.args
            self.assertEqual(args[1], "method")
            self.assertEqual(args[2]["apiKey"], "sk-legacy-9999")
            self.assertTrue(args[0]["title"])
            self.assertEqual(args[0]["fullText"], FULL_TEXT)
            self.assertNotIn("abstract", args[0])

            after = store.get_state(self.db)
            target = next(paper for paper in after["papers"] if paper["id"] == paper_id)
            self.assertEqual(target["method"], "方法解读：基于全文中的算法与实验设计。")
            self.assertEqual(target["contribution"], "")
            self.assertTrue(target["methodGeneratedAt"])
            self.assertEqual(target["insightModel"], "deepseek-v4.1-flash")
            self.assertNotIn("contributionGeneratedAt", target)
            self.assertEqual([paper["id"] for paper in after["papers"]], ids_before)
            self.assertEqual(after["recommendation"], recommendation_before)
            self.assertEqual(after["hints"], hints_before)
            self.assertEqual(
                client.post(
                    "/api/daily-recommendations/ensure", json={"date": "2026-12-18"}
                ).json()["recommendedIds"],
                snapshot_before,
            )

            with (
                patch("dailypaper.fulltext.load_full_text") as cached_loader,
                patch(
                    "dailypaper.api.generate_insight",
                    new=AsyncMock(return_value="不应被调用"),
                ) as cached_mock,
            ):
                cached = client.post(
                    "/api/interpret", json={"paperId": paper_id, "field": "method"}
                )
            self.assertEqual(cached.status_code, 200, cached.text)
            self.assertTrue(cached.json()["cached"])
            self.assertEqual(cached.json()["text"], payload["text"])
            self.assertEqual(cached.json()["model"], "deepseek-v4.1-flash")
            cached_loader.assert_not_called()
            cached_mock.assert_not_awaited()

            contribution_source = FullTextResult(
                text=FULL_TEXT + " Additional contribution evidence.", source="open_access_pdf"
            )
            with (
                patch(
                    "dailypaper.fulltext.load_full_text", return_value=contribution_source
                ),
                patch(
                    "dailypaper.api.generate_insight",
                    new=AsyncMock(return_value="贡献解读：主要结论与关键发现。"),
                ) as contribution_mock,
            ):
                contribution = client.post(
                    "/api/interpret", json={"paperId": paper_id, "field": "contribution"}
                )
            self.assertEqual(contribution.status_code, 200, contribution.text)
            self.assertEqual(contribution.json()["source"], "open_access_pdf")
            self.assertEqual(contribution_mock.await_args.args[1], "contribution")
            self.assertEqual(
                contribution_mock.await_args.args[0]["fullText"], contribution_source.text
            )
            after_both = store.get_state(self.db)
            target = next(paper for paper in after_both["papers"] if paper["id"] == paper_id)
            self.assertEqual(target["contribution"], "贡献解读：主要结论与关键发现。")
            self.assertTrue(target["contributionGeneratedAt"])
            self.assertEqual([paper["id"] for paper in after_both["papers"]], ids_before)
            self.assertEqual(after_both["recommendation"], recommendation_before)

    def test_interpret_validates_field_paper_and_full_text_errors(self) -> None:
        paper_id = self._candidate_id()
        loaded = FullTextResult(text=FULL_TEXT, source="local_pdf")
        with TestClient(create_app(self.db)) as client:
            bad_field = client.post(
                "/api/interpret", json={"paperId": paper_id, "field": "title"}
            )
            self.assertEqual(bad_field.status_code, 400)
            self.assertFalse(bad_field.json()["ok"])

            missing = client.post(
                "/api/interpret", json={"paperId": "no-such-paper", "field": "method"}
            )
            self.assertEqual(missing.status_code, 404)

            with (
                patch("dailypaper.fulltext.load_full_text", return_value=loaded),
                patch(
                    "dailypaper.api.generate_insight",
                    new=AsyncMock(side_effect=TranslationError("key", "API Key 无效或没有权限")),
                ),
            ):
                key_error = client.post(
                    "/api/interpret", json={"paperId": paper_id, "field": "method"}
                )
            self.assertEqual(key_error.status_code, 400)
            self.assertEqual(key_error.json()["error"], "API Key 无效或没有权限")

            with (
                patch("dailypaper.fulltext.load_full_text", return_value=loaded),
                patch(
                    "dailypaper.api.generate_insight",
                    new=AsyncMock(
                        side_effect=TranslationError("connection", "连接失败，请检查网络与 Base URL")
                    ),
                ),
            ):
                connection_error = client.post(
                    "/api/interpret", json={"paperId": paper_id, "field": "contribution"}
                )
            self.assertEqual(connection_error.status_code, 502)
            self.assertEqual(connection_error.json()["error"], "连接失败，请检查网络与 Base URL")

            state = store.get_state(self.db)
            target = next(paper for paper in state["papers"] if paper["id"] == paper_id)
            self.assertEqual(target["method"], "")
            self.assertEqual(target["contribution"], "")
            self.assertNotIn("methodGeneratedAt", target)
            self.assertNotIn("contributionGeneratedAt", target)

            with (
                patch(
                    "dailypaper.fulltext.load_full_text",
                    side_effect=FullTextError("无法获取论文全文，暂时无法生成方法与贡献解读。"),
                ),
                patch(
                    "dailypaper.api.generate_insight", new=AsyncMock(return_value="不应被调用")
                ) as no_model,
            ):
                unavailable = client.post(
                    "/api/interpret", json={"paperId": paper_id, "field": "method"}
                )
            self.assertEqual(unavailable.status_code, 400)
            self.assertIn("无法获取论文全文", unavailable.json()["error"])
            no_model.assert_not_awaited()

            with (
                patch(
                    "dailypaper.fulltext.load_full_text",
                    side_effect=RuntimeError("secret upstream detail"),
                ),
                patch(
                    "dailypaper.api.generate_insight", new=AsyncMock(return_value="不应被调用")
                ) as unexpected_no_model,
            ):
                unexpected = client.post(
                    "/api/interpret", json={"paperId": paper_id, "field": "method"}
                )
            self.assertEqual(unexpected.status_code, 502)
            self.assertNotIn("secret upstream detail", unexpected.text)
            unexpected_no_model.assert_not_awaited()
            after = store.get_state(self.db)
            target = next(paper for paper in after["papers"] if paper["id"] == paper_id)
            self.assertEqual(target["method"], "")
            self.assertEqual(target["contribution"], "")

    def test_interpret_requires_configured_default_provider(self) -> None:
        paper_id = self._candidate_id()
        aiproviders.migrate_legacy(self.db)
        active = aiproviders.get_active(self.db)
        self.assertIsNotNone(active)
        aiproviders.update_provider(active["id"], {"clearApiKey": True}, self.db)
        with TestClient(create_app(self.db)) as client:
            with (
                patch("dailypaper.fulltext.load_full_text") as load_mock,
                patch("dailypaper.api.generate_insight", new=AsyncMock()) as mock,
            ):
                response = client.post(
                    "/api/interpret", json={"paperId": paper_id, "field": "method"}
                )
            self.assertEqual(response.status_code, 400)
            self.assertIn("配置", response.json()["error"])
            load_mock.assert_not_called()
            mock.assert_not_awaited()


class InsightPromptTests(unittest.TestCase):
    def setUp(self) -> None:
        self.provider = {
            "providerType": "openai-compatible",
            "baseUrl": "https://example.invalid/v1",
            "model": "test-model",
            "apiKey": "sk-test",
        }
        self.paper = {
            "title": "A synthetic title",
            "abstract": "ABSTRACT SENTINEL THAT MUST NOT BE SENT",
            "fullText": (
                "We used a synthetic algorithm and a controlled experiment. "
                "The results show a significant improvement over the baseline. "
            ) * 20,
        }

    def _generate(self, field: str, output: str = "中文解读"):
        instance = MagicMock()
        instance.run = AsyncMock(return_value=SimpleNamespace(output=output))
        agent_cls = MagicMock(return_value=instance)
        with (
            patch("dailypaper.ai.Agent", new=agent_cls),
            patch("dailypaper.ai.ModelSettings", new=MagicMock()),
            patch("dailypaper.ai._model_for", return_value=(object(), None)),
        ):
            result = asyncio.run(generate_insight(self.paper, field, self.provider))
        return result, agent_cls, instance

    def test_method_and_contribution_use_distinct_full_text_instructions(self) -> None:
        method_result, method_agent, method_instance = self._generate("method")
        contribution_result, contribution_agent, contribution_instance = self._generate("contribution")
        self.assertEqual(method_result, "中文解读")
        self.assertEqual(contribution_result, "中文解读")

        method_instructions = method_agent.call_args.kwargs["instructions"]
        contribution_instructions = contribution_agent.call_args.kwargs["instructions"]
        self.assertIn("方法", method_instructions)
        self.assertIn("算法", method_instructions)
        self.assertIn("实验设计", method_instructions)
        self.assertIn("贡献", contribution_instructions)
        self.assertIn("主要结论", contribution_instructions)
        self.assertIn("要点", method_instructions)
        self.assertIn("要点", contribution_instructions)
        self.assertIn("英文原词", method_instructions)
        self.assertIn("英文原词", contribution_instructions)
        self.assertNotEqual(method_instructions, contribution_instructions)
        for instructions in (method_instructions, contribution_instructions):
            self.assertIn("论文全文", instructions)
            self.assertNotIn("论文标题和摘要", instructions)
            self.assertIn("不要推测", instructions)
            self.assertIn("原文未说明", instructions)

        method_prompt = method_instance.run.await_args.args[0]
        contribution_prompt = contribution_instance.run.await_args.args[0]
        for prompt in (method_prompt, contribution_prompt):
            self.assertIn(self.paper["title"], prompt)
            self.assertIn(self.paper["fullText"].strip(), prompt)
            self.assertIn("论文全文：", prompt)
            self.assertNotIn("ABSTRACT SENTINEL", prompt)
            self.assertNotIn("论文摘要：", prompt)
        self.assertIn("方法", method_prompt)
        self.assertIn("贡献", contribution_prompt)

    def test_empty_output_and_missing_full_text_are_safe_errors(self) -> None:
        with self.assertRaises(TranslationError) as empty:
            self._generate("method", output="   ")
        self.assertEqual(empty.exception.category, "empty")

        with self.assertRaises(TranslationError) as missing:
            asyncio.run(
                generate_insight(
                    {"title": "Only an abstract", "abstract": self.paper["abstract"]},
                    "method",
                    self.provider,
                )
            )
        self.assertEqual(missing.exception.category, "input")
        self.assertIn("全文", missing.exception.message)

        with self.assertRaises(TranslationError) as bad_field:
            asyncio.run(generate_insight(self.paper, "title", self.provider))
        self.assertEqual(bad_field.exception.category, "input")


def jats_xml(body: str) -> str:
    return (
        '<article xmlns="http://jats.nlm.nih.gov/ns/archiving/1.0/">'
        "<front><article-meta><abstract><p>ABSTRACT SENTINEL</p></abstract></article-meta></front>"
        f"<body>{body}</body>"
        "<back><ref-list><ref><mixed-citation>REFERENCE SENTINEL</mixed-citation></ref></ref-list></back>"
        "</article>"
    )


class FullTextLoadingTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.pdf_path = Path(self.tmp.name) / "paper.pdf"
        self.pdf_path.write_bytes(b"%PDF-1.7 test fixture")
        env = patch.dict(os.environ, {"DAILYPAPER_DATA_DIR": str(Path(self.tmp.name) / "data")})
        env.start()
        self.addCleanup(env.stop)

    def _fake_parse(self, markdown: str = FULL_TEXT, failures: int = 0):
        calls: list[dict[str, object]] = []

        def fake_parse(input_path: str, **kwargs: object) -> SimpleNamespace:
            calls.append({"input": str(input_path), **kwargs})
            output_dir = kwargs.get("output_dir")
            if output_dir:
                out = Path(str(output_dir))
                out.mkdir(parents=True, exist_ok=True)
                md_path = out / f"{Path(input_path).stem}.md"
                md_path.write_text(markdown, encoding="utf-8")
                asset = out / "extracted_assets" / "page_1_img_1.png"
                asset.parent.mkdir(parents=True, exist_ok=True)
                asset.write_bytes(b"\x89PNG\r\n\x1a\nfake-png")
                return SimpleNamespace(
                    markdown=markdown,
                    failures=failures,
                    output_md_path=str(md_path),
                    assets_dir=str(out / "extracted_assets"),
                )
            return SimpleNamespace(markdown=markdown, failures=failures, output_md_path="", assets_dir="")

        return fake_parse, calls

    def test_guttersnipe_python_api_saves_and_reuses_markdown_and_images_cache(self) -> None:
        markdown = FULL_TEXT + "\n![Extracted Asset from Page 1](extracted_assets/page_1_img_1.png)\n"
        fake_parse, calls = self._fake_parse(markdown)
        with patch.object(fulltext.guttersnipe, "parse", side_effect=fake_parse):
            first = fulltext.load_pdf_markdown("paper-cache", self.pdf_path)
            cache_dir = fulltext.cache_dir_for("paper-cache")
            self.assertIn("fulltext-cache", cache_dir.parts)
            self.assertEqual(first.text, markdown)
            self.assertFalse(first.cache_hit)
            self.assertEqual(first.images, ("extracted_assets/page_1_img_1.png",))
            self.assertEqual((cache_dir / "paper.md").read_text(encoding="utf-8"), markdown)
            self.assertTrue((cache_dir / "extracted_assets" / "page_1_img_1.png").is_file())
            meta = json.loads((cache_dir / "meta.json").read_text(encoding="utf-8"))
            self.assertEqual(meta["parser"], "guttersnipe")
            self.assertEqual(meta["parserVersion"], str(fulltext.guttersnipe.__version__))
            self.assertEqual(meta["imageCount"], 1)
            self.assertEqual(meta["pdfSize"], self.pdf_path.stat().st_size)
            second = fulltext.load_pdf_markdown("paper-cache", self.pdf_path)
            self.assertTrue(second.cache_hit)
            self.assertEqual(second.text, first.text)
            self.assertEqual(len(calls), 1)
            kwargs = calls[0]
            self.assertTrue(kwargs["write_files"])
            self.assertFalse(kwargs["plain"])
            self.assertFalse(kwargs["image_summary"])
            self.assertFalse(kwargs["include_blocks"])
            self.assertEqual(kwargs["workers"], 1)
            self.assertEqual(str(kwargs["input"]), str(self.pdf_path.resolve()))
            self.assertEqual(os.environ.get("PDF_NO_LLM"), "1")

    def test_markdown_cache_rebuilds_when_pdf_or_images_change(self) -> None:
        fake_parse, calls = self._fake_parse()
        with patch.object(fulltext.guttersnipe, "parse", side_effect=fake_parse):
            first = fulltext.load_pdf_markdown("paper-stale", self.pdf_path)
            self.assertFalse(first.cache_hit)
            (fulltext.cache_dir_for("paper-stale") / "extracted_assets" / "page_1_img_1.png").unlink()
            second = fulltext.load_pdf_markdown("paper-stale", self.pdf_path)
            self.assertFalse(second.cache_hit)
            self.pdf_path.write_bytes(b"%PDF-1.7 changed fixture")
            third = fulltext.load_pdf_markdown("paper-stale", self.pdf_path)
            self.assertFalse(third.cache_hit)
            self.assertEqual(len(calls), 3)
            cached = fulltext.load_pdf_markdown("paper-stale", self.pdf_path)
            self.assertTrue(cached.cache_hit)
            self.assertEqual(len(calls), 3)

    def test_guttersnipe_failures_are_safe_errors_and_not_cached(self) -> None:
        fake_parse, _ = self._fake_parse(FULL_TEXT, failures=1)
        with patch.object(fulltext.guttersnipe, "parse", side_effect=fake_parse):
            with self.assertRaises(FullTextError) as ctx:
                fulltext.load_pdf_markdown("paper-failed", self.pdf_path)
        self.assertEqual(ctx.exception.category, "extract")
        self.assertFalse(fulltext.cache_dir_for("paper-failed").exists())
        with patch.object(fulltext.guttersnipe, "parse", side_effect=RuntimeError("secret parser detail")):
            with self.assertRaises(FullTextError) as raised:
                fulltext.load_pdf_markdown("paper-error", self.pdf_path)
        self.assertNotIn("secret parser detail", raised.exception.message)
        self.assertFalse(fulltext.cache_dir_for("paper-error").exists())

    def test_extract_pdf_text_uses_guttersnipe_plain_local_mode(self) -> None:
        fake_parse, calls = self._fake_parse()
        with patch.object(fulltext.guttersnipe, "parse", side_effect=fake_parse):
            text = fulltext.extract_pdf_text(self.pdf_path)
        self.assertEqual(text, FULL_TEXT)
        self.assertEqual(len(calls), 1)
        kwargs = calls[0]
        self.assertTrue(kwargs["plain"])
        self.assertFalse(kwargs["write_files"])
        self.assertFalse(kwargs["image_summary"])
        self.assertFalse(kwargs["include_blocks"])
        self.assertEqual(kwargs["workers"], 1)
        empty_parse, _ = self._fake_parse("   ")
        with patch.object(fulltext.guttersnipe, "parse", side_effect=empty_parse):
            with self.assertRaises(FullTextError) as ctx:
                fulltext.extract_pdf_text(self.pdf_path)
        self.assertEqual(ctx.exception.category, "extract")

    def test_extract_jats_text_uses_body_not_abstract_or_back_matter(self) -> None:
        xml = jats_xml(
            "<sec><title>Methods</title><p>We used a synthetic algorithm.</p></sec>"
            "<sec><title>Results</title><p>The method improved accuracy.</p></sec>"
        )
        text = fulltext.extract_jats_text(xml)
        self.assertIn("Methods", text)
        self.assertIn("We used a synthetic algorithm.", text)
        self.assertIn("The method improved accuracy.", text)
        self.assertNotIn("ABSTRACT SENTINEL", text)
        self.assertNotIn("REFERENCE SENTINEL", text)

    def test_fetch_europepmc_full_text_reads_jats_body(self) -> None:
        body = "Europe PMC body evidence. " * 30
        responses = [
            json.dumps({"resultList": {"result": [{"pmcid": "PMC123456"}]}}).encode(),
            jats_xml(f"<sec><p>{body}</p></sec>").encode(),
        ]
        urls: list[str] = []

        def fake_get(url: str, timeout: int = 20) -> bytes:
            urls.append(url)
            return responses.pop(0)

        with patch.object(fulltext, "_http_get_bytes", side_effect=fake_get):
            text = fulltext.fetch_europepmc_full_text("10.1000/example")
        self.assertIsNotNone(text)
        self.assertIn("Europe PMC body evidence.", text or "")
        self.assertIn("DOI", urllib.parse.unquote(urls[0]))
        self.assertTrue(urls[1].endswith("/PMC123456/fullTextXML"))

    def test_load_full_text_prefers_cached_local_markdown_and_skips_network(self) -> None:
        record = {"paperId": "p", "fileName": "cached.pdf", "status": "ready"}
        cached = fulltext.CachedMarkdown(
            text="Local article body", images=("extracted_assets/a.png",), cache_hit=True
        )
        with (
            patch.object(fulltext, "_local_pdf_markdown", return_value=(cached, record)) as local,
            patch.object(fulltext.pdf_lookup, "lookup_open_access") as lookup,
            patch.object(fulltext.pdfstore, "ensure_download") as ensure,
            patch.object(fulltext, "fetch_europepmc_full_text") as xml,
        ):
            result = fulltext.load_full_text("p")
        self.assertEqual(result.source, "local_pdf")
        self.assertEqual(result.text, "Local article body")
        self.assertEqual(result.local_pdf, record)
        self.assertTrue(result.cache_hit)
        local.assert_called_once_with("p", None)
        lookup.assert_not_called()
        ensure.assert_not_called()
        xml.assert_not_called()

    def test_load_full_text_downloads_cached_open_access_pdf_when_no_local_pdf(self) -> None:
        record = {"paperId": "p", "fileName": "downloaded.pdf", "status": "ready"}
        url = "https://example.org/open-access/paper.pdf"
        cached = fulltext.CachedMarkdown(text=FULL_TEXT, images=(), cache_hit=False)
        with (
            patch.object(
                fulltext, "_local_pdf_markdown", side_effect=[None, (cached, record)]
            ) as local,
            patch.object(
                fulltext.store,
                "get_paper_pdf_info",
                return_value={"doi": "10.1000/example", "pdfUrl": url, "oaUrl": None},
            ),
            patch.object(
                fulltext.pdfstore,
                "ensure_download",
                return_value={"ok": True, "cached": False, "localPdf": record},
            ) as ensure,
            patch.object(fulltext.pdf_lookup, "lookup_open_access") as lookup,
            patch.object(fulltext, "fetch_europepmc_full_text") as xml,
        ):
            result = fulltext.load_full_text("p", "test.db")
        self.assertEqual(result.source, "open_access_pdf")
        self.assertEqual(result.text, FULL_TEXT)
        self.assertEqual(result.local_pdf, record)
        self.assertFalse(result.cache_hit)
        self.assertEqual(local.call_count, 2)
        ensure.assert_called_once_with("p", url, "test.db", opener=None)
        lookup.assert_not_called()
        xml.assert_not_called()

    def test_load_full_text_discovers_pdf_then_falls_back_to_europepmc_xml(self) -> None:
        url = "https://example.org/new/paper.pdf"
        record = {"paperId": "p", "fileName": "new.pdf", "status": "ready"}
        cached = fulltext.CachedMarkdown(text=FULL_TEXT, images=(), cache_hit=False)
        with (
            patch.object(
                fulltext, "_local_pdf_markdown", side_effect=[None, (cached, record)]
            ),
            patch.object(
                fulltext.store,
                "get_paper_pdf_info",
                return_value={"doi": "10.1000/example", "pdfUrl": None, "oaUrl": None},
            ),
            patch.object(
                fulltext.pdf_lookup,
                "lookup_open_access",
                return_value={"ok": True, "pdfUrl": url, "oaUrl": "https://doi.org/10.1000/example"},
            ) as lookup,
            patch.object(fulltext.store, "set_pdf_cache") as set_cache,
            patch.object(
                fulltext.pdfstore,
                "ensure_download",
                return_value={"ok": True, "cached": False, "localPdf": record},
            ) as ensure,
            patch.object(fulltext, "fetch_europepmc_full_text") as xml,
        ):
            result = fulltext.load_full_text("p", "test.db")
        self.assertEqual(result.source, "open_access_pdf")
        lookup.assert_called_once_with("10.1000/example")
        set_cache.assert_called_once_with(
            "p", url, "https://doi.org/10.1000/example", "test.db", full_state=False
        )
        ensure.assert_called_once_with("p", url, "test.db", opener=None)
        xml.assert_not_called()

    def test_load_full_text_falls_back_to_xml_and_fails_clearly_without_any_full_text(self) -> None:
        with (
            patch.object(fulltext, "_local_pdf_markdown", return_value=None),
            patch.object(
                fulltext.store,
                "get_paper_pdf_info",
                return_value={"doi": "10.1000/example", "pdfUrl": None, "oaUrl": None},
            ),
            patch.object(
                fulltext.pdf_lookup, "lookup_open_access", return_value={"ok": True, "pdfUrl": None}
            ),
            patch.object(fulltext.store, "set_pdf_cache"),
            patch.object(fulltext, "fetch_europepmc_full_text", return_value=FULL_TEXT) as xml,
        ):
            result = fulltext.load_full_text("p", "test.db")
        self.assertEqual(result.source, "europepmc_xml")
        self.assertEqual(result.text, FULL_TEXT)
        self.assertIsNone(result.local_pdf)
        xml.assert_called_once_with("10.1000/example", timeout=20)

        with (
            patch.object(fulltext, "_local_pdf_markdown", return_value=None),
            patch.object(
                fulltext.store,
                "get_paper_pdf_info",
                return_value={"doi": "10.1000/example", "pdfUrl": None, "oaUrl": None},
            ),
            patch.object(
                fulltext.pdf_lookup, "lookup_open_access", return_value={"ok": True, "pdfUrl": None}
            ),
            patch.object(fulltext.store, "set_pdf_cache"),
            patch.object(fulltext, "fetch_europepmc_full_text", return_value=None),
        ):
            with self.assertRaises(FullTextError) as ctx:
                fulltext.load_full_text("p", "test.db")
        self.assertEqual(ctx.exception.category, "unavailable")
        self.assertIn("无法获取论文全文", ctx.exception.message)


class InsightSerializationTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.db = Path(self.tmp.name) / "test.db"
        seed_test_database(self.db)
        self.addCleanup(dispose_engine, self.db)

    def test_supplementary_url_and_insight_fields_are_serialized_by_the_state_api(self) -> None:
        with open_session(self.db) as session:
            row = session.scalars(select(Paper).where(Paper.pool_only.is_(True))).first()
            self.assertIsNotNone(row)
            paper_id = row.id
            session.add(PaperInsight(
                paper_id=paper_id,
                supplementary_url="https://example.org/supplementary.pdf",
                model="model-x",
                method_generated_at="2026-12-19T00:00:00Z",
            ))
            session.commit()
        state = store.get_state(self.db)
        target = next(paper for paper in state["papers"] if paper["id"] == paper_id)
        self.assertEqual(target["supplementaryUrl"], "https://example.org/supplementary.pdf")
        self.assertEqual(target["insightModel"], "model-x")
        self.assertEqual(target["methodGeneratedAt"], "2026-12-19T00:00:00Z")
        self.assertNotIn("supplementaryUrl", state["papers"][0])
        self.assertEqual(state["papers"][0]["id"], "echosv")


if __name__ == "__main__":
    unittest.main()
