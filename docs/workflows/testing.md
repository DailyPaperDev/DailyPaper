# 测试规范

本规范约束 DailyPaper 的测试分层、文件位置、隔离方式与断言风格；实际命令、启动方式和真实桌面验收清单见 [verification.md](verification.md)。

## 基本原则

- **先复现、再修复**：修复 bug 时先添加能稳定复现问题的回归测试；无法在离线单测中复现的桌面问题，至少在验证记录中写明手工复现步骤与结果。
- **离线、隔离、可重复**：所有自动测试必须离线运行，使用临时数据库、合成论文、临时目录与本地 mock HTTP；不得读取真实 `runtime/`、用户数据库、PDF、API Key 或访问外网。
- **测试公开行为，不绑定实现细节**：优先断言返回值、IPC 参数、渲染结果、可访问名称与持久化行为；不要断言私有函数调用顺序、无意义快照或易变的整页 DOM 字符串。
- **一个测试聚焦一个行为**：Arrange / Act / Assert 清晰分区；边界值、失败路径、取消/回滚与安全错误至少各覆盖一项。测试失败信息必须能直接指出行为与期望。
- **随机与时间可控**：日期/时区使用固定输入与 Asia/Shanghai 规则；防抖、轮询、rAF、重试等待使用 fake timers 或可注入时钟/端点，禁止依赖真实 sleep 造成偶发失败。

## 分层与放置规则

### Rust

- **纯逻辑单元测试**：放在对应 `src/*.rs` 的 `#[cfg(test)] mod tests` 中，覆盖规范化、去重、排序、校验、URL/路径策略、几何/坐标映射与提示词构建等纯函数。
- **crate 集成测试**：放在 `src-tauri/crates/<crate>/tests/<module>.rs`，按模块拆分文件；共享临时数据库、mock HTTP、fixture 与测试辅助放在 `tests/support/mod.rs`。不要在 `src/` 中新建独立 `tests.rs`。
- **存储与迁移测试**：用临时目录/临时 SQLite 打开独立数据库，覆盖全新初始化、旧版本升级、数据保留与环境变量覆盖拒绝；迁移失败测试必须断言原库/原目录未被破坏。
- **API/IPC 测试**：放在 `dailypaper-api/tests/`，通过可注入 helper（如 `*_with_service`/`*_with_lookup`/mock HTTP）避免真实网络；`dailypaper-api` 集成测试共享临时 SQLite，必须单线程运行（`--test-threads=1`）。
- **网络相关测试**：使用 `127.0.0.1` 本地 mock server；运行命令时按 [verification.md](verification.md) 清除代理环境变量，确保测试不继承系统/CI 代理。动态代理测试使用伪代理验证切换，不访问真实代理或公网。

### 前端

- **`tests/unit/`**：`domain` 纯函数、composables 与 Pinia stores；mock 最外层 IPC/时钟，验证状态变化、竞态保护、错误回滚与持久化键。
- **`tests/components/`**：Vue Test Utils + happy-dom 的组件交互与结构契约；通过角色/可访问名称/稳定 `data-*` 钩子查询，覆盖键盘、焦点、禁用/加载、空态与错误态。
- **`tests/pages/`**：真实 Router + Pinia + i18n 页面集成，mock IPC 层；覆盖路由参数、URL 同步、页面缓存激活、刷新/深链恢复与跨组件流程。
- **`tests/css/`**：PostCSS + Vite CSS 管线契约，验证 `src/styles.css` 导入顺序、选择器/级联、主题 token、布局断点与关键样式不变量；不要把完整 CSS 源码复制进断言。
- **`tests/agent-ui/`**：四个内部包的 reducer、消息/工具状态、Markdown/引用解析、HTML 沙箱与锚点隔离、SVG 归一化/标题/缩放、产物保存与布局交互契约。
- **`tests/agent/`**：`AgentPanel`、IPC service/store、流式合并、全屏列宽、PDF 侧栏/快照/pending 标注/聚焦高亮 CSS 契约。

## Mock 与依赖边界

- **Rust**：网络调用注入端点/客户端或使用本地 mock server；文件选择/系统对话框不进入自动测试；时间与重试间隔通过参数/测试时钟控制。
- **前端**：Tauri `invoke`/`listen` 与插件调用在 service 或 `services/desktop.ts` 边界 mock，不在组件内部伪造全局对象；需要验证真实参数时断言 mock 收到的 payload。
- **IPC 契约变更**：同时更新 Rust 类型/命令测试、前端 `src/types/api.ts`、service 单元测试与页面/组件测试，确保字段名与可选性一致。
- **外部依赖**：不新增需要网络的测试依赖；CSS 测试使用已有 PostCSS/Vite 管线；组件测试保持 happy-dom，不引入浏览器 E2E 依赖替代离线测试。

## 按变更类型的最低测试要求

| 变更 | 最低要求 |
| --- | --- |
| 修复 bug | 1 个在修复前失败、修复后通过的回归测试（或说明为何只能桌面验收） |
| 新/改 Rust 领域逻辑或算法 | 对应 crate 单元测试 + 受影响集成测试 |
| 新/改 SQLite migration 或存储读写 | storage 迁移/读写测试，含旧数据兼容与失败不破坏原数据 |
| 新/改 Tauri IPC、事件或字段 | `dailypaper-api` 测试 + 前端 service/store 测试 + 页面/组件契约测试 |
| 新/改前端页面、组件交互或状态 | component/schema 或 page 集成测试，覆盖成功/失败/空态/键盘 |
| 新/改主题、布局或关键 CSS 规则 | `tests/css/` 契约测试；必要时手工检查 light/dark 与最小宽度 |
| 新/改 Agent UI、HTML/SVG 产物或沙箱 | `tests/agent-ui/` + 相关 `tests/agent/` 与 CSS 契约测试 |
| 新/改数据迁移、私有文件或安全路径 | 临时目录回归测试，验证拒绝非法路径/符号链接与环境变量覆盖 |

## 断言与可维护性

- 错误路径必须断言安全错误信息或分类，且不泄露 API Key、完整本地路径、笔记/全文或底层响应体；同时断言失败时状态回滚或保持原值。
- 异步 UI 测试等待明确的条件（`flushPromises`、元素出现/消失、状态收敛），禁止固定睡眠；流式文本按增量/合并边界断言，不依赖真实模型响应。
- CSS 契约测试优先断言变量、导入顺序、选择器存在/缺失与关键属性，避免脆弱的具体像素值；确需布局尺寸时同时说明约束来源。
- 一个测试文件只覆盖一个模块/页面；测试名使用 “行为 + 条件 + 期望结果”，新增辅助函数放在最近公共 `helpers.ts`/`tests/support/mod.rs`，不复制粘贴大段 fixture。
- 允许删除被重构淘汰的无意义测试，但必须保留对应行为覆盖并在任务记录说明；不得为了让测试通过而放宽真实校验或跳过失败路径。

## 执行与验收

开发过程中优先运行最接近改动的测试，提交前按 [verification.md](verification.md) 执行完整前端/Rust 检查与 `git diff --check`。测试通过不等于桌面验收完成：系统保存对话框、托盘、独立窗口、拖拽、真实 PDF 渲染/选区等平台交互仍需按验证清单手工确认。
