# 论文采集与定时调度

采集能力全部位于 `src-tauri/crates/dailypaper-collector/`，配置/状态/暂存经 `dailypaper-storage` 私有文件持久化，采集结果在事务中写入 SQLite。

## 来源与配置

- 支持 Europe PMC 与 PubMed 公开来源；默认配置内嵌 `config/collector.json`（workspace 下方路径由 collector crate 编译期内嵌），首次启动复制到数据目录 `config/collector.json` 供本地修改；可通过 `DAILYPAPER_COLLECTOR_CONFIG` 指定自定义配置，`DAILYPAPER_COLLECTOR_EMAIL` 可选联系邮箱。
- 配置解析校验来源、期刊分组（`core`/`extended`/`flagship`）、调度时间（Asia/Shanghai，多时间点）与抓取参数；提供 `CollectorConfig::all_journals()` 与期刊选择校验（最多 200 本、拒绝未知期刊、去空白/去重）。
- 状态/历史/去重键与暂存写入数据目录私有文件（`collector-state.json`、`collector-journals.json` 等），通过 storage 受控相对路径 API 原子写入。

## 采集管线

1. **HTTP**：`reqwest` 异步客户端设置合理超时、限速、重试（408/429/5xx 等瞬时失败）；Europe PMC 长查询按期刊/批次拆分，PubMed 使用 POST 表单并支持 GET 回退。
2. **规范化**：标题空白折叠、HTML/JATS 标记清理与实体解码、DOI/标题规范化去重键、日期解析、摘要最小长度、稳定 `pool-*` ID 与标签规则匹配。
3. **并发编排**：`service.rs` 解析窗口（显式参数、`latestRun`、北京时间今日与 `windowDays` 回溯），并发调用已启用 provider；单个来源失败包装进来源报告，不阻断其他来源；合并本地已存在键与本次 `seen_keys` 跨来源/既有数据去重。
4. **dry-run / 事务写入**：`apply=false` 只返回报告不写库；`apply=true` 组装检查期刊计数与 `CollectionBatch` 调用 `Storage::apply_collection_batch` 在单事务写入 run/期刊/论文/关键词关联/来源元信息/meta，并返回新候选与来源状态。`paper_sources` 保存每篇论文公开来源元信息。
5. **进度**：线程安全进度快照包含阶段、百分比、消息与各来源状态，供 `get_collector_status` / 前端进度条读取。

## 定时调度与手动触发

- `scheduler.rs` 按配置的多时间点（Asia/Shanghai）计算下一个运行时刻；`CollectorManager` 维护单任务锁，防止手动与定时并发采集，记录上次运行时间、下一运行时间、最近报告/错误。
- Tauri 启动后注册后台调度轮询；IPC 命令：`get_collector_status`、`get_collector_schedule`、`update_collector_schedule`、`trigger_collect`、`get_collector_journals`、`save_collector_journals`、`get_collector_history`。`trigger_collect(apply, source)` 支持指定来源，运行中返回冲突/运行状态；设置页/引导显示实时进度与失败来源错误。
- 采集状态与前端 stores 通过轮询同步；采集运行中若执行路径迁移会被拒绝（由 API 状态检查）。
