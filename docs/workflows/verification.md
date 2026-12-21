# 运行与验证

## 启动服务

当前 Web/Python 工作流要求 Python 3.12、`uv`、Node.js 与 npm。Tauri 桌面开发另需 Rust 1.95+、Cargo、系统 WebView 构建依赖（Linux GTK 3/WebKitGTK 4.1 与 librsvg 开发包；Windows WebView2；macOS Xcode command line tools）。首次使用先同步依赖：

```sh
uv sync --locked
cd frontend
npm install
```

开发启动（两个终端）：

```sh
uv run dailypaper serve
```

```sh
cd frontend
npm run dev
```

后端默认 `http://127.0.0.1:8765`（仅 `/api/*`），前端默认 `http://127.0.0.1:5173`，Vite 将 `/api` 代理到后端。也可使用根目录脚本：Linux `./start.sh`，Windows `start.cmd` 或 `scripts/start.ps1` / `scripts/stop.ps1`。脚本会检查健康状态；`DAILYPAPER_NO_BROWSER=1` 可跳过自动打开浏览器。

Tauri 桌面壳迁移开发（当前业务 API 尚由 Python 提供；runtime info 包含已解析的数据/数据库/PDF/config 路径，不会打开数据库）：

```sh
# Terminal 1
uv run dailypaper serve

# Terminal 2
cd frontend
npm install
npm run tauri:dev
```

当前 Tauri 启动验证覆盖无原生边框的桌面窗口、自绘标题栏（拖动/双击最大化、检查更新、采集进度胶囊、最小化/最大化还原/关闭且标题栏始终可见）、应用图标、Rust IPC runtime-info/bootstrap 命令和桌面侧栏导航；除 bootstrap 外的应用业务仍需 Python API。打包产物在所有业务服务和数据迁移完成前不是可独立使用的发布版。Linux 构建验证需要系统 GTK/WebKitGTK 开发包；若环境缺少这些共享主机依赖，不要擅自安装，记录为验证阻塞并在具备依赖的 CI/开发机完成。

`DAILYPAPER_DATA_DIR` 可指定本地数据目录（默认 `runtime/`）。恢复备份前必须先停止服务。若端口被其他服务占用，先确认进程命令行确实属于 DailyPaper 再停止，不要误杀其他服务。

## 提交前验证

代码改动在提交/标记 PR Ready 前至少运行：

```sh
uv run python -m unittest discover -s tests -v
cd frontend
npm run typecheck
npm run build
```

- 依赖变化后同步 `pyproject.toml`、`uv.lock` 并运行 `uv sync --locked`。
- Rust 依赖统一声明在根 `frontend/src-tauri/Cargo.toml` 的 `[workspace.dependencies]`，成员 crate 通过 `workspace = true` 引用；依赖变化需提交根 `Cargo.toml` 与 `Cargo.lock`；至少运行 `cargo fmt --all -- --check`、`cargo test` 和 `cargo check`（使用 `cd frontend/src-tauri`）。Tauri 桌面发布前还需在目标 OS 完成构建与启动检查。
- SQLite storage crate 可独立运行 `cargo test -p dailypaper-storage`，测试新库建表/默认元数据、既有数据重开、bootstrap/AI 开关与敏感配置裁剪、损坏库拒绝迁移，以及显式旧数据导入（只读 inspect、WAL 提交数据、空目标安装、旧 schema 增量补表、PDF/配置复制校验、失败清理与源目录不变、敏感配置不出现在 bootstrap）。
- Rust path resolver 可独立运行 `cargo test -p dailypaper-paths`，测试 legacy `paths.json`、app-data 位置记录的首次创建/后续恢复、环境变量优先级、空值、`~` 扩展、权限与错误配置；该 crate 不复制或移动用户数据；`RuntimePaths` 测试覆盖描述来源与显式切换后的路径更新。
- 桌面 bootstrap 使用 `cargo test -p dailypaper-storage` 覆盖 bootstrap 序列化字段、快照一致性、AI 配置裁剪与数据完整性；Tauri command 是 storage/collector API 的薄异步 IPC adapter；采集状态/调度/触发/期刊命令由 `CollectorManager` 方法驱动，前端 collector、AI provider/设置与摘要翻译/全文解读/推荐偏好保存、PDF 设置/下载/收藏夹查找/本地 PDF 状态与字节/标注、外链打开、首次引导与路径迁移、评分/归档、收藏/笔记与收藏夹导出 service 在 Tauri 下使用 typed IPC；首次引导/路径迁移/评分归档/收藏笔记/PDF 设置/翻译/解读改动需运行前端 typecheck/build。
- Rust crate 测试统一放在各 `frontend/src-tauri/crates/<crate>/tests/` 目录，按模块拆分为独立测试文件（如 `tests/collection.rs`、`tests/service.rs`、`tests/download.rs`），本地 mock HTTP 等共享测试支持放在 `tests/support/mod.rs`，不在 `src/` 子目录中放置单独的 `tests.rs`；需要测试的纯辅助函数通过稳定的公开 API（个别下载/重定向测试接缝使用 `#[doc(hidden)]` 导出）暴露给集成测试。
- 领域 crate 可独立运行：`cargo test -p dailypaper-storage`（含 `paper_sources` upsert/查询/级联/校验、旧数据导入、引导元数据与用户数据检测、显式数据目录迁移校验/复制/PDF/配置/失败清理、校验型 ZIP 备份/检查/恢复（WAL 数据、嵌套 PDF、SHA-256 清单、损坏归档拒绝、覆盖回滚备份与 dry-run）、data_dir 私有文件安全路径/原子写入/权限/符号链接防护、采集批次事务写入/关键词规范化/去重/校验，以及 AI provider 迁移/CRUD/默认切换/legacy 同步/掩码/校验、AI 功能开关部分更新与损坏回落、摘要译文/解读缓存）、`cargo test -p dailypaper-collector`（配置解析、规范化/去重/日期/标签、来源元信息映射、reqwest 重试与 POST/GET 回退、Europe PMC/PubMed 解析与 mock HTTP 搜索，以及窗口解析、双来源并发编排、去重/幂等、dry-run、来源隔离、配置过滤、经 storage 入库的离线服务测试、用户配置/状态/暂存/期刊选择持久化、调度时间与槽位计算、进度快照、manager 手动/定时触发与错误状态、期刊选择校验/过滤/上限与历史）、`cargo test -p dailypaper-ai`（provider 校验/Key 掩码/Debug 脱敏/错误分类/推荐 JSON 解析，以及 rig Responses 经本地 mock HTTP 的翻译/解读/推荐调用与 401/连接失败安全错误）、`cargo test -p dailypaper-runtime`（数据/日志目录初始化与权限，以及 `ExternalUrl` 仅接受无凭据 HTTP(S)、拒绝 `javascript:`/`file:`/`mailto:`/`data:`/凭据/控制字符/超长输入）、`cargo test -p dailypaper-pdf`（安全 URL/文件名路径/PDF 头校验、本地 mock HTTP 的流式下载/内容类型/头部/原子替换/>30MB 无上限/失败保留已有文件、重定向策略，、OpenAlex/Unpaywall 开放获取查找 404/失败/回退、`PdfService` 幂等下载/失败保留/收藏夹缓存与自动下载/URL 策略/本地 PDF 校验读取与重开数据库后 `local_pdfs_state` 持久化/缺失文件过滤、JATS 正文提取与 Europe PMC mock 查询/XML 回退、`FullTextService` 本地/开放获取 PDF 经 `pdf4rag` 解析与 Markdown/图片/meta 缓存命中/失效重建/未知论文与全文不可得安全错误，以及 `pdf4rag` 真实 PDF→Markdown 解析）、storage PDF 自动下载/开放获取缓存/本地 PDF 记录与标注 CRUD/跨页格式兼容/输入校验/级联归属测试，以及推荐偏好默认值/关键词空白折叠/NFKC 小写去重/长度与数量校验/描述限制/AI 派生字段与错误回写/损坏 JSON 容错、评分的保存/更新/取消/批量跳过无效、档案归档/恢复前自动归档/列表/删除/过滤已删除论文，以及收藏切换/默认文件夹/笔记校验、收藏页分页（按创建时间倒序/隐藏 1 档与 showHidden/总数与隐藏计数/分页标签/输入校验）、论文/洞察映射/关键词聚合/收藏 Markdown 导出测试；`cargo test --workspace` 需全部通过。
- 可先运行相关测试模块快速迭代，但 PR 合并前运行完整测试。
- Windows 上同样运行完整后端测试。POSIX 文件权限位断言（如新建数据库 `0600`）只在 POSIX 检查；Windows 使用 ACL。跨平台代码不得使用 Unix 专用的 `strftime` 标志（如 `%-m`/`%-d`），备份落盘对 `os.fsync` 使用可写句柄（Windows 只读句柄会报 `EBADF`）；恢复测试打开临时数据库后需释放/`dispose_engine` 再清理临时目录，避免 Windows 文件占用错误。
- **纯文档改动**：至少运行 `git diff --check`，核对新增/修改的相对链接、文件路径、命令和任务索引是否指向真实存在的文件；不要求重复运行与改动无关的代码测试。

## UI 与交互回归

涉及 UI、路由、Pinia 状态、评分、收藏、日期切换等改动的任务，除 `npm run typecheck` 与 `npm run build` 外，还必须用真实浏览器核对：

- 桌面宽度（约 1280px）与移动宽度（约 390px）：布局不横向溢出，Console 无错误。
- 视觉保持既有基线，不引入新的设计系统或破坏既有页签/卡片样式。
- 全局 light/dark：首次无本地偏好时跟随系统 `prefers-color-scheme`（系统切换实时生效），顶部 `#theme-toggle` 手动切换浅/深并持久化 `dailypaper.theme`，旧 `dailypaper.pdfTheme` 自动迁移；1280px/390px 下推荐、收藏夹、论文池、偏好、设置与首次引导页在浅/深主题均无横向溢出，深色无残留白底表面（tooltip 反色与 PDF 纸面除外），输入/select/textarea/弹层/资源面板/tooltip/toast/图标高亮/空状态与错误状态可读，Console 无错误。
- 评分后当前卡片原地更新，不因评分重新排序或跳动；完成态“今日推荐/其他论文”分组正确且不重复。
- 论文卡片信息与交互：无独立 DOI 文本、无重复 PDF 文字入口、无直达补充材料时不显示回落入口；资源/工具按类型显示图标（GitHub/GitLab 不同，Zenodo 使用清晰方形 ze 标记，Kaggle 使用 k 标记，PDF 使用专用 PDF 图标，缺失品牌/附件使用 `附`/`数`/`链` 单字徽标）；摘要/方法/贡献保持完整多行与展开/收起；评分未评分显示五档，评分后折叠为选中档，悬停/聚焦动画展开可重选，取消评分恢复五档；收藏夹 `FavoriteTools` 无重复 PDF 文字入口。
- 图标 tooltip 与 hover：图标悬停/聚焦时 tooltip 显示完整资源标题（不是图标名/品牌缩写，重复类型标签不重复拼接），位于图标上方且不被指针遮挡/不超出视口；图标本身按类型高亮（PDF 红色、GitHub 深色、GitLab 橙红、Zenodo 蓝色、Kaggle 蓝色等）；PDF 图标渲染为可辨识的 PDF 标记；同类型多个链接合并为单个图标 + 右上角数量角标，悬停/点击/键盘聚焦在图标上方显示包含全部可点击链接的面板（链接名称与紧凑 URL），移入面板保持打开，移出/外部点击/Escape 关闭，键盘 Tab 进入链接并保持焦点。
- 关键词聚合：卡片顶部关键词可点击并跳转 `/daily?keyword=<词>`；论文池显示 `#keyword-filter`（关键词、匹配数量与清除），`/api/pool?keyword=` 只返回关联论文且与日期/期刊/搜索/排序/分页组合正确，`/api/keywords` 返回聚合计数；关键词按 NFKC/大小写/空白规范化匹配，切换日期保留关键词查询，清除关键词保留日期，重置筛选也会清除关键词。
- 回到顶部：长页面滚动到接近底部（距底 ≤160px 且已滚动）时右下角出现圆形向上箭头按钮（桌面右侧固定、移动端右侧 16px，不横向溢出），悬停有“回到顶部”提示，点击平滑回到顶部并隐藏；页面中部不显示；PDF 覆盖层打开时不显示。
- 390px 无横向溢出。
- 推荐页、论文池、收藏夹顶部的每页条数选择（10/20/50）与上一页/下一页可用，切换后仅加载当前页；`/api/data` 只返回轻量 bootstrap，不返回全量论文/推荐/反馈。
- 论文池默认展示全部论文（含 `poolOnly` 与 1 档/不感兴趣）：1 档评分后卡片仍在原位置且总数不变；按采集日筛选（含只有 `poolOnly` 的日期）与按期刊筛选计数正确；`#sort-select` 的发表时间新→旧/旧→新排序在跨页时保持顺序；`/api/pool` 返回完整池且响应不含旧 `scope`/`eligibleTotal`/`hiddenScope`/`availability`/`runs` 字段，旧 `/api/archive`、`/api/preferences/export` 与 `/api/feedback/clear` 返回 404。
- 设置页 AI 功能开关可独立切换并持久化；关闭翻译后卡片语言按钮隐藏，关闭总结后方法/贡献解读区隐藏，关闭推荐 AI 后偏好页 AI 行隐藏且本地模式正常；重新开启后恢复。
- 旧 `/YYYY-MM-DD/` 链接仍重定向到 `/daily/YYYY-MM-DD`。
- PDF 阅读器与标注：打开本地 PDF 后主区域由 PDFium（`@embedpdf/engine`）瓦片渲染，不出现 iframe（仅失败/锁定/兼容模式降级）；加载资源全部来自本机、无外部 CDN；拖选文本出现图标式浮动工具条（初始只显示单个当前色画笔圆点，鼠标悬停展开 4 色色板，点击/Enter/触屏轻点也可展开；分隔线右侧为高亮/下划线/删除线/备注文字动作图标，无可见文字），选择色块只改变画笔颜色与选区预览、不创建标注；点击文字动作后颜色/类型/quote 通过 `/api/papers/{id}/annotations` 保存（跨页选区以 `pages` 保存单个标注）；高亮/下划线/删除线颜色与坐标随缩放（150% 时保留页首与左边缘，瓦片约 512px 1:1 设备像素）与横向滚动条拖动保持对齐；跨页标注各页绘制、页范围显示、刷新/重开后完整恢复、“注”徽标仅最后一页并可聚焦备注；备注输入 650ms 自动保存或失焦保存，含“输入+尾随空格停顿后续写”不丢空格，刷新/重开后 mark/note 仍存在，侧栏卡片点击跳页并选中，删除图标同时更新 API/侧栏/工具栏徽标；“备注”动作创建高亮并聚焦；纵向/横向自定义滚动条轨道可见、可拖动，侧栏内容可滚动且只保留 PDF 内容区内部一条纵向滚动条（无页面/侧栏原生滚动条），关闭后页面滚动位置恢复；点击侧栏标注卡片平滑滚动并将对应标记居中选中（跨页卡片定位首页），点击“注”徽标定位当前页标记并聚焦备注，页码与 URL 同步；锁定/读取失败时“兼容模式”真实显示 iframe；主题切换（顶部 `#theme-toggle` 或阅读器 `#pdf-theme-toggle`）时界面 token 同步更新、两者状态与持久化一致、纸面保持白底原色；390px 下工具栏两行图标不溢出、色板与选区菜单不超出视口、滚动条不覆盖页面、触摸长按选词出现工具条、轻点画笔圆点展开色板后选色、高亮不强制开抽屉而“备注”打开，面板抽屉可开合；顶部图标 tooltip 在空间不足时显示在图标下方；Console 无错误。
- URL 状态同步：推荐页 `date`/`page`/`pageSize`、收藏夹 `page`/`pageSize`、论文池日期路径与 `q`/`keyword`/`journal`/`sort`/`page`/`pageSize` 在操作后即时反映到 URL；刷新、直接打开深链与浏览器前进/后退恢复相同日期、筛选、排序、分页与数据，且论文池搜索输入不丢字、不产生重复请求风暴。全局 `hidden=1`、卡片 `open`/`zh`（展开字段与中文译文）刷新/深链可恢复，离开卡片路由不残留 `open`/`zh`；设置页 `journals`/`schedule`/`paths`/`provider`/`advanced`/`tech` 与首次引导 `onboarding=1..4`/`collect=1` 刷新恢复，取消/提交/完成/跳过或后退后参数清理干净。PDF 打开写入 `pdf`，页码/缩放/适合宽度/标注侧栏/选中标注同步并在刷新后恢复；窄屏侧栏默认关闭且可恢复；关闭或 `Escape` 清理全部 `pdf*` 参数并保留底层列表参数（如 `q`）。无效/越界/重复/恶意 query（日期、枚举、页码、`pageSize`、PDF ID、`open`/`zh` token、`provider`、`onboarding`）被忽略或规范化；API Key、路径输入、笔记/偏好等敏感或长草稿不出现在 URL 中；1280px 与 390px 无横向溢出、浅/深主题正常、Console 无错误。
- 页面切换与缓存：在每日推荐、收藏夹、论文池、偏好、设置之间通过左侧侧栏切换时，页面 DOM/滚动列表不重新挂载、不重新拉取已加载页面数据、不出现闪白/布局抖动或滚动条跳变；每页已输入但未提交的表单草稿、展开状态、筛选/分页/日期与偏好档案状态在返回后保留；隐藏页面不会因其他页面 URL 变化发起请求或改写 URL；直接刷新深链或浏览器前进/后退仍按 URL 恢复对应页面数据。
- 桌面模式（Tauri）：自定义标题栏仅显示应用图标（不显示 DailyPaper 文字或当前页面名称，点击侧栏不显示对应标题）、可拖拽、双击最大化/还原，最小化/最大化还原/关闭按钮、标题栏 light/dark 切换、检查更新与采集进度胶囊可用；左侧侧栏可折叠为图标栏并持久化、折叠时 tooltip/无障碍名称完整，选中页签仅高亮文字无背景；引导/加载/后端启动失败页与 PDF 覆盖层下标题栏仍可操作；点击卡片 DOI/资源/补充材料/远程开放获取 PDF 等 HTTP(S) 外链调用系统默认浏览器打开且 WebView 不跳转/不出现空白页，`javascript:`/`file:` 等非法链接被拒绝并给安全错误；打开多个本地 PDF 后标题栏显示 Chrome 风格 PDF 标签页，标签随数量增加自动缩短宽度，选中标签仅文字高亮、无背景色块或顶部色条，悬停标签出现背景反馈，点击切换、X 关闭（当前标签关闭切换到相邻标签/最后关闭覆盖层），返回按钮/`Escape` 与点击左侧栏隐藏覆盖层但保留标签与查看器实例，页面切换后 PDF 画面/渲染层不得残留在其他页面上方或拦截点击，侧栏仍可操作；在 PDF 阅读到指定页/缩放/标注后切换到侧栏其他页面再重新点击同一 PDF 标签，应直接恢复原页码/缩放/状态且不出现 PDF 重新加载（无引擎/文件重载、无跳回首页），URL 仅在可见时带 `pdf*` 参数；收藏页在桌面下通过 `get_favorites_page` Rust IPC 读取：点击任意论文卡片收藏后切换收藏页可见该论文（即使之前打开过收藏页并由 KeepAlive 缓存），取消收藏后收藏页移除该论文；在每日推荐/论文池切换分页或重新加载兼容 HTTP 页面后收藏星标仍与 SQLite 一致（`list_favorites` 覆盖），收藏/隐藏/分页状态重开应用后保持；收藏页下载 PDF 成功后切换左侧页签再返回，下载/查找按钮仍保持隐藏，重开数据库/应用后本地 PDF 状态仍在；后端初始化与 IPC 不阻塞 UI 主线程（窗口出现后滚动/切换页面不卡顿，采集触发不再阻塞或崩溃）；侧栏导航带图标且无横向溢出，应用图标与 `public/favicon.svg` 一致；浏览器模式不出现标题栏且主题按钮仍在顶部页签。
- 新功能对应的交互、错误提示、空状态和移动端布局正常；按功能文档中的不变量逐项检查。

## 数据安全与测试约束

- 单元测试使用临时数据库和合成论文记录，不依赖 `runtime/`、私有数据库、API Key 或网络。
- 测试结束清理引擎/临时目录；不要将测试数据库、PDF、日志或备份写入仓库。
- 涉及备份恢复时，先停止服务；恢复前默认拒绝覆盖，显式覆盖前会创建回滚备份。详见 [data-management.md](../features/data-management.md) 与 [data.md](../architecture/data.md)。
