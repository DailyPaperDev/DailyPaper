"""按需调用 pydantic-ai + OpenCode Go (DeepSeek V4.1 Flash) 翻译论文摘要。"""

from __future__ import annotations

from openai import AsyncOpenAI
from pydantic_ai import Agent, ModelSettings
from pydantic_ai.models.openai import OpenAIResponsesModel
from pydantic_ai.providers.openai import OpenAIProvider

from dailypaper.config import AI_BASE_URL, AI_MODEL, AI_SESSION_HEADER


TRANSLATION_INSTRUCTIONS = (
    "你是严谨的基因组学与计算生物学论文翻译助手。"
    "请准确、完整、通顺地把英文摘要翻译成简体中文；保留基因、蛋白、软件、算法、数据集、方法名的准确表达，"
    "必要时在括号中保留英文原名。不要总结、不要省略、不要添加原文没有的信息，也不要输出解释或 Markdown。"
    "只输出译文正文。"
)


async def translate_abstract(text: str, api_key: str) -> str:
    """仅由 /api/translate 的显式点击请求调用；不用于预翻译。"""
    source = (text or "").strip()
    if not source:
        raise ValueError("论文没有可翻译的摘要")
    client = AsyncOpenAI(
        api_key=api_key,
        base_url=AI_BASE_URL,
        default_headers={"x-opencode-session": AI_SESSION_HEADER},
        timeout=120,
        max_retries=1,
    )
    try:
        provider = OpenAIProvider(openai_client=client)
        model = OpenAIResponsesModel(AI_MODEL, provider=provider)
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
            raise RuntimeError("模型返回了空译文")
        return translated
    finally:
        await client.close()
