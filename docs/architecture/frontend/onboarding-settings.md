# 前端分层：首次引导与设置

覆盖 `pages/OnboardingPage.vue`、`pages/SettingsPage.vue`、`stores/config.ts`、`stores/settings.ts`、`stores/onboarding.ts`、`components/settings/`、`domain/aiProviderPresets.ts`、`domain/providers.ts`、`components/preferences/RecommendationSettings.vue` 与相关样式。行为约束见 [onboarding-settings.md](../../features/onboarding-settings.md)。

## 配置中心与系统集成

- `stores/config.ts` 管理 `AppConfig`（`general`/`appearance`/`collector`）加载、校验、主题/语言/字体/字号同步、保存失败回滚与串行保存队列；连续快速修改合并为最新待保存快照。
- `setLaunchAtStartup` 调用 `@tauri-apps/plugin-autostart`，配置保存失败时回滚 OS 设置；`setMinimizeToTray` 经 IPC 校验托盘创建后再落盘，失败回滚并保留错误状态。
- `services/system.ts` 封装系统目录选择 `pickDirectory`、PDF 文件选择 `pickPdfFile` 与开机自启插件调用；不使用浏览器目录输入或伪文件选择器。
- `main.ts` 挂载前加载配置中心，确保主窗口、引导窗口与独立 PDF 窗口应用同一主题/语言/外观。
- `stores/settings.ts` 管理 AI provider 列表/默认项、待续操作恢复与 AI 功能开关；设置页复用 `AiProvidersSection`/`AiProviderEditor`/`ProviderModelDiscovery`/`ProviderModelList`/`ApiKeyField`/`SettingsFoldSection` 拆分组件；首次引导 `ProviderForm` 复用同一 `ProviderModelList` 与 `ProviderModelDiscovery`，API Key 失焦不保存。
- `SettingsPage.vue` 进入 AI 分区时不自动调用新建 Provider；无可用 Provider 时仅显示 `AiProvidersSection` 的折叠“添加 AI 服务”入口，点击后才写入 `provider=new` 并展开编辑卡。仅当 `reading.pendingTranslationPaperId` 或 `pendingTitleTranslationPaperId` 表示用户从翻译流程跳转时，挂载后才自动新建并聚焦 API Key 输入。
- `SettingsFoldSection.vue` 提供带标题、状态/动作插槽、`aria-expanded`/`aria-controls` 与 `hidden` 折叠体的共享折叠容器，被模型列表与高级设置复用，并支持 `prefers-reduced-motion`。
- `ProviderForm` 与 `AiProviderEditor` 共用 `domain/aiProviderPresets.ts` 的 19 个预设及“自定义服务”匹配逻辑，以及 `domain/providers.ts` 的 `providerTypeOptions()` 四协议选项（旧 `providerOptions()` 保留三协议兼容接口）；`AiProviderEditor` 内联编辑名称/协议/API Key、折叠模型列表与折叠的高级设置（Base URL、默认开关），吸底 footer 统一保存/取消并一次性提交 Provider 与暂存 Key 变更；`ProviderModelList` 顶部展示实际非空模型数量（空列表显示 `0`，不设固定数量上限）与发现入口，默认以摘要行呈现每个模型（ID、默认标记、上下文/输出容量摘要），展开后编辑 ID 与可选 `contextWindow`/`maxOutputTokens`，支持添加、删除、设为默认、原生拖拽排序与方向键排序，并校验 `1..=4_294_967_295` 正整数、同时填写时输出小于上下文、非空/重复；`ProviderModelList` 内部结合 `advanceProviderModelSpecRename` 与 `resolveProviderModelSpecRenames` 按行跟踪改名，遇到临时重名、目标模型已存在或暂时清空时保留源规格且不覆盖已有目标规格，冲突消失且名称唯一后再迁移，删除时同步清理 `modelSpecs`；`ApiKeyField` 对已配置 Key 掩码展示，支持替换/清除暂存与取消清除、密码/明文显隐切换。`useProviderForm` 负责 `modelSpecs` 归一化（过滤未知模型、非正整数与空规格并去重）并提供 `validateProviderModelSpecs` 校验，切换 Provider 类型/预设会清空旧规格，编辑回填时按当前模型列表过滤。

## AI Provider 预设与模型发现

- `domain/aiProviderPresets.ts` 导出 `AI_PROVIDER_PRESETS`（19 个 `{ id, name, providerType, baseUrl }` 预设）与 `findAiProviderPreset`；表单按名称、协议和 Base URL 完全匹配当前预设，否则显示“自定义服务”。切换到不同预设会填充三项字段、清空旧模型与模型列表并将模型发现弹窗与状态重置为初始态；选择“自定义服务”保留当前字段并显式显示为自定义，手动修改字段后重新按完全匹配计算。
- `domain/providers.ts` 的 `providerTypeOptions()` 返回 `openai-compatible`（OpenAI Responses 兼容）、`openai-completions`（OpenAI Chat Completions 兼容）、`anthropic` 与 `gemini`；`providerOption`/`switchProviderDefaults` 供表单复用，`providerOptions()` 仅保留既有三协议调用兼容。
- `ProviderModelDiscovery.vue` 仅在用户点击“获取可用模型”时调用 `discover_ai_models`（要求 Base URL 非空、未禁用且存在当前 API Key，或编辑已有 Provider 时具备 `providerId + configured` 且未暂存清除 Key）；不随 Base URL、API Key 或模型输入自动请求，Base URL/API Key/Provider 配置变化只重置弹窗与状态（模型列表编辑不触发发现请求）。结果通过 `AppModal` 模态选择器展示（Teleport 到 `body`），加载中显示加载态并支持关闭取消；请求序号校验丢弃过期响应，卸载时使未完成请求失效；支持空态、错误态、按模型 ID/名称客户端搜索、全选当前筛选结果与全不选（仅清空发现候选项，已配置保留模型仍在）。
- 发现候选暂存在 `selectedIds`，应用前不修改 `form.model`/`form.models`/`form.modelSpecs`；不在候选中的已有模型作为“保留已配置模型”始终保留。候选与保留模型只显示实际已选数量，不设模型数量上限；后端最多返回 500 条并返回 `truncated`/`total`，前端据此显示截断提示。点击“应用”时按当前顺序保留仍被选中的已有模型并追加新选模型，若无任何已选或保留模型则发出空列表；按字段合并候选中的有效 `contextWindow`/`maxOutputTokens`（有效候选字段优先、候选缺失字段保留已有值；若合并后最大输出不小于上下文则丢弃已有最大输出长度）并保留未变化模型的规格，原默认模型仍存在则保持默认，否则取首个；随后通过 `apply` 事件写回表单的 `model`/`models`/`modelSpecs` 并重置弹窗，失败或空结果时仍可手工编辑模型兜底。
- `services/aiproviders.ts` / `services/desktop.ts` 封装 `discover_ai_models`：IPC 入参为 `{ input: AiModelDiscoveryInput }`（`providerId?`、`providerType?`、`baseUrl?`、`apiKey?`），返回 `{ models: [{ id, name?, contextWindow?, maxOutputTokens?, kind? }], truncated, total }`。编辑已有 Provider 且未输入新 Key 时发送 `providerId`，由后端读取已保存 Key；显式输入的新 Key 优先于已保存 Key，暂存清除且未输入新 Key 时前端禁用发现。
- 前端仅通过 IPC 入参把 API Key 交给后端，不进入发现结果或 Provider 列表（列表只返回掩码提示）；`AiProvider`/`AiProviderInput` 透传 `modelSpecs`，后端 `Debug` 输出脱敏，错误映射为安全的分类消息，不向界面回显原始 Provider 响应或 Key。`SettingsPage` 与 `OnboardingPage` 保存 Provider 前均调用 `validateProviderModelSpecs` 阻断非法规格并显示对应错误提示；模型发现结果只写回表单，不自动发起保存。
- AI Provider 相关设置组件与引导页模型列表样式只使用 DailyPaper 语义 token（主窗口使用 `--surface-subtle`/`--green`/`--red`/`--blue` 等，引导窗口使用 `--ob-*`），禁止 `--dsw-*` 与硬编码颜色；`AppModal` 的共享基础规则同时覆盖主窗口与 `html.onboarding-window-mode`，确保 Teleport 到 `body` 的模型选择器在两处都具备相同的定位、层级与主题样式。

## 设置页

- `SettingsPage.vue` 采用 `.page-width` 与两栏 `.settings-layout`；左侧无背景目录按“应用与外观 / 内容与智能 / 数据与存储”三组组织六个分区（应用与更新、外观与语言、论文采集、推荐与偏好、AI 服务、本地数据与 PDF），并与 URL `section` 同步，兼容旧 `journals`/`schedule`/`paths`/`provider`/`advanced`/`tech` 参数。
- 各分区无通用保存按钮；文本、数字与时间输入仅在用户主动离开（失焦/`change`）时提交，禁止输入期间的定时/防抖保存，也不在保存中禁用正在编辑的输入框以免丢失焦点；推荐偏好连续离开字段产生的保存串行排队，不丢弃最新编辑；开关、下拉与期刊/分区勾选立即提交，失败回滚或保留错误。期刊或启用来源的分区为空时不会保存覆盖旧选择，并在卡片内显示错误、阻止立即采集。
- API Key 例外：失焦不保存；设置页 Provider 编辑卡内的 API Key 随吸底 Save 与其余字段统一提交，首次引导随“继续”提交。
- 应用分区含更新状态、开机自启、关闭时最小化到托盘、GitHub 外链、反馈邮箱 `suncoolhotice@gmail.com` 与 `changelog.json` 更新日志；反馈邮箱以可选中文本展示，复制按钮调用 `copyTextToClipboard` 并 toast 成功/失败；外观分区含主题、语言与默认侧栏折叠。
- 采集面板已抽离为 `CollectorSettingsPanel.vue`，用“采集范围 / 采集执行”两个 `.settings-group` 组织来源、`CollectorPresetPicker`、期刊与分区选择、并发/篇数、调度、`CollectRangePicker` 与立即采集；预设区为无外层卡片的 `.collection-preset-section`（标题 + 与引导页共用的扁平多选选择器，网格限高滚动），打开时高亮与当前选择完全匹配的单一预设，应用预设后立即保存非空选择并在再次点击取消时按并集重算，手动编辑期刊/分区清空预设选中态；arXiv/bioRxiv 来源开启时分别显示分区卡片，立即采集前校验至少一个期刊、启用来源至少一个分区并强制保存；保留旧 DOM ID。推荐分区复用 `RecommendationSettings.vue`。
- 期刊与分区选择使用 `JournalPicker`/`CollectorCategoryPicker` 的搜索、已选筛选、分组计数与折叠，两个选择器均支持 `initialSelectedOnly`（加载后也自动应用，清空选择时退出）；arXiv/bioRxiv 主标签来自 `collectorCategories.ts` 的中英文名称，原始 ID 仅作查询值与 `title`。期刊卡片显示当前可用期刊总数（当前为 193）。
- 数据分区只读展示当前数据目录，不提供手动路径输入；点击选择文件夹进入系统目录选择器，迁移前连续两次确认，成功后刷新当前路径。
- `domain/format.ts` 的 `formatDataDir` 仅用于界面显示 Windows 盘符与 UNC 共享路径；IPC 与持久化保留原始路径格式。每次进入数据分区重新读取 `get_local_paths`，离开后忽略未完成的旧响应。
- `styles/settings.css` 使用 `min-width: 0`、`max-width: 100%`、`overflow-wrap: anywhere`、长路径换行与窄屏单列，防止控件横向溢出。

## 独立首次引导窗口

- 首次运行创建独立 `onboarding` 窗口（816×540 固定、居中、无原生边框/阴影、不可最大化）；`App.vue` 按窗口 label 渲染 `OnboardingPage` 并添加 `html.onboarding-window-mode`。
- 引导页为 Apple 风格扁平单层界面：无卡片/阴影，非交互区支持 `startDragging`，禁用文字选择与右键，提供主题/语言切换与关闭按钮。
- 步骤与 URL（`onboarding=1..5`、`collect=1`，仅第 5 步采集开始后写 `collect=1`）同步；第 1 步数据目录只读展示 + 文件夹选择，第 2 步 AI provider `AppSelect`/API Key 与共享折叠模型列表/模型发现弹窗（可稍后配置），第 3 步仅显示七个来源复选框（Europe PMC/PubMed/bioRxiv/arXiv/OpenAlex/Frontiers/MDPI）并校验至少启用一个，第 4 步仅显示无背景卡片的 `CollectorPresetPicker`（与设置页共用多选选择器），每项显示名称与期刊/arXiv/bioRxiv 数量，页签无边框且步骤高度固定，页签固定在上方，仅下方预设网格在内容超出时滚动；多选并集只改本地选择不提前保存，第 5 步显示展平核心/扩展且不分组、不区分“仅核心”的 `JournalPicker`（`initial-selected-only`，可搜索全部期刊手动添加）、启用来源的 `CollectorCategoryPicker`（`initial-selected-only`，可搜索添加并再次点击取消）、`CollectRangePicker`（默认最近 30 天）与开始采集/跳过；三类选择列表统一三列宽度，由 `.onboarding-step-collect` 提供唯一滚动条。
- 完成/跳过调用 `finish_onboarding_window` 重载并显示主窗口、关闭引导窗口；设置页“重新运行首次引导”经 `open_onboarding_window` 打开并隐藏主窗口；关闭引导窗口恢复主窗口。

## 测试入口

- `tests/pages/{onboarding,settings}.test.ts`、`tests/components/{provider-form,provider-model-discovery,provider-model-list,journal-picker,collector-category-picker}.test.ts`、`tests/unit/domain/{aiProviderPresets,collectorPresets,urlState}.test.ts`、`tests/unit/composables/{useProviderForm,useUrlStateSync}.test.ts` 与 `tests/unit/stores/{onboarding,config,settings}.test.ts` 覆盖五步 URL、Provider 预设与协议选择、模型规格 `1..=4_294_967_295` 正整数/输出小于上下文校验、Onboarding 提交阻断、临时重名或清空时保留源规格并在最终唯一后迁移、默认切换与删除同步、折叠模型摘要/实际非空数量与无固定上限/展开编辑/拖拽与键盘排序、手动模型发现弹窗/取消/搜索/全选/全不选/空选择应用/截断/保留未发现的已配置模型/长度规格按字段合并与缺失字段保留/应用及已保存 Key 复用、专业预设内存应用、设置页预设多选/取消/即时保存/匹配高亮/手动编辑清除、期刊仅已选/搜索手动添加、分区多选与取消、空期刊/空分区阻止采集、设置期刊总数与自动保存、API Key 随统一 Apply 提交、数据目录展示与窗口生命周期；`tests/css/settings-papers.test.ts`、`tests/css/ui-components.test.ts` 与 `tests/css/onboarding.test.ts` 覆盖扁平预设区、布局约束与 AI Provider 主题令牌契约。

