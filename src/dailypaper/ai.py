"""按需调用 pydantic-ai：摘要翻译、全文方法/贡献解读与推荐偏好扩展。

Methods/contribution insights require the paper's full text and never fall back
to the raw abstract. Errors are classified into user-facing categories and never
include API keys, URLs with credentials or raw request headers.
"""

from __future__ import annotations

import json
import re
from typing import Any

from openai import AsyncOpenAI
from pydantic_ai import Agent, ModelSettings
from pydantic_ai.models.anthropic import AnthropicModel
from pydantic_ai.models.google import GoogleModel
from pydantic_ai.models.openai import OpenAIResponsesModel
from pydantic_ai.providers.anthropic import AnthropicProvider
from pydantic_ai.providers.google import GoogleProvider
from pydantic_ai.providers.openai import OpenAIProvider

from dailypaper.config import AI_SESSION_HEADER

TRANSLATION_INSTRUCTIONS = (
    "你是严谨的基因组学与计算生物学论文翻译助手。"
    "请准确、完整、通顺地把英文摘要翻译成简体中文；保留基因、蛋白、软件、算法、数据集、方法名的准确表达，"
    "必要时在括号中保留英文原名。不要总结、不要省略、不要添加原文没有的信息，也不要输出解释或 Markdown。"
    "只输出译文正文。"
)


RECOMMENDATION_INSTRUCTIONS = (
    "你是严谨的学术论文推荐助手。请把用户提供的关键词和/或研究需求描述，整理成用于本地论文检索的关键词。"
    "只输出一个合法 JSON 对象，格式为 {\"keywords\": [\"关键词1\", \"关键词2\"], \"summary\": \"一句话概括\"}。"
    "keywords 给出 3–10 个简洁的中英文词或短语，贴近用户原意，不编造用户没有表达的方向；"
    "summary 不超过 80 个汉字。不要输出 Markdown 代码块、解释或额外文字。"
)


class TranslationError(RuntimeError):
    """A classified, safe-to-display AI failure."""

    def __init__(self, category: str, message: str) -> None:
        super().__init__(message)
        self.category = category
        self.message = message


def _model_for(provider: dict[str, Any]):
    """Build a pydantic-ai model from a private provider config."""
    kind = provider["providerType"]
    base_url = provider["baseUrl"]
    api_key = provider["apiKey"]
    model_name = provider["model"]
    if kind == "openai-compatible":
        headers = {}
        if "opencode.ai" in base_url:
            headers["x-opencode-session"] = AI_SESSION_HEADER
        client = AsyncOpenAI(
            api_key=api_key, base_url=base_url,
            default_headers=headers, timeout=120, max_retries=1,
        )
        return OpenAIResponsesModel(model_name, provider=OpenAIProvider(openai_client=client)), client
    if kind == "anthropic":
        provider_obj = AnthropicProvider(api_key=api_key, base_url=base_url)
        return AnthropicModel(model_name, provider=provider_obj), None
    if kind == "gemini":
        provider_obj = GoogleProvider(api_key=api_key, base_url=base_url)
        return GoogleModel(model_name, provider=provider_obj), None
    raise TranslationError("config", "不支持的 provider 类型")


def _classify(exc: Exception, *, service: str = "翻译") -> TranslationError:
    """Map provider exceptions to a safe category; never echo the raw message."""
    name = type(exc).__name__.lower()
    text = str(exc).lower()
    if any(token in name or token in text for token in ("401", "403", "authentication", "unauthorized", "permission")):
        return TranslationError("key", "API Key 无效或没有权限")
    if any(token in text for token in ("context length", "context_length", "maximum context", "too many tokens", "token limit", "context window")):
        return TranslationError("length", "论文全文超出模型的上下文长度限制，无法生成解读")
    if any(token in name or token in text for token in ("404", "model", "not found")):
        return TranslationError("model", "模型不存在或名称不正确")
    if any(token in name or token in text for token in ("429", "rate", "quota")):
        return TranslationError("rate", "请求过于频繁或额度不足，请稍后再试")
    if any(token in name or token in text for token in ("timeout", "connect", "network", "api connection", "apiconnection")):
        return TranslationError("connection", "连接失败，请检查网络与 Base URL")
    return TranslationError("unknown", f"{service}服务暂时不可用，请稍后重试")


async def translate_abstract(text: str, provider: dict[str, Any]) -> str:
    """Translate an abstract using the given private provider config."""
    source = (text or "").strip()
    if not source:
        raise TranslationError("input", "论文没有可翻译的摘要")
    if not provider.get("apiKey"):
        raise TranslationError("key", "请先在“设置”中配置 API Key")
    if not provider.get("baseUrl") or not provider.get("model"):
        raise TranslationError("config", "请先配置 Base URL 与模型")

    model, client = _model_for(provider)
    try:
        agent = Agent(
            model,
            output_type=str,
            instructions=TRANSLATION_INSTRUCTIONS,
            model_settings=ModelSettings(temperature=0.1),
            retries=1,
        )
        result = await agent.run(
            "请将下面的英文论文摘要完整翻译成简体中文。只输出译文：\n\n" + source
        )
        translated = str(result.output or "").strip()
        if not translated:
            raise TranslationError("empty", "模型返回了空译文")
        return translated
    except TranslationError:
        raise
    except Exception as exc:  # noqa: BLE001 - classify and hide provider details
        raise _classify(exc) from None
    finally:
        if client is not None:
            await client.close()


def _parse_recommendation_json(text: str) -> dict[str, Any]:
    """Extract the first JSON object from a model reply and validate its shape."""
    value = (text or "").strip()
    if value.startswith("```"):
        value = re.sub(r"^```(?:json)?\s*", "", value, flags=re.IGNORECASE)
        value = re.sub(r"\s*```$", "", value)
    start, end = value.find("{"), value.rfind("}")
    if start < 0 or end <= start:
        raise TranslationError("format", "AI 返回的推荐关键词格式无法解析")
    try:
        payload = json.loads(value[start:end + 1])
    except (TypeError, ValueError):
        raise TranslationError("format", "AI 返回的推荐关键词格式无法解析") from None
    if not isinstance(payload, dict):
        raise TranslationError("format", "AI 返回的推荐关键词格式无法解析")
    raw_keywords = payload.get("keywords")
    keywords: list[str] = []
    seen: set[str] = set()
    if isinstance(raw_keywords, list):
        for item in raw_keywords:
            if not isinstance(item, str):
                continue
            cleaned = " ".join(item.split()).strip().strip("\"'")
            if not cleaned or len(cleaned) > 40:
                continue
            key = cleaned.casefold()
            if key in seen:
                continue
            seen.add(key)
            keywords.append(cleaned)
            if len(keywords) >= 12:
                break
    if not keywords:
        raise TranslationError("empty", "AI 未返回可用的推荐关键词")
    summary = payload.get("summary")
    summary_text = " ".join(summary.split()).strip()[:240] if isinstance(summary, str) else ""
    return {"keywords": keywords, "summary": summary_text}


async def analyze_recommendation_profile(
    keywords: list[str],
    description: str,
    provider: dict[str, Any],
) -> dict[str, Any]:
    """Ask the configured AI provider to expand user recommendation intent.

    Called only when the reader explicitly enables AI recommendation. The API
    key stays inside the provider dict and is never included in prompts/errors.
    """
    keyword_text = "、".join(str(item).strip() for item in keywords or [] if str(item).strip())
    desc_text = str(description or "").strip()
    if not keyword_text and not desc_text:
        raise TranslationError("input", "请先填写推荐关键词或描述")
    if not provider.get("apiKey"):
        raise TranslationError("key", "请先在“设置”中配置 API Key")
    if not provider.get("baseUrl") or not provider.get("model"):
        raise TranslationError("config", "请先配置 Base URL 与模型")

    model, client = _model_for(provider)
    try:
        agent = Agent(
            model,
            output_type=str,
            instructions=RECOMMENDATION_INSTRUCTIONS,
            model_settings=ModelSettings(temperature=0.2),
            retries=1,
        )
        prompt = (
            "请根据以下用户推荐偏好输出 JSON：\n"
            f"关键词：{keyword_text or '（未提供）'}\n"
            f"描述：{desc_text or '（未提供）'}"
        )
        result = await agent.run(prompt)
        return _parse_recommendation_json(str(result.output or ""))
    except TranslationError:
        raise
    except Exception as exc:  # noqa: BLE001 - classify and hide provider details
        raise _classify(exc, service="AI 推荐") from None
    finally:
        if client is not None:
            await client.close()

INSIGHT_INSTRUCTIONS: dict[str, str] = {
    "method": (
        "你是严谨的基因组学与计算生物学论文解读助手。"
        "请依据用户提供的论文全文，用简体中文总结该研究的「方法」。"
        "用 3–6 个要点说明：使用了哪些算法、模型或工具，采用了哪些数据集，以及实验设计或分析流程。"
        "每个要点单独一行，以「- 」开头；不要输出标题、序号或其他说明，只输出要点列表。"
        "只写论文全文能够直接支持的信息；全文没有说明的细节不要推测或补全，必要时写「原文未说明」。"
        "基因、蛋白、软件、算法、数据集、方法名等专业术语保留英文原词，必要时在括号中简注中文；"
        "不要硬译、猜测或自问自答；"
        "只输出最终正文，不要包含思考过程或自我纠正。"
        "不要写研究结论或意义，不要使用其他 Markdown 格式。"
    ),
    "contribution": (
        "你是严谨的基因组学与计算生物学论文解读助手。"
        "请依据用户提供的论文全文，用简体中文总结该研究的「贡献」。"
        "用 2–5 个要点说明：主要结论、关键发现、支持结论的结果证据，以及这项工作的重要意义。"
        "每个要点单独一行，以「- 」开头；不要输出标题、序号或其他说明，只输出要点列表。"
        "只写论文全文能够直接支持的信息；全文没有说明的内容不要推测或编造，必要时写「原文未说明」。"
        "基因、蛋白、软件、算法、数据集、方法名等专业术语保留英文原词，必要时在括号中简注中文；"
        "不要硬译、猜测或自问自答；"
        "只输出最终正文，不要包含思考过程或自我纠正。"
        "不要展开方法细节，不要使用其他 Markdown 格式。"
    ),
}
INSIGHT_LABELS = {"method": "方法", "contribution": "贡献"}


async def generate_insight(paper: dict[str, Any], field: str, provider: dict[str, Any]) -> str:
    """Generate one Chinese methods/contribution insight from the paper's full text."""
    instructions = INSIGHT_INSTRUCTIONS.get(field)
    if instructions is None:
        raise TranslationError("input", "不支持的解读字段")
    title = str(paper.get("title") or "").strip()
    source = str(paper.get("fullText") or "").strip()
    if not source:
        raise TranslationError("input", "未提供论文全文，无法生成方法与贡献解读")
    if not provider.get("apiKey"):
        raise TranslationError("key", "请先在“设置”中配置 API Key")
    if not provider.get("baseUrl") or not provider.get("model"):
        raise TranslationError("config", "请先配置 Base URL 与模型")

    model, client = _model_for(provider)
    try:
        agent = Agent(
            model,
            output_type=str,
            instructions=instructions,
            model_settings=ModelSettings(temperature=0.1),
            retries=1,
        )
        prompt = (
            f"论文标题：{title}\n\n论文全文：\n{source}\n\n"
            f"请按要求只输出对「{INSIGHT_LABELS[field]}」的要点列表。"
        )
        result = await agent.run(prompt)
        output = str(result.output or "").strip()
        if not output:
            raise TranslationError("empty", "模型返回了空内容")
        return output
    except TranslationError:
        raise
    except Exception as exc:  # noqa: BLE001 - classify and hide provider details
        raise _classify(exc, service="AI 解读") from None
    finally:
        if client is not None:
            await client.close()
