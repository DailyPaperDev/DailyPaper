# 后端分层：AI Provider 与单轮任务

`dailypaper-ai` 只负责 AI provider 配置校验、模型构建、动态代理传输、单轮任务与会话无关的文本任务；不承载 Agent 多轮工具循环、工具协议或 Agent 事件流（由 `dailypaper-agent` 负责）。

## Provider 与传输

- 支持的 provider 类型为 `openai-compatible`、`anthropic` 与 `gemini`，各自提供默认 Base URL。配置校验检查非空 Key/Base URL/模型、HTTP(S) URL 合法性、字段长度上限（`MAX_FIELD = 300`、`MAX_URL = 2000`）。
- API Key 仅保存在本地数据库；`mask_key` 只返回尾部掩码或“已配置”，`AiProviderConfig` 的 `Debug` 实现将 Key 替换为 `REDACTED`；公开响应/日志/错误不得包含明文 Key。
- `completion_model` 返回 `DynModel<Completion>`，统一构建 OpenAI-compatible Responses、Anthropic Messages 与 Gemini 模型，供单轮任务和 `dailypaper-agent` 复用；`complete` 执行单轮系统提示 + 用户提示完成。
- 自定义 `DynamicReqwestClient` 每次请求从 `dailypaper-net::SharedClient` 获取当前代理客户端，代理切换后立即生效；OpenAI-compatible 的 `opencode.ai`（含子域）base URL 通过中间件注入 `x-opencode-session: dailypaper` 请求头并走 Responses 端点。
- `map_provider_error`/错误分类将 Rig/HTTP 错误映射为安全 `AiError` 与 `AiErrorCategory`，`AiErrorCategory::as_str` 供上层复用；错误文本不包含密钥或完整响应体。

## 单轮任务

- 摘要与标题翻译：`translate_paper(field=abstract|title)` 由上层分别加锁并写入独立缓存，不互相覆盖；未配置 provider 时返回安全错误，由前端引导到设置页。
- 全文解读：基于 `FullTextService` 提供的全文生成方法与贡献要点；没有可用全文时返回明确错误，不用摘要静默替代。
- 推荐偏好扩展：解析/验证模型返回的 JSON 偏好关键词/描述，写入推荐偏好记录；模型/网络失败保留原偏好并返回可展示错误。
- 提供商连接测试通过实际 completion 请求验证 URL、Key 与模型可用性。

## 测试入口

- `dailypaper-ai/tests/` 覆盖 provider 校验/脱敏/错误分类、共享 `completion_model` 的动态模型构建、mock HTTP 的翻译/解读/偏好扩展、OpenCode 域名 `x-opencode-session: dailypaper` 与 `/responses` 路径断言、动态代理客户端以及错误映射。
