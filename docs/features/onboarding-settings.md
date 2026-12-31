# 首次启动引导与设置

## 首次启动引导

- `get_setup_status` 返回 `ok`、`firstRun` 与当前 `dataDir`。
- 选定文件夹后，主路径立即显示「已选择的数据目录」。取消系统选择器保留上次选择，「撤销选择」恢复当前目录。点击「继续」或「保存并跳过」先等待目录切换成功，失败则保留选择与错误并停在第一步。未更改目录时「跳过」直接完成引导。
- 首次无数据且未完成引导时显示 `OnboardingPage`：步骤与采集重放写入 URL（`onboarding=1..5`、`collect=1`）并在刷新后恢复；五步依次为数据目录（仅空库可切换）、可选 AI provider/API Key（支持 19 个 Provider 预设与自定义、协议区分、与设置页共用的折叠模型列表、模态模型发现及每模型上下文/输出长度；提交前校验正整数范围 `1..=4_294_967_295` 与最大输出小于上下文，也可稍后配置）、采集来源（Europe PMC/PubMed/bioRxiv/arXiv/OpenAlex/Frontiers/MDPI）、专业预设、确认采集范围（按预设选中的期刊可搜索手动添加，另含分区与采集范围），最后开始首次采集或跳过。
- `change_setup_data_dir`：仅当当前库无论文/评分/收藏等用户数据且无环境变量路径覆盖时允许切换空目录；拒绝非空目标、非目录或已有数据库/PDF 的文件；创建私有目录、初始化新库并写入默认采集配置/路径配置与位置指针。已有数据必须使用显式在线迁移。
- `complete_onboarding(skipped)` 写入引导元数据；设置页可重放引导。

## 设置页

`SettingsPage.vue` 按三组目录组织六个功能分区，按面板展开并同步 URL（`journals`/`schedule`/`paths`/`provider`/`advanced`/`tech`）：**应用与外观**（应用与更新、外观与语言）、**内容与智能**（论文采集、推荐与偏好、AI 服务）、**数据与存储**（本地数据与 PDF）。

- **应用与更新**：展示更新状态、开机自启、关闭时最小化到托盘、GitHub 外链、反馈邮箱 `suncoolhotice@gmail.com`（可选中，点击复制按钮写入剪贴板并 toast 提示）与更新日志。
- **外观与语言**：主题（跟随系统/浅色/深色）、语言（中文/English）与默认侧栏折叠。
- **论文采集**：由 `CollectorSettingsPanel.vue` 分为“采集范围”和“采集执行”两组。“采集范围”包含来源开关、按 7 个专业方向组织的 31 组期刊/分区预设（与引导页一致的扁平多选选择器：无外层卡片、页签无边框且固定、仅预设网格限高滚动，预设项放大居中并显示覆盖数量）、核心与 181 本扩展期刊（共 193 本，期刊卡片显示当前期刊总数）的搜索/已选筛选/折叠选择器，以及启用 arXiv/bioRxiv 时显示的 155/27 个直白学科分区选择器；“采集执行”包含并发数、单来源篇数、折叠展示当前定时的多时间点调度、采集时间范围与立即采集。预设、期刊与分区均支持多选与再次点击取消；应用预设按并集更新选择并对非空项立即保存，打开设置时若当前选择匹配单一预设会高亮该项，手动调整期刊/分区后清空预设选中态；分区取消到空时在卡片内提示错误并阻止“立即采集”；点击“立即采集”前要求至少选择一个期刊且每个启用来源至少保留一个分区，并展示进度/最近报告/来源错误。
- **推荐与偏好**：复用 `components/preferences/RecommendationSettings.vue` 展示评分统计、推荐偏好表单、评分档案与 AI 关联入口。
- **AI 服务**：AI 功能开关、provider 列表、默认切换、新增/编辑/删除 provider（名称/协议/Base URL/模型列表、每模型上下文长度/最大输出长度、API Key/是否默认/清除 Key）；设置页与首次引导提供 19 个 Provider 预设（OpenCode Go、OpenAI、Anthropic、Google Gemini、DeepSeek、OpenRouter、Moonshot AI、Moonshot AI CN、Z.ai、Z.ai CN、MiniMax、MiniMax CN、Groq、Mistral、Together AI、xAI、NVIDIA NIM、Cerebras、Hugging Face）与“自定义服务”，选择预设填充名称、协议与 Base URL，仍可手动修改。协议明确区分 `openai-compatible`（OpenAI Responses 兼容）、`openai-completions`（OpenAI Chat Completions 兼容）、`anthropic` 与 `gemini`；API Key 只保存本地且列表仅返回掩码提示，设置页编辑时随 Provider 吸底 Save 统一提交（可暂存替换或清除 Key，失焦不自动保存），首次引导随“继续”创建/更新并校验必填 Key；提供连接测试（`test_ai_provider`）与安全错误分类。模型列表默认折叠为摘要行，右侧只显示实际非空模型数量（空列表显示 `0`，不设固定数量上限），可展开编辑模型 ID、上下文长度与最大输出长度，支持新增、删除、设为默认以及拖拽或方向键排序；模型长度字段可选，填写时须为 `1..=4_294_967_295` 的整数；同时填写时最大输出长度必须小于上下文长度。首次引导与设置页保存前均校验并提示明确错误，后端保存时同样拒绝未知模型、空 ID、`0`、超出 `1..=4_294_967_295` 与最大输出不小于上下文（重复模型 ID 去重），不设模型数量上限；模型重命名经过临时重名或暂时清空时保留源规格且不覆盖已有目标规格，最终唯一后迁移，默认切换不丢失规格，删除时同步清理长度配置。`contextWindow` 决定自动 compact 阈值（未配置时沿用旧版 48K/32K/12K 回退，不受 `maxOutputTokens` 影响）；`maxOutputTokens` 约束有效输出与摘要输出上限，配置 `contextWindow` 时还影响输入/历史预算与尾部保留。OpenCode Go 使用 `openai-compatible`（Responses）并自动附带 `x-opencode-session: dailypaper` 请求头，无需额外配置。
- **模型发现**：AI provider 表单提供手动触发的“获取可用模型”，以 Teleport 到 `body` 的 `AppModal` 模态选择器展示，不会随 Base URL/API Key/模型输入自动请求；须填写 Base URL 且提供当前 API Key，或编辑已保存 Key 的 Provider 时通过 `providerId` 复用已保存 Key（暂存清除且未输入新 Key 时不可复用）。发现期间显示加载态并支持取消，过期响应会被忽略；结果支持按模型 ID/名称搜索、全选当前筛选结果、全不选、保留不在结果中的已配置模型，不设模型数量上限，并显示截断提示（后端最多返回 500 条并返回 `truncated`/`total`）；支持清空已发现选择并应用，保留模型不受影响。候选仅在点击“应用”后写入表单默认模型与模型列表，并将结果中的 `contextWindow`/`maxOutputTokens` 合并到对应模型规格：有效候选字段优先，候选缺失字段保留已有值，未变化模型保留已有规格；若合并后 `maxOutputTokens >= contextWindow`（例如发现结果给出更小的上下文长度但未给出输出上限），丢弃已有最大输出长度以保证规格合法；原默认模型仍在选中集合时保持默认，否则取首个；空结果或失败时仍可手工填写模型兜底。API Key 仅经 IPC 入参使用，不随发现结果回传，列表仅返回掩码提示且错误信息不泄露 Key。
- **代理与网络**：采集、PDF 查找/下载/全文与 AI 请求自动检测环境变量（`HTTP_PROXY`/`HTTPS_PROXY`/`ALL_PROXY`/`NO_PROXY`，大小写均可）及系统代理（Windows 注册表、macOS `scutil --proxy`、Linux GNOME `gsettings`），后台约每 2 秒刷新并在代理开关/切换时重建网络客户端；自动适配 Windows 单地址/分协议代理与 macOS 独立 HTTP/HTTPS/SOCKS 开关，支持 HTTP(S) 与 SOCKS 代理，校验代理地址并在协议变量无效时回退 `ALL_PROXY`。本地回环地址始终绕过代理，`NO_PROXY`/Windows `ProxyOverride` 支持逗号/分号、端口、通配域名与 IPv4 通配（如 `192.168.*`），且错误日志不输出代理凭据。自动下载 PDF 开关关闭时不会在收藏时后台获取，但仍可在收藏工具行手动重试。
- **AI 功能开关**：`get_ai_features`/`save_ai_features` 独立控制翻译、AI 总结解读、AI 推荐偏好辅助与 Agent 延伸问题（默认开启）；设置页开关采用乐观更新（点击后立即反映目标状态并禁用防重入，保存失败回滚并 toast 提示，推荐 AI 变更成功后刷新已加载的推荐/论文池/收藏/偏好）；关闭后对应按钮/区域隐藏且后端 IPC 门控拒绝，Agent 延伸问题关闭后前后端均不发起请求；推荐 AI 关闭时偏好评分回退本地关键词/描述匹配。
- **输入保存**：文本、数字与时间输入仅在用户主动离开字段（失焦或 `change`）时保存，不在输入过程中定时/防抖保存，也不在保存期间禁用正在编辑的输入框以免丢失焦点；推荐偏好连续失焦提交串行排队，不丢弃后一次编辑。开关、下拉与期刊勾选等明确选择立即保存。
- **本地数据与 PDF**：包含 PDF 自动下载开关与本地数据目录；每次进入该分区都调用 `get_local_paths` 读取当前目录，读取失败显示错误。迁移前预览新目录并二次确认，成功后以 `get_path_migration_status` 返回的目录更新当前路径。详见[数据迁移](data-management.md)。
- 摘要翻译/解读使用已配置的默认 provider；未配置时页面引导用户进入设置页并聚焦相应输入。

## 可访问性与交互基线

设置面板默认精简，按需展开；表单输入/按钮/开关具备可读标签与焦点样式；API Key 输入不回显已保存 Key；会话草稿不写入 URL。关闭/刷新面板后 URL 参数清理干净并保留无关状态。


## DP-031：配置中心与设置页重构

- **配置中心** `dailypaper-core::config`：新增 `AppConfig`（`general` / `appearance` / `collector`）、默认值、`normalized()` 校验与 `ConfigCenter`（`RwLock<AppConfig>`，校验失败不覆盖旧快照）：
  - `general`：`language`（`zh-CN`/`en-US`）、`minimizeToTray`、`launchAtStartup`。
  - `appearance`：`theme`（`system`/`light`/`dark`）、`fontFamily`（`system`/`sans`/`serif`/`mono`）、`fontSize`（12–20，默认 15）、`sidebarCollapsedByDefault`。
  - `collector`：`concurrency`（1–32，默认 16）、`maxPerSource`（1–200，默认 25）、`sources`（`europepmc`/`pubmed`/`biorxiv`/`arxiv`/`openalex`/`frontiers`/`mdpi` 至少启用一个）。
- 配置持久化在数据目录私有文件 `config/app.json`；IPC 命令 `get_app_config`/`save_app_config`：保存时校验并同步应用采集偏好（`CollectorManager::apply_preferences` 写入内存与 `config/collector.json`），再保存配置中心。`main.ts` 启动时通过 `stores/config.ts` 初始化并应用主题/语言/字体/字号；`appearance` 使用 `--app-font-family`、`--app-font-size` 与 `html[data-font]`。
- **系统集成**：注册官方 `tauri-plugin-dialog`、`tauri-plugin-autostart` 插件并在 `capabilities/default.json` 授予最小权限（`dialog:allow-open`、`autostart:default`、`core:window:allow-hide`）；开机自启经 `@tauri-apps/plugin-autostart` 的 `enable/disable/isEnabled` 切换并回写配置；关闭时最小化到托盘经 `set_minimize_to_tray` 动态创建/销毁系统托盘（显示主窗口/退出菜单，点击托盘显示主窗口）；后端仅在托盘创建成功后启用，Linux 需有 StatusNotifierWatcher 托盘宿主，失败时返回错误不隐藏窗口；主窗口标题栏最小化按钮始终调用 `window.minimize()` 最小化到任务栏，仅关闭按钮在启用且托盘可用时调用 `window.hide()`，否则关闭降级普通最小化并提示。
- **设置页两栏布局**：`SettingsPage.vue` 宽度与论文页面一致（沿用 `.page-width`），左侧无背景目录导航（仅高亮选中文字）、右侧对应分区内容；分区与 URL `section` 同步（`app`/`appearance`/`collector`/`ai`/`data`/`recommend`，兼容旧 `journals`/`schedule`/`paths`/`provider`/`advanced`/`tech` 参数）：
  - 应用：版本/更新按钮（空闲/检查/下载时为“检查更新”，下载完成后同一按钮变为主按钮“重启更新”并调用安装+重启，失败时变为“重试”）、开机自启、关闭时最小化到托盘、GitHub 仓库图标跳转（`open_external_url`）、更新日志（读取根目录 `changelog.json`，发版仅修改该 JSON）；仅保留必要标题与动态状态，无说明段落。
  - 外观：主题（跟随系统/浅色/深色）、语言（中文/English，仅这两个选项）、默认侧栏折叠（指导 `AppTabs` 初始折叠状态，`localStorage` 显式折叠记录优先）；已移除字体与字体大小设置，页面不显示重复解释说明文字。
  - 论文采集：并发数、单来源篇数、来源开关、arXiv/bioRxiv 分区、采集时间与期刊范围、立即采集。
  - AI：AI 功能开关、provider 列表/表单/测试/删除、清除 Key。
  - 数据：PDF 自动下载、数据目录展示与系统文件夹选择器迁移；已移除“技术信息”折叠块，不展示数据库/PDF/路径配置详情。
  - 推荐：复用 `components/preferences/RecommendationSettings.vue` 展示评分统计、推荐偏好表单、评分档案与 AI 关联入口。
- 设置页精简：移除字体/字号控件及大段静态解释文字；左侧目录无背景、选中仅高亮文字；语言仅保留“中文 / English”分段切换；论文采集分区“期刊范围”默认展开；数据分区只保留数据目录与迁移操作（移除技术信息）；设置开关圆点上下居中、期刊复选框对号严格居中、更新日志 summary 文字与箭头垂直居中。


## DP-031 追加：自动保存、无保存按钮与迁移二次确认

- 设置页六个分区全部采用输入即保存，不再提供“保存采集参数/保存时间/保存期刊/保存偏好/保存 provider 修改”按钮：文本/数字输入防抖保存或 change 时保存，开关/选择/复选框立即保存；保存失败仅提示错误并保持/回滚原值。AI provider 新建在名称、模型、Base URL 与 API Key 完整后点击“保存 API Key”创建并切换为编辑态，后续非 Key 字段修改自动更新；API Key 更新必须点击保存按钮，失焦不会提交。推荐偏好文本修改防抖自动保存并刷新推荐；自动保存使用静默模式避免刷屏 toast。
- 数据目录迁移前连续弹出两次确认（第一次展示目标路径与备份说明，第二次为不可逆操作二次确认），两次都确认后才开始迁移；取消任一确认不产生任何修改。
- 偏好标签页已从侧栏移除，旧 `/preferences` 链接自动重定向到设置页“推荐”分区；推荐设置与评分档案统一入口。


## DP-031 追加：独立首次运行引导窗口

- **窗口生命周期**：首次运行（未完成引导且无论文）时 Tauri 壳创建独立 `onboarding` 窗口（固定 816×540、居中、无原生边框/阴影、不可最大化，权限加入 `capabilities/default.json`）；`App.vue` 以窗口 label `onboarding` 渲染引导页并添加 `html.onboarding-window-mode`。完成/跳过引导经 `finish_onboarding_window` 重载并显示主窗口、关闭引导窗口；设置页“重新运行首次引导”经 `open_onboarding_window` 打开独立窗口并隐藏主窗口；关闭引导窗口恢复主窗口。WSLg 下默认以 `GDK_BACKEND=x11` 启动保证居中，Wayland 下补偿无边框 GTK CSD 边距以保持 816×540 可见内容区。
- **引导界面**：Apple 风格扁平单层界面，内容直接置于窗口背景上的无卡片布局（`onboarding-panel` 仅作布局容器，无背景/圆角/阴影/嵌套卡片），系统字体、居中标题与进度步骤、主题切换/语言切换/关闭按钮、圆角胶囊主按钮与填充式控件；整个引导页非交互区域支持按住拖动窗口（`onPagePointerDown` -> `startDragging`），禁用文字选择与右键菜单。
- **步骤与控件**：第 1 步数据目录只读展示路径 + 系统文件夹选择按钮；第 2 步 AI 使用统一 `AppSelect` 选择服务类型（无旧 `.provider-select` 外层边框）、模型/API Key 与可展开高级设置，也可稍后配置；第 3 步仅显示 Europe PMC/PubMed/bioRxiv/arXiv/OpenAlex/Frontiers/MDPI 七个来源并校验至少启用一个；第 4 步仅显示直接置于页面上的扁平专业方向页签与预设项（无背景卡片、无额外说明），页签无边框并固定在顶部、仅下方预设网格在超出时滚动，每项显示预设名称及对应期刊/arXiv/bioRxiv 数量；支持多选并在再次点击时取消，按所选预设并集更新内存中的期刊与 arXiv/bioRxiv 分区选择；第 5 步展示按预设选中的期刊（不再区分核心/扩展，统一为单一列表，默认仅看已选，搜索时匹配全部期刊以手动添加）、启用来源的已选分区（与期刊共用三列网格和单一外层滚动条，默认仅看已选，可搜索添加并再次点击取消）与采集范围。分区为空或期刊为空时显示内联错误并阻止开始；仅点击“开始采集”才保存并触发，不自动采集；跳过/完成后配置中心与采集偏好持久化。


## DP-032：界面语言与启动过渡

- 界面文案统一经 `vue-i18n` 管理，设置页外观分区与首次引导的中文/English 切换即时更新所有页面、组件、弹层、tooltip 与动态状态（`stores/config.ts` 调用 `setAppLocale` 同步 `html[lang]`/`data-language`），保存到配置中心 `general.language` 并在重启后恢复。
- 启动时 `index.html` 内联主题化 splash 即时呈现，`main.ts` 并行预加载 runtime/配置/bootstrap/引导状态与初始路由后再挂载应用；`SettingsPage.vue` 的主题/语言/默认侧栏折叠等外观设置仍保持既有配置中心字段与自动保存行为。

## DP-033：首次引导与设置页采集范围

- 设置页“论文采集”分区新增“采集范围（Collection range）”卡片：提供最近 N 天/指定日期模式切换、最近 7/30/90/180 天快捷选项、可编辑天数输入（1–3650）、自定义起止日期、实时范围预览与校验错误；点击“立即采集”时校验并随 `trigger_collect` 发送 `range`。期刊卡片保留期刊筛选，不再重复放置采集按钮。
- 首次引导第 5 步（确认采集范围）提供同一 `CollectRangePicker`，默认选择最近 30 天（可改为其他快捷天数/自定义范围），开始采集前若范围非法则阻止并显示错误；同时继续保存配置中心的采集来源开关。

## DP-035：小红花评分、API Key 显式保存与发布保护

- 应用更新卡片只保留一个动作按钮：空闲/检查/下载中显示“检查更新/检查中…”（过程中禁用），下载完成后同一按钮变为主按钮“重启更新”，点击调用 updater `install()` 并 `relaunch()`；失败时变为“重试”。
- release 模式全局保护：`main.ts` 在 `import.meta.env.PROD` 下捕获 `contextmenu` 禁止右键并拦截 F12 / Ctrl(⌘)+Shift+I/J/C / Ctrl(⌘)+U / macOS Option+⌘+I/J/C 等调试快捷键；Tauri 主窗口、引导窗口与独立 PDF 窗口使用 `.devtools(cfg!(debug_assertions))`，release 构建关闭 WebView 检查器，开发模式保留右键与调试。

- 论文卡片评分改为顶部最左侧 1–5 朵小红花图形化评分（默认折叠、未选仅红色描边、点击展开选择并红色填充高亮对应数量，详见 DP-035 任务记录与 recommendations.md）。
- 设置页 AI provider 的 API Key 输入旁新增“保存 API Key”按钮：失焦不自动保存 Key，按钮仅在输入了新 Key 时启用，点击或回车提交并清空输入框、显示“API Key 已保存”toast；新建 provider 经该按钮创建；其他 provider 字段继续自动保存且不会带走未提交的 Key。

## DP-034：更新日志 JSON 与默认采集时间展示

- 更新日志迁移到仓库根目录 `changelog.json`（`releases` 按版本倒序，每条含 `version`/`date`/`title`/`items` 的中英文字段）；`domain/changelog.ts` 仅导入 JSON 并按当前 locale 选取文案，`SettingsPage.vue` 不再依赖 i18n 模块中的 changelog 文案。后续发版只需修改 `changelog.json`。
- 设置页“采集时间”卡片默认折叠时展示当前定时摘要（如“每日 06:00”/“已关闭”），来源为后端状态 `schedule`；状态尚未加载或缺少 `schedule` 时回退读取同名前端打包的 `config/collector.json` 的 `schedule` 默认值。展开后仍可编辑/自动保存。

## DP-039：最小化到托盘可靠性

- 仅当后端成功创建系统托盘（Linux 会话 DBus 中存在 `org.kde.StatusNotifierWatcher` 或 `org.freedesktop.StatusNotifierWatcher`）时才允许启用 `general.minimizeToTray`；无托盘宿主环境切换设置开关会失败提示并保持关闭。
- 启动时若配置中残留 `minimizeToTray: true` 但当前无托盘宿主，`stores/config.ts` 在内存中将该选项规范化为关闭（`trayAvailable=false`），不隐藏窗口；用户重新开启时会先校验后端托盘创建，失败则回滚且不保存配置。
- 托盘可用时仅点击关闭调用 `window.hide()` 隐藏到托盘；最小化按钮始终最小化到任务栏；托盘不可用时关闭降级为普通最小化并提示托盘不可用，避免窗口隐藏后无法恢复。

## DP-043：最小化到任务栏、关闭才隐藏到托盘

- 标题栏最小化按钮始终调用 `window.minimize()`，即使开启托盘设置也最小化到任务栏，不隐藏窗口。
- 仅关闭按钮在开启“关闭时最小化到托盘”（配置字段仍为 `general.minimizeToTray`）且托盘可用时调用 `window.hide()` 隐藏到托盘；托盘不可用时关闭降级为普通最小化并提示，未开启时正常关闭。
- 设置页开关文案更新为“关闭时最小化到托盘”/“Minimize to tray on close”，开关提示同步说明“关闭窗口时将隐藏到系统托盘”。

## DP-060：arXiv 分区选择

- 设置页“论文采集”在 arXiv 来源启用时显示“arXiv 分区”卡片，按 8 个学科大类分组展示 155 个官方分区；支持多选，已选项再次点击即可取消（包括最后一个），取消到空时卡片内显示错误并阻止采集，达到 20 个上限后未选项禁用，支持“恢复默认”并显示 `已选 / 上限`。空选择不会覆盖已保存分区。
- 首次引导第 5 步同样展示分区选择器，默认仅看已选并支持搜索添加；未选分区时显示错误并禁用“开始采集”，开始前先保存分区再触发采集。跳过/进入应用不强制首次采集。
- 分区变更在设置页立即自动保存；引导页保存在开始采集动作中；关闭 arXiv 来源时隐藏卡片但保留已保存分区，重新启用后恢复。

## DP-061：bioRxiv 分区选择

- 设置页“论文采集”在 bioRxiv 来源启用时显示“bioRxiv 分区”卡片，复用 `CollectorCategoryPicker` 展示 27 个官方学科分区；支持多选并再次点击取消（含最后一个），取消到空时显示错误并阻止采集，最多选择 27 个，支持“恢复默认”并显示 `已选 / 上限`；空选择不会覆盖已保存分区。
- 首次引导第 5 步同样展示 bioRxiv 分区选择器，默认仅看已选并可搜索添加；未选分区时显示错误并禁用“开始采集”，开始前先保存分区再触发采集。跳过/进入应用不强制首次采集。
- 分区变更在设置页立即自动保存；引导页保存在开始采集动作中；关闭 bioRxiv 来源时隐藏卡片但保留已保存分区，重新启用后恢复。

## DP-063：采集预设与设置页分组重构

- 设置页左侧目录由平铺六项改为三组：“应用与外观”（应用与更新、外观与语言）、“内容与智能”（论文采集、推荐与偏好、AI 服务）、“数据与存储”（本地数据与 PDF）；六个 `section` 与旧 URL 参数兼容不变。
- 采集面板拆为 `CollectorSettingsPanel.vue`，内部按“采集范围”（来源、专业预设、期刊与分区）和“采集执行”（并发/篇数、调度、范围、立即采集）组织，保留原有卡片 ID 与即时保存行为。
- `CollectorPresetPicker` 覆盖生命科学、物理学、数学、计算机与 AI、化学、工程、经济与金融 7 个方向共 31 组预设，包含植物、动物/生态、力学、电磁/光学、凝聚态、天体物理、机器学习、计算机视觉、自然语言处理、机器人等细分方向；引导页与设置页共用去卡片背景的扁平多选界面，页签无边框固定、预设网格限高滚动、每项居中显示期刊/arXiv/bioRxiv 数量，支持跨方向多选与再次点击取消，应用后仍可逐项调整，手动修改期刊或分区会清空预设选中态。
- 期刊选择器与 arXiv/bioRxiv 分区选择器均增加搜索、仅看已选、分组计数、折叠和空态；arXiv/bioRxiv 主标签使用中英文直白名称，原始官方 ID 保留为 tooltip/查询值。
- 首次引导第 4 步与设置页提供一致的扁平多选预设选择，所选预设按并集去重；引导步骤只改内存选择，设置页对非空项立即保存并在打开时高亮匹配的单一预设。第 5 步不再区分核心/扩展期刊，期刊与 arXiv/bioRxiv 分区共用一致三列列宽和单一外层滚动条，可搜索手动添加或取消，继续由“开始采集/先进入”显式保存。

## DP-071：AI Provider 预设、模型发现与 OpenAI Completions

- 设置页与首次引导新增 19 个 Provider 预设与“自定义服务”；预设按名称、协议和 Base URL 完全匹配，切换到不同预设会填充对应值并清空旧模型列表以避免跨服务残留，选择“自定义服务”保留当前字段并显式显示为自定义，手动修改任意字段后按完全匹配重新计算。
- 协议新增 `openai-completions`（OpenAI Chat Completions 兼容），既有 `openai-compatible` 保持 OpenAI Responses 兼容，与 `anthropic`/`gemini` 均可选；既有 Provider 数据无需迁移。
- 模型发现由按钮手动触发，提供加载/成功/空结果/失败状态与取消，支持搜索、全选/全不选、保留未发现的已配置模型和截断提示，并允许应用空选择；发现候选仅在“应用”后写入表单，手工模型编辑与保存链路保留为兜底，编辑已有 Provider 且 Key 留空时通过 `providerId` 复用已保存 Key。
- IPC `discover_ai_models` 接收 `{ input: { providerId?, providerType?, baseUrl?, apiKey? } }`，返回 `{ models: [{ id, name?, contextWindow?, maxOutputTokens?, kind? }], truncated, total }`；后端去重并最多返回 500 条，API Key 仅在请求中传递，不进入返回结果、Debug 输出脱敏且错误不回显原始 Key。
- 模型长度配置：Provider 的每个模型可保存可选 `contextWindow`/`maxOutputTokens`；设置页提供逐模型输入，首次引导为默认模型提供同一组输入，校验正整数、同时填写时最大输出长度小于上下文长度；模型列表与模型规格不设固定数量上限。模型重命名经临时重名或清空时保留源规格且不覆盖已有目标规格，最终唯一后迁移，默认切换与删除同步规格；模型发现按字段合并候选长度（有效候选字段优先、候选缺失字段保留已有规格；若合并后输出上限不小于上下文长度则丢弃已有最大输出长度），并保留未变化模型的规格。`contextWindow` 决定自动 compact 阈值（未配置时沿用 48K/32K/12K 回退，不受 `maxOutputTokens` 影响）；`maxOutputTokens` 约束有效输出与摘要输出上限，配置 `contextWindow` 时还影响输入/历史预算与尾部保留。

## DP-072：AI Provider 设置 UI 对齐

- 设置页 `AiProvidersSection` 保持一次只展开一张 Provider 卡；展开态使用 DailyPaper 主题表面，行头展示名称、协议、默认与凭据状态，未展开时保留默认/测试/编辑/删除操作，删除继续走 `ConfirmDialog` 二次确认。
- 进入 AI 分区且当前没有可用 Provider 时，默认只显示全宽折叠的“添加 AI 服务”入口，不自动展开新建卡；点击入口后才创建并展开 Provider 编辑卡。由翻译/解读等未配置 AI 的用户操作跳转而来时仍自动展开新建卡并聚焦 API Key。
- `AiProviderEditor` 统一为吸底 `Save/Cancel`：Provider 字段与 API Key 同次 Apply 提交，API Key 仍不因失焦自动保存；高级设置（Base URL、默认开关）迁入可折叠 `SettingsFoldSection`，新建与编辑共用校验与错误提示。
- `ProviderModelList` 改为可折叠区，标题右侧仅显示实际非空模型数量（空列表显示 `0`，不设固定数量上限），模型默认显示为单行摘要（模型 ID、默认徽标、上下文/输出容量），可展开编辑模型 ID、`contextWindow` 与 `maxOutputTokens`，保留添加、删除、设为默认与规格重命名同步；非默认模型支持原生拖拽排序和 `ArrowUp`/`ArrowDown` 键盘排序，焦点与拖动反馈可见。
- `ProviderModelDiscovery` 改为 `AppModal` 模态选择器：支持搜索、全选/全不选、保留未发现的已配置模型、截断提示、加载/空/失败态，允许应用空选择并丢弃过期响应；模态可经关闭按钮、Escape 或遮罩关闭。
- 首次引导的 `ProviderForm` 复用同一 `ProviderModelList`/`ProviderModelDiscovery` 交互，仍由引导页“继续”创建/更新 Provider；引导态通过 `html.onboarding-window-mode` 与 `--ob-*` 变量适配主题，模态因 Teleport 到 `body` 复用 DailyPaper 全局主题令牌。
- 所有 AI Provider 新增/调整样式只使用 DailyPaper 主题令牌（`--paper`、`--surface-subtle`、`--ink`、`--muted`、`--line-*`、`--blue`、`--red`、`--red-soft`、`--green` 等），不引入 `--dsw-*` 或 DeepSeek 配色；同时保留 `prefers-reduced-motion` 支持。
- 设置页 AI 功能开关新增“Agent 延伸问题”，默认开启；关闭仅保存 `agentFollowUps=false`，不触发延伸问题模型请求，既有配置缺少该字段时按开启兼容。
