# 私有数据与本地安全约束

- 不提交 `runtime/`、数据库、PDF、日志、缓存、备份、临时数据库、`node_modules/`、`dist/`、`src-tauri/target/` 或 API Key。
- 配置中心 `config/app.json` 通过 storage 私有文件原子读写；不以 localStorage 作为权威来源。界面主题等展示缓存可保留本地偏好，但启动以配置中心为准。
- 私有 JSON/文本文件仅经 storage 校验后的相对路径读写，拒绝绝对路径、`..`、反斜杠与符号链接读取；POSIX 下目录 0700、文件 0600，写入采用临时文件 + 原子替换。
- PDF 与附件只保存安全文件名，不把绝对路径或用户原始文件名写入数据库；删除附件时先删记录再清理磁盘文件。
- 数据迁移在修改目标前校验，失败保持原目标并清理暂存；迁移前建议退出应用。
- API Key 仅保存在本地数据库或用户输入路径，公开 API/日志/Debug 输出只暴露掩码或安全错误分类；错误文本不包含密钥、笔记、全文、PDF 内容或本地绝对路径。
- Agent 对话 JSONL、artifacts、PDF 索引与被引论文缓存只写入受保护的数据目录；向模型发送的内容限于用户问题、当前页/选区上下文、必要工具输出和用户请求的快照。
- GA4 隔离页只由 `127.0.0.1` 随机端口上的临时服务提供，路径带会话随机令牌并使用严格 CSP；隐藏 WebView 为 `incognito` 且不在 capabilities 中，导航、下载和新窗口均被拒绝；`analytics/client.json` 作为私有文件经 storage 原子读写，事件参数与回调体有严格大小/字段校验，前后端令牌桶、重复抑制与批次间隔限制事件量且失败不重试。Analytics 默认启用并向 Google 发送 `app_open`、匿名 `page_view`/`ui_action` 与业务白名单结果等显式 `gtag('event', ...)` 事件，不附带论文、笔记、搜索词、输入值或 PDF 内容，可通过 `DAILYPAPER_GA_MEASUREMENT_ID=off` 关闭。
