# 运行与验证

## 启动服务

要求 Python 3.12、`uv`、Node.js 与 npm。首次使用先同步依赖：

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
- 可先运行相关测试模块快速迭代，但 PR 合并前运行完整测试。
- Windows 上同样运行完整后端测试。POSIX 文件权限位断言（如新建数据库 `0600`）只在 POSIX 检查；Windows 使用 ACL。跨平台代码不得使用 Unix 专用的 `strftime` 标志（如 `%-m`/`%-d`），备份落盘对 `os.fsync` 使用可写句柄（Windows 只读句柄会报 `EBADF`）；恢复测试打开临时数据库后需释放/`dispose_engine` 再清理临时目录，避免 Windows 文件占用错误。
- **纯文档改动**：至少运行 `git diff --check`，核对新增/修改的相对链接、文件路径、命令和任务索引是否指向真实存在的文件；不要求重复运行与改动无关的代码测试。

## UI 与交互回归

涉及 UI、路由、Pinia 状态、评分、收藏、日期切换等改动的任务，除 `npm run typecheck` 与 `npm run build` 外，还必须用真实浏览器核对：

- 桌面宽度（约 1280px）与移动宽度（约 390px）：布局不横向溢出，Console 无错误。
- 视觉保持既有基线，不引入新的设计系统或破坏既有页签/卡片样式。
- 评分后当前卡片原地更新，不因评分重新排序或跳动；完成态“今日推荐/其他论文”分组正确且不重复。
- 论文卡片信息与交互：无独立 DOI 文本、无重复 PDF 文字入口、无直达补充材料时不显示回落入口；资源/工具按类型显示图标（GitHub/GitLab 不同，缺失品牌/附件使用 `附`/`数`/`链` 单字徽标）并有 tooltip/`aria-label`；摘要/方法/贡献保持完整多行与展开/收起；评分未评分显示五档，评分后折叠为选中档，悬停/聚焦动画展开可重选，取消评分恢复五档；收藏夹 `FavoriteTools` 无重复 PDF 文字入口；390px 无横向溢出。
- 推荐页、论文池、收藏夹顶部的每页条数选择（10/20/50）与上一页/下一页可用，切换后仅加载当前页；`/api/data` 只返回轻量 bootstrap，不返回全量论文/推荐/反馈。
- 论文池默认展示全部论文（含 `poolOnly` 与 1 档/不感兴趣）：1 档评分后卡片仍在原位置且总数不变；按采集日筛选（含只有 `poolOnly` 的日期）与按期刊筛选计数正确；`#sort-select` 的发表时间新→旧/旧→新排序在跨页时保持顺序；`/api/pool` 返回完整池且响应不含旧 `scope`/`eligibleTotal`/`hiddenScope`/`availability`/`runs` 字段，旧 `/api/archive`、`/api/preferences/export` 与 `/api/feedback/clear` 返回 404。
- 设置页 AI 功能开关可独立切换并持久化；关闭翻译后卡片语言按钮隐藏，关闭总结后方法/贡献解读区隐藏，关闭推荐 AI 后偏好页 AI 行隐藏且本地模式正常；重新开启后恢复。
- 旧 `/YYYY-MM-DD/` 链接仍重定向到 `/daily/YYYY-MM-DD`。
- 新功能对应的交互、错误提示、空状态和移动端布局正常；按功能文档中的不变量逐项检查。

## 数据安全与测试约束

- 单元测试使用临时数据库和合成论文记录，不依赖 `runtime/`、私有数据库、API Key 或网络。
- 测试结束清理引擎/临时目录；不要将测试数据库、PDF、日志或备份写入仓库。
- 涉及备份恢复时，先停止服务；恢复前默认拒绝覆盖，显式覆盖前会创建回滚备份。详见 [data-management.md](../features/data-management.md) 与 [data.md](../architecture/data.md)。
