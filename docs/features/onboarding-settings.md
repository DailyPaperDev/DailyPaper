# 首次启动引导与设置

## 首次启动引导

- `get_setup_status` 返回 `firstRun`、引导完成/跳过状态、是否有论文、数据目录/默认目录/数据库/PDF 路径、期刊可用/分组/已选/是否配置、AI 配置状态与 provider 数。
- 首次无数据且未完成引导时显示 `OnboardingPage`：步骤与采集重放写入 URL（`onboarding=1..4`、`collect=1`）并在刷新后恢复；步骤包括选择数据目录（仅空库可切换）、选择期刊、可选 AI provider/API Key、开始首次采集或跳过。
- `change_setup_data_dir`：仅当当前库无论文/评分/收藏等用户数据且无环境变量路径覆盖时允许切换空目录；拒绝非空目标、非目录或已有数据库/PDF 的文件；创建私有目录、初始化新库并写入默认采集配置/路径配置与位置指针。已有数据必须使用显式在线迁移。
- `complete_onboarding(skipped)` 写入引导元数据；设置页可重放引导。

## 设置页

`SettingsPage.vue` 按面板展开并同步 URL（`journals`/`schedule`/`paths`/`provider`/`advanced`/`tech`）：

- **论文采集**：查看/选择期刊范围并保存；编辑多个每日采集时间（Asia/Shanghai）与启用开关；触发手动采集并查看进度/最近报告/来源错误。
- **AI provider**：列表、默认切换、新增/编辑/删除 provider（名称/类型 openai-compatible/anthropic/gemini、Base URL、模型、API Key、是否默认、清除 Key）；API Key 只保存本地且列表仅返回掩码提示；提供连接测试（`test_ai_provider`）与安全错误分类。
- **AI 功能开关**：`get_ai_features`/`save_ai_features` 独立控制翻译、AI 总结解读、AI 推荐偏好辅助；关闭后对应按钮/区域隐藏且后端 IPC 门控拒绝；推荐 AI 关闭时偏好评分回退本地关键词/描述匹配，重新开启后刷新已加载的推荐/论文池/收藏/偏好。
- **本地数据与路径**：显示当前 data/db/pdf/config 路径；在线数据目录迁移（`migrate_data_dir` + `get_path_migration_status`）后台执行、轮询进度、成功后更新位置指针并热切换 storage/PDF/采集配置；迁移中阻止采集触发；失败保留原目录与配置。
- 摘要翻译/解读使用已配置的默认 provider；未配置时页面引导用户进入设置页并聚焦相应输入。

## 可访问性与交互基线

设置面板默认精简，按需展开；表单输入/按钮/开关具备可读标签与焦点样式；API Key 输入不回显已保存 Key；会话草稿不写入 URL。关闭/刷新面板后 URL 参数清理干净并保留无关状态。
