import { describe, expect, it } from "vitest";
import {
  AI_PROVIDER_PRESETS,
  findAiProviderPreset,
  type AiProviderPresetType,
} from "../../../src/domain/aiProviderPresets";

const EXPECTED_PRESETS: Array<{
  id: string;
  name: string;
  providerType: AiProviderPresetType;
  baseUrl: string;
}> = [
  { id: "opencode-go", name: "OpenCode Go", providerType: "openai-compatible", baseUrl: "https://opencode.ai/zen/go/v1" },
  { id: "openai", name: "OpenAI", providerType: "openai-completions", baseUrl: "https://api.openai.com/v1" },
  { id: "anthropic", name: "Anthropic", providerType: "anthropic", baseUrl: "https://api.anthropic.com" },
  { id: "gemini", name: "Google Gemini", providerType: "gemini", baseUrl: "https://generativelanguage.googleapis.com" },
  { id: "deepseek", name: "DeepSeek", providerType: "openai-completions", baseUrl: "https://api.deepseek.com" },
  { id: "openrouter", name: "OpenRouter", providerType: "openai-completions", baseUrl: "https://openrouter.ai/api/v1" },
  { id: "moonshot", name: "Moonshot AI", providerType: "openai-completions", baseUrl: "https://api.moonshot.ai/v1" },
  { id: "moonshot-cn", name: "Moonshot AI CN", providerType: "openai-completions", baseUrl: "https://api.moonshot.cn/v1" },
  { id: "zai", name: "Z.ai", providerType: "openai-completions", baseUrl: "https://api.z.ai/api/coding/paas/v4" },
  { id: "zai-cn", name: "Z.ai CN", providerType: "openai-completions", baseUrl: "https://open.bigmodel.cn/api/coding/paas/v4" },
  { id: "minimax", name: "MiniMax", providerType: "anthropic", baseUrl: "https://api.minimax.io/anthropic" },
  { id: "minimax-cn", name: "MiniMax CN", providerType: "anthropic", baseUrl: "https://api.minimaxi.com/anthropic" },
  { id: "groq", name: "Groq", providerType: "openai-completions", baseUrl: "https://api.groq.com/openai/v1" },
  { id: "mistral", name: "Mistral", providerType: "openai-completions", baseUrl: "https://api.mistral.ai/v1" },
  { id: "together", name: "Together AI", providerType: "openai-completions", baseUrl: "https://api.together.ai/v1" },
  { id: "xai", name: "xAI", providerType: "openai-completions", baseUrl: "https://api.x.ai/v1" },
  { id: "nvidia", name: "NVIDIA NIM", providerType: "openai-completions", baseUrl: "https://integrate.api.nvidia.com/v1" },
  { id: "cerebras", name: "Cerebras", providerType: "openai-completions", baseUrl: "https://api.cerebras.ai/v1" },
  { id: "huggingface", name: "Hugging Face", providerType: "openai-completions", baseUrl: "https://router.huggingface.co/v1" },
];

describe("AI provider presets", () => {
  it("has unique non-empty identifiers and required fields", () => {
    expect(AI_PROVIDER_PRESETS).toHaveLength(19);
    expect(new Set(AI_PROVIDER_PRESETS.map((preset) => preset.id)).size).toBe(AI_PROVIDER_PRESETS.length);

    for (const preset of AI_PROVIDER_PRESETS) {
      expect(preset.id.trim(), preset.id).not.toBe("");
      expect(preset.name.trim(), preset.id).not.toBe("");
      expect(preset.baseUrl.trim(), preset.id).not.toBe("");
      expect(["openai-completions", "openai-compatible", "anthropic", "gemini"]).toContain(preset.providerType);
    }
  });

  it("uses valid http(s) base URLs", () => {
    for (const preset of AI_PROVIDER_PRESETS) {
      const url = new URL(preset.baseUrl);
      expect(["http:", "https:"], preset.id).toContain(url.protocol);
      expect(url.hostname, preset.id).not.toBe("");
    }
  });

  it("includes the major providers with their expected protocols and endpoints", () => {
    for (const expected of EXPECTED_PRESETS) {
      expect(AI_PROVIDER_PRESETS.find((preset) => preset.id === expected.id)).toEqual(expected);
    }
  });

  it("finds presets by id and returns undefined for unknown ids", () => {
    expect(findAiProviderPreset("openrouter")).toEqual(EXPECTED_PRESETS.find((preset) => preset.id === "openrouter"));
    expect(findAiProviderPreset("opencode-go")).toEqual(EXPECTED_PRESETS.find((preset) => preset.id === "opencode-go"));
    expect(findAiProviderPreset("not-a-real-provider")).toBeUndefined();
    expect(findAiProviderPreset("")).toBeUndefined();
  });
});
