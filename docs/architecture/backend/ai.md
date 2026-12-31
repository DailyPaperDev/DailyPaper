# 后端分层：AI Provider、模型发现与单轮任务

`dailypaper-ai` 只负责 AI provider 配置校验、模型构建、动态代理传输、单轮任务与会话无关的文本任务；不承载 Agent 多轮工具循环、工具协议或 Agent 事件流（由 `dailypaper-agent` 负责）。

## Provider 与传输

- 支持的 provider 类型为 `openai-compatible`（OpenAI Responses 兼容，保留旧行为）、`openai-completions`（OpenAI Chat Completions 兼容）、`anthropic` 与 `gemini`，各自提供默认 Base URL；存储层 `ai_providers.provider_type` 同步允许这四种值，既有 `openai-compatible` 记录继续走 Responses。配置校验检查非空 Key/Base URL/模型、HTTP(S) URL 合法性、字段长度上限（`MAX_FIELD = 300`、`MAX_URL = 2000`），以及可选 `context_window`/`max_output_tokens`（须为 u32 正整数 `1..=4_294_967_295`，同时提供时输出必须小于上下文）。
- `AiProviderConfig` 支持可选 `context_window`、`max_output_tokens` 与 `with_limits(...)`；`dailypaper-api::provider_config` 和 Agent 运行时按当前选中模型从存储的 `model_specs` 解析长度并注入配置。配置了 `max_output_tokens` 时，`complete_with_http_client` 通过 `CompletionRequest::max_tokens` 将单次输出上限传给单轮任务；`dailypaper-ai` 只透传显式长度配置，不推导 compact 策略——`context_window` 决定 compact 阈值（缺失时沿用旧版 48K/32K/12K 回退，不受 `max_output_tokens` 影响），`max_output_tokens` 约束有效输出与摘要输出上限、配置上下文窗口时还影响输入/历史预算与尾部保留的语义均由 `dailypaper-agent::CompactPolicy` 负责；Agent 侧在仅配置上下文时推导默认输出上限（`context_window = 1` 不下发 `max_tokens: 0`），并在 LLM compact 摘要请求中按上下文裁剪输入预算、收敛输出上限；`Debug` 输出包含长度字段但继续脱敏 Key。
- `AiProviderConfig::supports_prompt_cache_retention` 仅对原生 OpenAI（`api.openai.com`）、Anthropic 与 Gemini 返回 true；自定义 OpenAI-compatible/completions 端点省略 `prompt_cache_retention`，避免 OpenCode 等 portable Responses 网关返回 400；会话级 `prompt_cache_key` 仍可用于前缀缓存路由。
- API Key 仅保存在本地数据库；`mask_key` 只返回尾部掩码或“已配置”，`AiProviderConfig` 的 `Debug` 实现将 Key 替换为 `REDACTED`；公开响应/日志/错误不得包含明文 Key。
- `completion_model` 返回 `DynModel<Completion>`：`openai-compatible` 使用 Rig Responses API（`/responses`），`openai-completions` 使用 Chat 路由的 `completion`（`/chat/completions`），`anthropic` 使用 Messages，`gemini` 使用 Gemini completion；供单轮任务和 `dailypaper-agent` 复用。`complete` 执行单轮系统提示 + 用户提示完成。
- 自定义 `DynamicReqwestClient` 每次请求从 `dailypaper-net::SharedClient` 获取当前代理客户端，代理切换后立即生效；`opencode.ai`（含子域）的 base URL 通过中间件注入 `x-opencode-session: dailypaper` 请求头，旧 `openai-compatible` 配置走 Responses 端点。
- `map_provider_error`/错误分类将 Rig/HTTP 错误映射为安全 `AiError` 与 `AiErrorCategory`，`AiErrorCategory::as_str` 供上层复用；错误文本不包含密钥或完整响应体。

## 模型发现

- Tauri IPC 命令 `discover_ai_models` 接收 `{ input }`，`input` 支持 camelCase 可选字段 `providerId`、`providerType`、`baseUrl` 与 `apiKey`，返回 `{ models, truncated, total }`。提供 `providerId` 时从本地存储读取已保存 Provider，并以保存的类型/Base URL/Key 作为缺省值；非空显式字段优先覆盖对应保存值。未提供 `providerId` 时必须显式给出 `providerType`、`baseUrl` 与 `apiKey`。
- `dailypaper-ai::discover_models` 按类型通过 Rig 调用模型列表接口：两种 OpenAI 兼容类型使用 OpenAI `/models`，Anthropic 使用分页 `/v1/models`，Gemini 使用 `/v1beta/models` 列表。请求走共享动态代理客户端，整体超时为 15 秒，超时返回安全的连接错误。
- 发现结果会裁剪空白、丢弃空 ID 与重复 ID 并保持首次出现顺序；`total` 为去重后的总数，超过 500 条时仅返回前 500 条并置 `truncated = true`。每个模型包含 `id` 及可选的 `name`、`contextWindow`、`maxOutputTokens`、`kind`，空字段省略。
- 后端发现逻辑无持久化副作用，不会自动保存或覆盖 Provider 模型配置；是否应用候选由前端在用户确认后写回。API Key 仅用于出站请求，`DiscoverAiModelsRequest` 与 `AiModelDiscoveryInput` 的 `Debug` 输出均脱敏为 `REDACTED`；认证/网络/响应错误经统一错误映射，返回不包含明文 Key 或完整响应体的安全信息，IPC 响应也不会回传 Key。

## 单轮任务

- 摘要与标题翻译：`translate_paper(field=abstract|title)` 由上层分别加锁并写入独立缓存，不互相覆盖；未配置 provider 时返回安全错误，由前端引导到设置页。
- 全文解读：基于 `FullTextService` 提供的全文生成方法与贡献要点；没有可用全文时返回明确错误，不用摘要静默替代。
- 推荐偏好扩展：解析/验证模型返回的 JSON 偏好关键词/描述，写入推荐偏好记录；模型/网络失败保留原偏好并返回可展示错误。
- 提供商连接测试通过实际 completion 请求验证 URL、Key 与模型可用性。

## 测试入口

- `dailypaper-ai/tests/` 覆盖 provider 类型解析、校验/脱敏/错误分类、上下文与输出长度校验（正整数与输出小于上下文）、共享 `completion_model` 的动态模型构建、OpenAI Responses 与 Chat Completions 路径差异及请求体 `max_output_tokens`/`max_tokens` 限制断言、mock HTTP 的翻译/解读/偏好扩展、模型发现（OpenAI 两种类型、Anthropic 分页、Gemini 列表、去重、500 条截断与 `total`/`truncated`、错误脱敏）、OpenCode 域名 `x-opencode-session: dailypaper` 与 `/responses` 路径断言、动态代理客户端以及错误映射。
