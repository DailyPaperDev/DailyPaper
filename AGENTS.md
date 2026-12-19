# DailyPaper Agent Guide

本文件约束在本仓库中工作的后续代理与开发者。开始改动前，先阅读本文件、`README.md` 和 `docs/architecture.md`。

## 1. 保持当前 UI 设计

当前 UI 是已经确认的基线，**除非用户明确要求视觉改版，否则不要改变外观**。

- 保持浅色、内容优先、单列居中卡片、绿色强调色、sticky 顶部页签的现有视觉语言。
- 不要引入新的设计系统、Tailwind、组件库或全局样式框架。
- `frontend/src/styles.css` 是样式的唯一来源；不要重写颜色、字体、间距、边框、圆角、阴影、响应式断点或布局结构。
- 保留现有模板类名、ID、`data-*` 属性和用户可见文案，例如 `recommend-view`、`recommend-title`、`daily-date-select`、`paper-list`、`paper-entry`、`rate-btn`、`fav-btn`、`toast`、`recommend-empty`。自动化检查和其他页面可能依赖它们。
- 当前页签和路由是 UI 的一部分：`/recommend`、`/favorites`、`/daily/:date?`、`/preferences`、`/settings`；旧链接 `/YYYY-MM-DD/` 重定向到 `/daily/YYYY-MM-DD`。
- 改 UI 相关代码后，必须用真实浏览器核对桌面宽度与约 390px 移动宽度，确认视觉和交互没有回归；不要只凭 `vite build` 判断 UI 正常。

### 必须保留的交互行为

- 每日推荐未完成时只显示“今日推荐”；当天推荐全部评分后，自动显示“今日推荐”和“其他论文 · 按感兴趣程度”，两组不重复并覆盖全部非 1 档论文。
- 评分后当前卡片原地更新，**不能因为评分而重新排序或跳动**。完成态顺序由 `useRecommendationStore().recommendOrder` 冻结；日报归档顺序由 `useArchiveStore().dailyOrderIds` 冻结。推荐卡片显示多维推荐依据标签，评分后的卡片隐藏解释时也不得触发重排。
- 1 档论文默认隐藏；偏好页的“显示”可展开，隐藏论文仍保留在数据中。
- 归档评分需要二次确认；“再次点击确认归档”出现后才执行。归档/重置必须先把当前评分保存为档案再清空活动评分，不能直接丢弃历史评分；偏好页可列出档案并重新启用，启用前若存在不同的活动评分需自动归档；删除档案需二次确认。
- 推荐解释必须展示用户可理解的多维依据（如主题相近、关键词/描述匹配、期刊偏好、新鲜度、探索发现及匹配度），不能只显示推荐关键词，也不要暴露内部特征权重/开发字段。
- 推荐偏好支持关键词和描述；只有用户启用 AI 辅助推荐且已配置 provider 时才调用 AI 扩展关键词，否则使用本地关键词/描述匹配；AI 失败需安全回退到本地匹配并提示，响应与日志不得泄露 API Key。保存偏好后可重建未完成的每日推荐快照；已完成快照仍保持冻结。
- 日期切换会确保对应日期的每日推荐快照存在；切换日期、重新进入页面、修改筛选条件时允许重建排序快照。
- 摘要翻译只在点击“中文”时按需触发；未配置 API Key 时跳转设置页，保存 Key 后继续待翻译的摘要。精编与候选论文共用统一卡片（摘要 → 方法 → 贡献），缺失字段用一致占位，长文本展开/收起不改变列表排序。
- 方法与贡献的 AI 解读只在点击对应「AI 生成方法解读」/「AI 生成贡献解读」按钮时按需触发；未配置 API Key 时跳转设置页，保存 provider 后继续待生成字段。解读只依据标题与摘要，输出 `- ` 要点列表并保留英文专业术语；前端按要点列表呈现并保留长列表“显示全部/收起”。结果写入 `papers.method` / `papers.contribution` 缓存（`paper_insights` 保存生成时间与模型），已有正文不重复调用模型、不覆盖；AI 生成文本只作展示，`recommend.py` 对带生成时间戳的字段跳过特征提取、不得参与评分，生成过程不得重排卡片或改动推荐快照。
- DOI 下方保留「补充材料 ↗」入口：有经过核实的 `supplementaryUrl` 时使用直达地址，否则回落到 `https://doi.org/{doi}`，新标签页打开。`contentSignature` 必须包含 `aiConfigured`，确保已打开的旧标签页通过轮询或窗口聚焦同步 AI 配置状态。
- 收藏夹的 PDF 查找、解读提示词复制、笔记保存、Markdown 导出行为保持不变。
- 本地 PDF 查看器是 `App.vue` 中的覆盖层（由 `ui.pdfViewerId` 控制），不新增路由、不改变页签；关闭后回到原列表，不因下载或打开 PDF 而重排或跳动。无本地 PDF 时仍回退到开放获取链接。
- 首次启动引导是 `App.vue` 在未完成且尚无数据时显示的应用级页面（不新增路由）；步骤为数据目录 -> 期刊范围 -> AI 翻译（可跳过） -> 开始采集，完成标记保存在本地数据库 `meta`。设置页提供重新打开入口。
- 设置页保持精简：provider 表单按需展开，开发/路径细节折叠在“技术信息”，不长期占用版面；采集运行中显示阶段、百分比和来源状态进度条。
- 采集后端同时执行多个来源与 PubMed 分批抓取；`/api/collect/status` 返回进度快照，单来源失败必须隔离且不得影响其他来源。
- 设置页支持配置多个每日采集时间（北京时间 `HH:MM`，旧 `hour` 兼容），并支持校验后在线迁移数据目录：数据库、PDF 与本地配置复制校验成功后切换并保留旧目录；非法路径、非空目录或采集运行中必须拒绝且不改动原数据。迁移通过后台任务与 `/api/paths/migrate/status` 上报阶段/百分比，设置页显示进度条。
- 公共来源请求必须兼容边缘代理和上游限流：Europe PMC 长查询按 ISSN 分批，PubMed 使用 POST 表单并在 HTTP 错误时回退 GET；瞬时 408/425/429/5xx 与网络错误需重试，不能把超长查询直接拼成单个 GET URL。

## 2. 前端结构与组件粒度

前端是 Vue 3 + TypeScript + Pinia + Vue Router + Vite，位于 `frontend/`。严格按职责分层：

| 目录 | 放什么 |
| --- | --- |
| `src/pages/` | 路由页面：页面级组合、页面专属标题/空状态/统计/表单、路由生命周期 |
| `src/components/` | 可复用且有独立职责的较大 UI 单元 |
| `src/stores/` | Pinia 状态与跨页面业务操作 |
| `src/services/` | `fetch` 与后端 API 操作函数 |
| `src/domain/` | 类型化纯逻辑：排序、搜索、高亮、提示词、签名 |
| `src/types/` | API 数据模型 TypeScript 类型 |
| `src/router/` | 路由表与导航 |
| `src/composables/` | 可复用组合式函数 |

当前 `components/` 只保留六个组件：

- `layout/AppTabs.vue`
- `layout/ToastHost.vue`
- `paper/PaperCard.vue`
- `paper/FavoriteTools.vue`
- `paper/PdfViewer.vue`
- `archive/ArchiveControls.vue`

**不要重新拆成大量微组件。** 页面专属的标题、空状态、统计块、按钮、设置表单直接写在对应 `pages` 中；只有跨页面复用或自身构成完整 UI 单元时才新增组件。也不要反过来把完整页面做成一个巨大的 `view` 文件。

- Vue 文件只做逻辑组织、模板组合和展示；关键操作放在 Pinia store 或 `services/*.ts`，长逻辑放在 `domain/*.ts` 或独立 TS 文件，不要在一个 `.vue` 中堆出大段实现。
- 使用 `lang="ts"`，不要新增 `.js` 前端源码；运行 `npm run typecheck` 保证严格类型检查通过。
- 新 API 操作先加到 `src/services/`，再在 Pinia store 中调用；组件不直接拼 API URL。
- 现有组件和路径若需调整，同步更新 `README.md`、`docs/architecture.md` 和本文件中的组件/路由说明。

## 3. 后端与数据约束

- 后端是 API-only：`src/dailypaper/api.py` 只提供 `/api/*`，**不得重新托管 HTML、静态资源或生成前端外壳**。
- 前端开发时通过 Vite 代理访问 `/api`；后端已配置本地 Vite 来源 CORS。不要通过把前端构建产物塞回后端来绕过分离架构。
- Python 使用 `uv` 管理：依赖变更后同步更新 `pyproject.toml` 与 `uv.lock`，并运行 `uv sync --locked`。
- 数据库访问使用 SQLAlchemy 2 ORM，禁止拼接 SQL 字符串；新查询写在 `src/dailypaper/db.py` 的 ORM 模型中，业务层通过 session 调用。
- SQLite 数据库是论文与读者状态的唯一运行时来源。首次启动自动初始化 ORM schema；公开来源采集结果经校验后直接事务写入数据库，不依赖静态论文语料或内容构建步骤。
- `config/collector.json` 只提供公开采集默认值；首次启动会复制到本地数据目录，用户配置、采集状态和期刊选择保存在数据目录。
- `runtime/radar.db` 是本地私有数据库，包含评分、收藏、笔记、译文和 API Key；不要把它当作公开测试夹具或提交进仓库。
- 数据库与 PDF 目录的位置统一由 `src/dailypaper/paths.py` 解析（资源级 CLI 参数 > 资源环境变量 > `<data-dir>/paths.json` > `<data-dir>` 默认值）；数据目录由 `DAILYPAPER_DATA_DIR` 指定，默认 `runtime/`。不要在模块里另拼默认路径；移动既有数据必须显式执行 `dailypaper migrate` 并保留回滚入口。
- 不把敏感信息、API Key、读者数据库、日志、缓存、`.venv/`、`frontend/node_modules/`、`frontend/dist/`、临时数据库或备份提交到 Git。
- 所有仓库文件名和路径必须使用 ASCII；不要引入中文路径。

## 4. 对应文档与维护规则

代码与文档必须一起更新：

| 文档 | 何时更新 |
| --- | --- |
| `README.md` | 启动方式、功能、前端目录结构、环境变量、测试命令变化 |
| `docs/architecture.md` | 前后端边界、API、路由、页面、组件、Pinia store、目录分层变化 |
| `AGENTS.md` | UI 基线、组件粒度、交互不变量或开发约束变化 |

文档中的路径必须指向真实存在的文件或目录；如果删除/重命名了页面、组件、store 或脚本，必须同时修正 README 和架构文档，不能留下旧文件名。

## 5. 任务认领与协作流程

待开发任务位于 `.agent/tasks/`。多人/多代理协作遵循 **小任务、短分支、Draft PR 先行、小步提交、频繁同步、仅 PR 合并**。开始开发前先同步远程并确认任务未被认领；**不要直接在 `main` 上开发任务**，也不要在没有成功推送认领提交和 Draft PR 的情况下开始实现。

### 5.0 基本原则

- 一个任务只对应一个任务分支和一个 PR；不要把多个无关任务塞进同一分支。
- 认领成功后立即推送并创建指向 `main` 的 Draft PR，让团队看到正在进行的工作与计划修改的共享文件，减少重复认领和并行修改同一区域。
- 已推送或已开 PR 的任务分支禁止 `rebase` 和 `git push --force`；需要同步时用 merge 合入 `origin/main`，保留可审计历史并方便 PR 合并。
- 分支生命周期尽量短（建议 1–2 个工作日内完成并合并）；大任务拆成多个可独立合并的小任务/阶段 PR，避免长期分支累积冲突。
- **任何变更合入 `main` 只能通过 PR**；不允许在本地 `main` 直接修改、直接 `git push origin main` 或绕过 PR 合并。PR 合并前必须处理冲突并完成必要验证。

### 5.1 开发前同步 `main` 与任务分支

每次开始开发（包括继续已有任务）前，先确认工作区干净并同步远程：

```powershell
git status --short
git switch main
git fetch origin
git pull --ff-only
```

- 有未提交改动时，先提交到自己的任务分支或妥善暂存，不要用 `pull` 覆盖工作。
- `git pull` 失败、有冲突或远程不可达时，先解决 Git 问题；不要跳过同步直接开发。
- 在任务分支继续开发前，也要合入最新 `origin/main`。至少在每天首次开发、开始修改共享文件前、其他 PR 合并后、准备大提交或标记 PR Ready 前执行：

```powershell
git fetch origin
git merge --no-edit origin/main
```

- 已推送/已开 PR 的分支只使用 merge，不要用 `rebase` 重写已发布历史，也不要 `git push --force`。
- 合入 `origin/main` 遇到冲突时，在当前任务分支解决并保留双方功能，运行相关测试后再继续；不要丢弃或覆盖他人的已合并提交。

### 5.2 认领任务：分支 + Draft PR 先行

1. 只选择 `.agent/tasks/` 中 `status: pending` 的任务；先检查远程分支、打开 PR 和任务状态，已有同名任务分支、打开中的 PR 或任务已是 `in_progress` 时不得重复认领：

```powershell
git fetch origin
git ls-remote --heads origin "task/DP-<id>-*"
gh pr list --state open --search "DP-<id> in:title"
```

2. 从最新 `main` 创建任务分支，分支名使用 ASCII：

```powershell
git switch main
git pull --ff-only
git switch -c task/DP-001-python-auto-collect
```

3. 立即修改对应任务文件 front matter，明确表示“已认领、正在该分支开发”：

```yaml
status: in_progress
owner: <你的名字>
branch: task/DP-001-python-auto-collect
claimed_at: 2026-12-18
```

4. 立即提交并推送认领提交：

```powershell
git add .agent/tasks/DP-001-python-auto-collect.md
git commit -m "Claim DP-001: Python 自动采集论文"
git push -u origin task/DP-001-python-auto-collect
```

5. 推送成功后**立即创建一个指向 `main` 的 Draft PR**，表示该任务正在开发；PR 标题包含 `DP-<id>`，正文写明当前状态、范围和计划修改的共享文件：

```powershell
gh pr create --draft --base main --head task/DP-001-python-auto-collect   --title "DP-001: Python 自动采集论文"   --body "Status: in_progress

范围：...
计划修改的共享文件：..."
```

**认领成功的标志是：任务文件显示 `status: in_progress`、远程任务分支可见、且对应的 Draft PR 已创建并指向 `main`。** 这三点完成前不要开始实现；如果推送或创建 PR 失败，任务尚未成功认领，先解决 Git/网络/权限问题。不要把认领提交直接推到 `main`。若仓库暂时不支持 Draft PR，则创建普通 PR 并在标题/正文标注 `WIP / in_progress`，在完成前不得合并。

### 5.3 小步提交与增量推送

- 按单一逻辑职责拆分提交（例如：模型/后端逻辑、API、前端交互、测试、文档）；不要把功能实现、重构、格式化、无关文档和大量未验证改动堆在一个大提交里。
- 每个提交尽量可审查、可运行；除生成文件/迁移文件外，单次提交聚焦一个模块，建议有效改动控制在约 200–300 行以内，超过时继续拆分。
- 提交信息带任务 ID 和类型前缀，例如 `DP-001: feat: ...`、`DP-001: fix: ...`、`DP-001: test: ...`、`DP-001: docs: ...`；同一任务用多个小提交呈现方案演进。
- 每完成一个可验证的小步骤就提交并推送到任务分支（Draft PR 会持续更新），不要长时间只在本地堆积大量未推送提交。
- 推送前先执行 5.1 的同步步骤，运行相关测试并确认 `git diff --check` 无空白错误；不要把密钥、数据库、PDF、日志、缓存、`node_modules/`、`dist/` 或临时文件提交到 Git。

### 5.4 减少冲突的文件规则

- 只改与任务直接相关的文件和行；禁止顺手全文件格式化、批量重排 import/函数/样式、无必要重命名或移动既有符号/文件。不要修改其他任务分支正在处理的文件，除非本任务确实需要，并在 Draft PR 正文说明。
- 对共享热点文件（如 `src/dailypaper/api.py`、`store.py`、`db.py`、`recommend.py`、`frontend/src/types/api.ts`、`frontend/src/stores/*`、`frontend/src/styles.css`、`components/paper/PaperCard.vue`、`README.md`、`docs/architecture.md`、`AGENTS.md`、`.agent/tasks/README.md`）保持最小增量修改：
  - 新模型、函数、路由、类型、样式优先追加到文件现有分区末尾或对应扩展点，不搬动既有代码块；
  - 一个共享文件的相关修改尽量集中在独立的小提交中，PR 正文列出涉及的共享文件；
  - 任务索引与文档新增内容追加在对应表格/章节末尾，不重排既有条目或重写无关段落。
- 修改共享文件前先查看打开的 PR：`gh pr list --state open`。若其他进行中的 PR 正在修改同一共享文件，先协调合并顺序；后合并的分支负责合入最新 `origin/main` 并解决冲突。无法协调时拆分修改或等待依赖 PR 合并，不要互相覆盖。
- 数据库/API 演进优先采用向后兼容的追加方式（新表、新字段、新路由），把模型、API、前端类型和测试放在同一任务内的小提交序列中；不要在多个并行任务中拉扯同一旧结构。
- 提交前检查 `git diff --check`、`git diff --stat` 和冲突标记；只提交属于本任务的预期文件。

### 5.5 完成、冲突解决与 PR 合并

- 完成后把任务文件改为 `status: done`，补齐实现与验证结果，更新相关文档；提交并推送到同一任务分支。
- 标记 Ready 前再次合入最新 `origin/main` 并解决冲突：

```powershell
git fetch origin
git merge --no-edit origin/main
```

- 如出现冲突，在当前任务分支手动解决并保留双方功能，重新运行相关测试；禁止用 `--force` 覆盖他人提交，不要跳过验证直接合并。
- 在 PR 正文补充变更摘要、测试/浏览器验证结果和影响范围；运行第 6 节要求的验证后，将 Draft PR 转为 Ready：

```powershell
gh pr ready <pr-number>
```

- 只通过 PR 合入 `main`，启用或执行 PR 合并：

```powershell
gh pr merge <pr-number> --auto --merge
```

- 合并后同步本地 `main` 并确认 PR 状态为 `MERGED`：

```powershell
git switch main
git pull --ff-only
gh pr view <pr-number> --json state,mergeCommit
```

### 5.6 放弃或暂停任务

- 把任务文件恢复为 `status: pending`，清空 `owner` / `branch` 并写明原因，提交并推送到原任务分支。
- 若已创建 Draft PR，先关闭 PR（`gh pr close <pr-number>`）并在任务/PR 中说明放弃原因；由维护者清理旧任务分支，避免后续认领因远程分支仍存在而受阻。

## 6. 运行与验证

首次启动会在 `DAILYPAPER_DATA_DIR`（默认 `runtime/`）创建数据库 schema 与本地配置。Linux 可用根目录 `start.sh`；Windows 推荐用根目录的 `start.cmd`，或：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/start.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/stop.ps1
```

`start.sh` 与 Windows 启动脚本会启动后端 API（默认 `127.0.0.1:8765`）与 Vite 前端（默认 `127.0.0.1:5173`），并通过 HTTP 检查服务健康。设置 `DAILYPAPER_DATA_DIR` 可将数据库、PDF 和本地配置放到指定目录。恢复备份前必须先停止服务；`dailypaper restore` 默认拒绝覆盖，显式 `--overwrite` 前会创建回滚备份。

如果端口被其他服务占用，先确认其进程命令行确实属于 DailyPaper 再停止，不要误杀其他服务。

提交前至少运行：

```powershell
uv run python -m unittest discover -s tests -v
cd frontend
npm run typecheck
npm run build
```

涉及 UI、路由、Pinia 状态、评分、收藏或日期切换的改动，还应通过真实浏览器做交互回归，确认无 Console 错误、卡片不跳动、完成态分组正确、旧 `/YYYY-MM-DD/` 链接仍可重定向。
