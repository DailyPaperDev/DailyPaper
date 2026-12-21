# 首次引导、精简设置与数据目录迁移

## 首次启动引导

- **触发**：`App.vue` 在应用数据与引导状态加载后，对未完成且尚无论文/数据的首次安装显示应用级 `OnboardingPage.vue`（不新增路由）；Tauri 桌面模式保留自绘标题栏（页面标签显示“首次设置”）在引导页上方。
- **视觉**：居中于视口，类似 Windows 开机引导；简洁、最少解释文字，不堆叠开发配置或说明段落；沿用既有颜色/卡片/按钮样式并跟随全局 light/dark 主题。
- **步骤**：数据目录 → 期刊范围 → AI 翻译（可跳过） → 开始采集。
  - 数据目录：可选填绝对路径（空库切换）；保存后初始化目标目录。
  - 期刊范围：分组期刊列表在单一滚动区中展示，可全选/核心/清空或逐项选择。
  - AI 翻译：可选启用 provider 类型/模型/API Key（名称、Base URL 等高级字段可折叠）；不配置也可继续。
  - 开始采集：触发采集并显示阶段/百分比/来源进度；完成后刷新应用数据并可进入推荐页。
- **完成/跳过状态**：保存在本地数据库 `Meta`：`onboardingCompleted`、`onboardingCompletedAt`、`onboardingSkipped`；设置页提供“重新打开引导”入口。
- **URL 步骤与重放**：应用级覆盖层同步 `onboarding=1..4`，步骤 4 已开始采集时同步 `collect=1`；刷新/深链恢复对应步骤与重放/采集展示（例如 `/settings?onboarding=4&collect=1`），无效步骤或非步骤 4 的 `collect` 自动清理。完成、跳过或浏览器后退到无 `onboarding` 的历史记录时关闭覆盖层并从 URL 移除 `onboarding`/`collect`。
- 首次引导数据目录切换（`POST /api/setup/data-dir`；Tauri 下经 `services/setup.ts` → `change_setup_data_dir` IPC）仅允许当前数据库为空且未配置 API Key/provider 时使用：
  - 校验绝对路径/不与当前目录相同/不嵌套/目标可初始化；拒绝环境变量覆盖。
  - 在目标目录初始化空数据库与配置、复制已选期刊并更新目标/活动 `paths.json` 与 app-data 位置记录；Tauri 随后热切换 storage 数据库、PDF 目录与运行时路径并重载采集配置。已有论文或读者数据时拒绝，必须使用显式迁移。
- 引导期间的提示保持低干扰（quiet toast 策略），采集失败仅在已开始采集后展示可恢复错误。

## 精简设置页

`SettingsPage.vue` 聚焦用户真正关心的少数卡片，保持既有 UI 基线：

- **论文采集**：期刊选择（按需展开）、自动采集时间摘要与“立即采集”按钮（不提供仅预览按钮）、展开后的多时间编辑区（添加/移除时间、启用开关、保存）、采集运行时的阶段/百分比/来源进度与错误信息。
- **AI 功能**：`#ai-feature-toggles` 提供“摘要翻译”“AI 总结与解读”“AI 推荐偏好辅助”独立开关（默认全开，切换即保存并 toast），下方保留 provider 列表与按需展开的新增/编辑表单（provider 类型、模型、API Key；名称/Base URL 等放在高级折叠区或现有紧凑表单中）；默认 provider 标记与连接测试；只显示掩码 Key 提示。
- **本地数据**：数据目录/数据库/PDF 路径、自动下载 PDF 开关、路径迁移编辑器（默认折叠，展开后输入新绝对路径并确认迁移、展示实时迁移进度条与错误）、技术信息折叠区。
- 设置页不长期展示开发/兼容细节，不把每个配置占成一大段；保留已有 ID/类名/交互不变量（如 `#settings-view`、provider 表单、`#paths-settings`、`#refresh-button`、`#onboarding-reopen-btn` 等）。
- **设置页 URL 面板状态**：同步 `journals=1`（期刊选择）、`schedule=1`（采集时间编辑器）、`paths=1`（路径迁移编辑器）、`provider=new|<providerId>`（新建或编辑 provider 表单）、`advanced=1`（provider 高级折叠）、`tech=1`（技术信息折叠）。刷新/深链恢复展开状态与当前编辑 provider；取消、提交、关闭或切换后自动清理对应参数；无效 provider id 会取消编辑（无可用活动 provider 时回到新建流程）。API Key、模型/名称/URL 草稿、数据目录输入与时间草稿不写入 URL，刷新后由服务端状态重新初始化表单。

## AI provider 配置

- Provider CRUD 保存在 `AiProvider` 表；API Key 仅返回掩码尾部或 `configured` 布尔值，支持多 provider、默认 provider 切换、清除 Key 与连通性测试。
- 兼容旧的单 Key `/api/ai/settings` 接口与 `AppSetting` 旧 Key 迁移；默认 provider 的 Key 同步到兼容设置供旧路径/状态标记使用。
- 活动默认 provider 被用于摘要翻译、方法/贡献解读和用户启用后的 AI 推荐偏好扩展；无 Key 或未配置时这些功能不会自动调用外部服务。
- AI 功能开关保存在 `AppSetting` 的 `ai_features`，通过 `GET/POST /api/ai/features` 读取与保存；关闭后对应卡片/偏好界面隐藏且后端 AI 端点返回安全 400，不调用模型（详见 [paper-reading.md](paper-reading.md) 与 [recommendations.md](recommendations.md)）。
- 轻量 bootstrap 的 `signature` 包含 `aiConfigured`、`aiFeatures` 及评分/收藏/档案/偏好/快照摘要，在轮询/窗口聚焦时同步配置与开关变化；`/api/ai/features` 保存后前端立即更新 `content.aiFeatures`。

## 在线数据目录迁移

- `GET /api/paths` 返回有效数据目录、数据库/PDF 路径、来源与配置路径（Tauri 下经 `services/paths.ts` → `get_local_paths` IPC，并由 `RuntimePaths::describe` 提供）。
- `POST /api/paths/migrate` 启动后台迁移任务（Tauri 下经 `migrate_data_dir` IPC，调用 `dailypaper-storage` 迁移并把进度/结果保存在 `DataMigrationState`；采集运行中与迁移中拒绝）：
  - **前置校验**：采集运行中、迁移进行中拒绝；目标必须是绝对路径、不同于当前目录、非当前目录嵌套、非空/已占用、不与环境变量路径覆盖冲突；数据库存在。
  - **复制/校验**：阶段化复制 SQLite（在线备份、WAL 安全）到目标、复制并校验 PDF 文件（逐文件进度回调）、复制本地采集配置/状态/期刊选择，写入目标 `paths.json`；校验表计数与文件数量/大小。
  - **切换**：校验成功后原子安装目标目录，写入活动路径配置，更新运行服务的数据库/PDF/配置路径与环境变量（Tauri 下热切换 storage/SQLite 与 `PdfService` 目录、更新 `RuntimePaths`、保存 app-data 位置记录并重载采集配置），保留旧目录作为回滚备份；失败清理目标并不改动原数据。
  - **进度**：进度快照包含 `active`、`stage`、`percent`（0–100 单调递增）、`message`、起止时间与结果/错误；通过 `GET /api/paths/migrate/status` 轮询。
- 前端设置页路径编辑器：输入新目录、二次确认后启动迁移，自动滚动至进度条并轮询状态；成功后刷新路径、PDF 与采集状态并提示新目录；失败在原处显示安全错误并允许重试。
- CLI 显式迁移 `dailypaper migrate` 与备份/恢复的操作细节见 [data-management.md](data-management.md)；路径解析规则见 [data.md](../architecture/data.md)。

## 功能 API

| 方法 | 路径 | 用途 |
| --- | --- | --- |
| GET | `/api/setup/status` | 首次运行状态、数据目录、期刊与 AI 配置摘要 |
| POST | `/api/setup/data-dir` | 空库情况下校验并切换数据目录 |
| POST | `/api/setup/complete` | 保存引导完成/跳过状态 |
| GET/POST | `/api/ai/settings` | 兼容单 Key 摘要/更新活动 provider |
| GET/POST | `/api/ai/features` | 读取/部分更新 AI 功能开关（摘要翻译、AI 总结与解读、AI 推荐偏好辅助） |
| GET/POST/PATCH/DELETE | `/api/ai/providers`、`/{id}/default`、`/{id}/test` | Provider 列表、创建、更新、删除、设默认与连接测试 |
| GET/POST | `/api/collect/schedule` | 采集时间读取/保存（详见 collection.md） |
| GET/POST | `/api/paths`（GET）与 `/api/paths/migrate`（POST）、`/api/paths/migrate/status`（GET） | 路径查询、启动迁移与轮询进度 |

## 相关测试与验证

- `tests/test_onboarding_parallel.py`：首次状态、空库数据目录切换、引导完成、期刊/引导状态。
- `tests/test_bootstrap.py`：空数据首次启动与无假快照。
- `tests/test_schedule_and_migration.py`：设置页时间/迁移 API 校验、非法目标拒绝、实时迁移进度、运行中阻止与成功切换。
- Rust `crates/dailypaper-storage/tests/onboarding.rs`、`crates/dailypaper-storage/tests/migration.rs` 与 `crates/dailypaper-paths/tests/paths.rs`：引导元数据/用户数据检测、迁移目标校验、暂存失败清理与源目录保护、数据库/PDF/配置复制校验、进度单调与路径运行时来源。
- `tests/test_ai_providers.py`：provider 管理、默认切换、掩码与测试连接。
- `tests/test_ai_feature_toggles.py`：AI 功能开关默认值、持久化、校验、bootstrap/偏好同步与接口门控。
- 浏览器回归：引导居中/移动端、设置页紧凑展开与 AI 功能开关切换、时间编辑、迁移进度条、无 Console 错误与横向溢出；验证引导步骤/重放与设置面板/编辑 provider 刷新恢复、完成/跳过后 URL 清理、浏览器前进后退、敏感草稿不进入 URL，以及无效/恶意 query 被规范化（详见 [verification.md](../workflows/verification.md)）。
