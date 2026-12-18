"""按需调用 pydantic-ai 翻译论文摘要，支持可配置的 provider 与 endpoint。

Only ``/api/translate`` invokes this module; no pre-translation.  Errors are
classified into user-facing categories and never include API keys, URLs with
credentials or raw request headers.
"""

from __future__ import annotations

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


class TranslationError(RuntimeError):
    """A classified, safe-to-display translation failure."""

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


def _classify(exc: Exception) -> TranslationError:
    """Map provider exceptions to a safe category; never echo the raw message."""
    name = type(exc).__name__.lower()
    text = str(exc).lower()
    if any(token in name or token in text for token in ("401", "403", "authentication", "unauthorized", "permission")):
        return TranslationError("key", "API Key 无效或没有权限")
    if any(token in name or token in text for token in ("404", "model", "not found")):
        return TranslationError("model", "模型不存在或名称不正确")
    if any(token in name or token in text for token in ("429", "rate", "quota")):
        return TranslationError("rate", "请求过于频繁或额度不足，请稍后再试")
    if any(token in name or token in text for token in ("timeout", "connect", "network", "api connection", "apiconnection")):
        return TranslationError("connection", "连接失败，请检查网络与 Base URL")
    return TranslationError("unknown", "翻译服务暂时不可用，请稍后重试")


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
