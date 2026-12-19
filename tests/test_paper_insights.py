"""Offline tests for AI-generated methods/contribution insights and supplementary metadata."""

from __future__ import annotations

import asyncio
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import AsyncMock, MagicMock, patch

from fastapi.testclient import TestClient
from sqlalchemy import select

from dailypaper import aiproviders, store
from dailypaper.ai import TranslationError, generate_insight
from dailypaper.api import create_app
from dailypaper.db import AppSetting, Paper, PaperInsight, dispose_engine, open_session
from tests.factories import seed_test_database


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

    def test_interpret_generates_and_caches_without_reordering(self) -> None:
        paper_id = self._candidate_id()
        with TestClient(create_app(self.db)) as client:
            before = client.get("/api/data").json()
            daily = client.post(
                "/api/daily-recommendations/ensure", json={"date": "2026-12-18"}
            ).json()
            ids_before = [paper["id"] for paper in before["papers"]]
            snapshot_before = daily["dailyRecommendations"][0]["recommendedIds"]
            recommendation_before = before["recommendation"]
            hints_before = before["hints"]
            target_before = next(paper for paper in before["papers"] if paper["id"] == paper_id)
            self.assertEqual(target_before["method"], "")
            self.assertEqual(target_before["contribution"], "")

            with patch(
                "dailypaper.api.generate_insight",
                new=AsyncMock(return_value="方法解读：基于摘要中的算法与实验设计。"),
            ) as mock:
                response = client.post(
                    "/api/interpret", json={"paperId": paper_id, "field": "method"}
                )
            self.assertEqual(response.status_code, 200, response.text)
            payload = response.json()
            self.assertTrue(payload["ok"])
            self.assertFalse(payload["cached"])
            self.assertEqual(payload["field"], "method")
            self.assertEqual(payload["text"], "方法解读：基于摘要中的算法与实验设计。")
            self.assertEqual(payload["model"], "deepseek-v4.1-flash")
            mock.assert_awaited_once()
            args = mock.await_args.args
            self.assertEqual(args[1], "method")
            self.assertEqual(args[2]["apiKey"], "sk-legacy-9999")
            self.assertTrue(args[0]["title"])
            self.assertTrue(args[0]["abstract"])

            after = client.get("/api/data").json()
            target = next(paper for paper in after["papers"] if paper["id"] == paper_id)
            self.assertEqual(target["method"], "方法解读：基于摘要中的算法与实验设计。")
            self.assertEqual(target["contribution"], "")
            self.assertTrue(target["methodGeneratedAt"])
            self.assertEqual(target["insightModel"], "deepseek-v4.1-flash")
            self.assertNotIn("contributionGeneratedAt", target)
            self.assertEqual([paper["id"] for paper in after["papers"]], ids_before)
            self.assertEqual(
                after["dailyRecommendations"][0]["recommendedIds"], snapshot_before
            )
            self.assertEqual(after["dailyRecommendations"], daily["dailyRecommendations"])
            self.assertEqual(after["recommendation"], recommendation_before)
            self.assertEqual(after["hints"], hints_before)

            with patch(
                "dailypaper.api.generate_insight",
                new=AsyncMock(return_value="不应被调用"),
            ) as cached_mock:
                cached = client.post(
                    "/api/interpret", json={"paperId": paper_id, "field": "method"}
                )
            self.assertEqual(cached.status_code, 200, cached.text)
            self.assertTrue(cached.json()["cached"])
            self.assertEqual(cached.json()["text"], payload["text"])
            self.assertEqual(cached.json()["model"], "deepseek-v4.1-flash")
            cached_mock.assert_not_awaited()

            with patch(
                "dailypaper.api.generate_insight",
                new=AsyncMock(return_value="贡献解读：主要结论与关键发现。"),
            ) as contribution_mock:
                contribution = client.post(
                    "/api/interpret", json={"paperId": paper_id, "field": "contribution"}
                )
            self.assertEqual(contribution.status_code, 200, contribution.text)
            self.assertEqual(contribution_mock.await_args.args[1], "contribution")
            after_both = client.get("/api/data").json()
            target = next(paper for paper in after_both["papers"] if paper["id"] == paper_id)
            self.assertEqual(target["contribution"], "贡献解读：主要结论与关键发现。")
            self.assertTrue(target["contributionGeneratedAt"])
            self.assertEqual([paper["id"] for paper in after_both["papers"]], ids_before)
            self.assertEqual(after_both["recommendation"], recommendation_before)

    def test_interpret_validates_field_paper_and_errors(self) -> None:
        paper_id = self._candidate_id()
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

            with patch(
                "dailypaper.api.generate_insight",
                new=AsyncMock(side_effect=TranslationError("key", "API Key 无效或没有权限")),
            ):
                key_error = client.post(
                    "/api/interpret", json={"paperId": paper_id, "field": "method"}
                )
            self.assertEqual(key_error.status_code, 400)
            self.assertEqual(key_error.json()["error"], "API Key 无效或没有权限")

            with patch(
                "dailypaper.api.generate_insight",
                new=AsyncMock(side_effect=TranslationError("connection", "连接失败，请检查网络与 Base URL")),
            ):
                connection_error = client.post(
                    "/api/interpret", json={"paperId": paper_id, "field": "contribution"}
                )
            self.assertEqual(connection_error.status_code, 502)
            self.assertEqual(connection_error.json()["error"], "连接失败，请检查网络与 Base URL")

            state = client.get("/api/data").json()
            target = next(paper for paper in state["papers"] if paper["id"] == paper_id)
            self.assertEqual(target["method"], "")
            self.assertEqual(target["contribution"], "")
            self.assertNotIn("methodGeneratedAt", target)
            self.assertNotIn("contributionGeneratedAt", target)

            with open_session(self.db) as session:
                row = session.get(Paper, paper_id)
                row.abstract = ""
                session.commit()
            empty = client.post(
                "/api/interpret", json={"paperId": paper_id, "field": "method"}
            )
            self.assertEqual(empty.status_code, 400)
            self.assertIn("摘要", empty.json()["error"])

    def test_interpret_requires_configured_default_provider(self) -> None:
        paper_id = self._candidate_id()
        aiproviders.migrate_legacy(self.db)
        active = aiproviders.get_active(self.db)
        self.assertIsNotNone(active)
        aiproviders.update_provider(active["id"], {"clearApiKey": True}, self.db)
        with TestClient(create_app(self.db)) as client:
            with patch("dailypaper.api.generate_insight", new=AsyncMock()) as mock:
                response = client.post(
                    "/api/interpret", json={"paperId": paper_id, "field": "method"}
                )
            self.assertEqual(response.status_code, 400)
            self.assertIn("配置", response.json()["error"])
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
            "abstract": "We used a synthetic algorithm and a controlled experiment.",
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

    def test_method_and_contribution_use_distinct_grounded_instructions(self) -> None:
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
            self.assertIn("仅依据", instructions)
            self.assertIn("不要推测", instructions)

        method_prompt = method_instance.run.await_args.args[0]
        contribution_prompt = contribution_instance.run.await_args.args[0]
        for prompt in (method_prompt, contribution_prompt):
            self.assertIn(self.paper["title"], prompt)
            self.assertIn(self.paper["abstract"], prompt)
        self.assertIn("方法", method_prompt)
        self.assertIn("贡献", contribution_prompt)

    def test_empty_output_and_missing_abstract_are_safe_errors(self) -> None:
        with self.assertRaises(TranslationError) as empty:
            self._generate("method", output="   ")
        self.assertEqual(empty.exception.category, "empty")

        with self.assertRaises(TranslationError) as missing:
            asyncio.run(generate_insight({**self.paper, "abstract": ""}, "method", self.provider))
        self.assertEqual(missing.exception.category, "input")

        with self.assertRaises(TranslationError) as bad_field:
            asyncio.run(generate_insight(self.paper, "title", self.provider))
        self.assertEqual(bad_field.exception.category, "input")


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
