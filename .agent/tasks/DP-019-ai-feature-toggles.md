---
id: DP-019
title: 设置页 AI 功能开关与界面裁剪
status: done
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

- [x] 设置页可独立开启/关闭三个 AI 功能，刷新与重启后保持，缺省保持现有全部开启行为。
- [x] 关闭翻译：卡片不显示语言切换按钮与缓存译文，`/api/translate` 拒绝且不调用模型。
- [x] 关闭总结与解读：卡片不显示 AI 生成按钮/标记/已生成解读内容，`/api/interpret` 拒绝且不调用模型。
- [x] 关闭推荐偏好 AI 辅助：偏好页隐藏 AI 开关与 AI 结果，保存/推荐按本地关键词与描述工作，后端启用 AI 的保存被拒绝。
- [x] 后端完整测试、前端 typecheck/build 与桌面/390px 浏览器回归通过。

## 实现与验证记录（2026-12-19）

- 后端 `store.py` 新增 `get_ai_features`/`set_ai_features`/`effective_profile`：`AppSetting` 键 `ai_features` 保存 `{translation, insights, recommendation}`，缺省全开，拒绝未知/非布尔值；bootstrap、`/api/preferences` 与状态签名包含开关。新增 `GET/POST /api/ai/features`；`/api/translate`、`/api/interpret` 与启用 AI 的 `/api/recommendation/profile` 在开关关闭时返回安全 400 且不调用模型/全文；推荐计算/提示词使用门控后 profile 回退本地关键词/描述。
- 前端 `content` store 增加响应式 `aiFeatures`；`SettingsPage.vue` 在 `#ai-feature-toggles` 提供三个开关并即时保存；`PaperCard` 关闭翻译时隐藏语言按钮且不显示缓存译文，关闭总结与解读时不渲染方法/贡献解读区及生成按钮/标记；`FavoriteTools` 隐藏复制解读提示词；`PreferencesPage` 关闭推荐 AI 时隐藏 AI 开关/解析结果并回退本地模式；`settings.setFeature` 在推荐开关变化时刷新已加载页面。
- 验证：
  - `uv run python -m unittest discover -s tests -q`：133 项通过（新增 `tests/test_ai_feature_toggles.py` 4 项）。
  - `cd frontend && npm run typecheck && npm run build`：通过。
  - 真实浏览器（Chromium headless/CDP，临时数据库 `/tmp/dp019-data`）验证 1280px 与 390px：
    - 默认 6 篇卡片显示 6 个语言按钮、方法/贡献区（每卡 3 个 entry-line）；关闭翻译后语言按钮 0 个且保留方法/贡献区；刷新设置页仍保持关闭。
    - 关闭总结与解读后方法/贡献区消失（仅摘要 1 个 entry-line/卡、生成按钮 0）；收藏页复制解读提示词隐藏。
    - 关闭推荐 AI 后偏好页 AI 行/开关/AI 摘要隐藏，模式显示本地关键词与描述匹配；重新开启全部开关后语言按钮、方法/贡献区、复制提示词与偏好 AI 行均恢复。
    - 所有页面 Console 无错误、桌面与 390px 无横向溢出。
