---
id: DP-019
title: 设置页 AI 功能开关与界面裁剪
status: in_progress
priority: P1
area: backend/settings/frontend/ai
created: 2026-12-19
dependencies:
  - DP-012
  - DP-018
owner: Claude
branch: task/DP-019-ai-feature-toggles
claimed_at: 2026-12-19
---

# DP-019 设置页 AI 功能开关与界面裁剪

## 目标

在设置页提供用户可见的 AI 功能开关（摘要翻译、AI 总结与解读、AI 推荐偏好辅助），持久化到本地设置并同步到前端缓存；关闭某项功能时隐藏对应前端入口/内容，后端对应接口拒绝调用而不访问模型。

## 范围

1. 后端 `AppSetting` 持久化 `aiFeatures`（缺省全开，兼容旧数据），新增 `GET/POST /api/ai/features`；bootstrap、偏好页与状态签名包含功能开关。
2. 关闭开关后的后端约束：`POST /api/translate`、`POST /api/interpret` 与启用 AI 的 `POST /api/recommendation/profile` 返回安全 400，不调用模型；推荐计算忽略已关闭的 AI 推荐扩展词，回退本地关键词/描述匹配。
3. 设置页新增 AI 功能开关区域（保留既有 provider 配置与 IDs），切换后持久化并 toast；内容缓存记录开关，修改后已打开页面生效。
4. 前端裁剪：关闭摘要翻译后隐藏“中文/英文原文”按钮且不展示缓存译文；关闭 AI 总结与解读后隐藏“AI 生成方法/贡献解读”按钮、AI 生成标记与已生成解读内容，保留非 AI 的原始字段；关闭 AI 推荐偏好辅助后隐藏偏好页 AI 开关/解析结果并回退本地关键词匹配。
5. 更新测试、README、docs/architecture（backend/frontend）、docs/features（paper-reading、recommendations、onboarding-settings）、任务索引与 AGENTS 索引；真实浏览器验证桌面与 390px。

## 验收标准

- [ ] 设置页可独立开启/关闭三个 AI 功能，刷新与重启后保持，缺省保持现有全部开启行为。
- [ ] 关闭翻译：卡片不显示语言切换按钮与缓存译文，`/api/translate` 拒绝且不调用模型。
- [ ] 关闭总结与解读：卡片不显示 AI 生成按钮/标记/已生成解读内容，`/api/interpret` 拒绝且不调用模型。
- [ ] 关闭推荐偏好 AI 辅助：偏好页隐藏 AI 开关与 AI 结果，保存/推荐按本地关键词与描述工作，后端启用 AI 的保存被拒绝。
- [ ] 后端完整测试、前端 typecheck/build 与桌面/390px 浏览器回归通过。
