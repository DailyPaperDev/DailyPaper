---
id: DP-002
title: 前端支持更多 AI provider，并可修改 API endpoint
status: in_progress
priority: P1
area: frontend/backend AI settings
created: 2026-12-18
dependencies: []
owner: workbuddy
branch: task/DP-002-ai-providers-endpoint
claimed_at: 2026-12-18
---

# DP-002 支持更多 AI provider 与可配置 API endpoint

## 目标

把当前单一的 OpenCode Go 翻译配置升级为可管理的 provider 配置：前端可以选择/新增 provider，修改 API endpoint（Base URL）和模型，设置对应 API Key，并在翻译时使用当前启用的 provider。

## 当前基线

- `src/dailypaper/config.py` 中 `AI_BASE_URL`、`AI_MODEL` 是固定常量。
- `src/dailypaper/ai.py` 使用 pydantic-ai 的 `OpenAIResponsesModel` 与 `OpenAIProvider`。
- `src/dailypaper/store.py` 只在本地 SQLite 的 `app_settings` 中保存单个 `opencode_go_api_key`。
- 前端 `src/pages/SettingsPage.vue` 目前只有单个 API Key 输入框、清除按钮和检查更新按钮。
- `/api/ai/settings` 只返回掩码提示、baseUrl 和 model；`/api/translate` 使用固定的 `AI_MODEL` 和固定 endpoint。

## 建议范围

1. 增加 provider 配置模型（建议 ORM 表 `ai_providers` 或等价结构），字段至少包含：显示名称、provider 类型、Base URL、模型、API Key（本地私有）、是否默认、创建/更新时间。
2. 支持至少一种 OpenAI-compatible 类型，并允许用户修改 Base URL；如有需要再增加 Anthropic/Gemini 等适配器。不同 provider 的请求头、响应格式和模型名由适配器处理。
3. 后端提供 provider 列表、创建、编辑、删除、测试连接、切换默认 provider 的 API；接口不得返回明文 Key，只返回掩码。
4. 兼容并迁移当前 `opencode_go_api_key`：升级后自动生成默认 provider，保留现有 Key、Base URL、模型；迁移失败不能丢失旧设置。
5. 前端设置页支持 provider 选择、新增/编辑/删除、Base URL、模型、API Key、保存和测试连接；保留当前浅色表单风格和已有按钮语义，不引入新的 UI 框架。
6. 翻译接口和 `reading` store 使用当前启用的 provider；错误信息要区分 Key 缺失、连接失败、模型错误，不泄露 Key 或完整请求头。
7. 更新 `README.md`、`docs/architecture.md`、API 文档和测试；新增 provider/迁移/掩码相关单元测试。

## 验收标准

- [ ] 前端可以在多个 provider 之间切换，修改 Base URL、模型和 API Key，并保存。
- [ ] 使用一个 OpenAI-compatible provider 可以完成一次摘要翻译；切换 provider 后翻译请求使用新的 endpoint/model。
- [ ] 测试连接不会修改当前默认 provider；失败时显示可理解的错误且不丢失已保存配置。
- [ ] 任何列表或状态接口都不返回明文 API Key；日志中也不出现 Key 或 Authorization 头。
- [ ] 原有单 Key 配置升级后仍可继续翻译，旧读者数据不丢失。
- [ ] 只允许 http/https 的 endpoint；拒绝空 URL、明显非法 URL 和超长字段。
- [ ] 现有 `npm run typecheck`、`npm run build` 和 Python 测试通过。

## 待确认

- 第一批具体支持哪些 provider（OpenAI-compatible、Anthropic、Gemini 等）。
- 是否允许每个 provider 配置多模型，还是当前仅一个默认模型。
- 删除正在使用的 provider 时，是阻止删除、要求先切换，还是自动回退到默认 provider。
- 是否需要从环境变量读取 Key（适合无界面/服务器场景），以及环境变量与本地设置页的优先级。
