# 系统总览

DailyPaper 是本地优先的论文推荐与阅读跟踪应用，正从浏览器 Web 应用迁移为 Tauri 桌面应用。迁移期间保留当前功能，Rust 命令按阶段替代 Python API；新安装启动时自动创建 SQLite schema 和默认元数据，不依赖预置论文语料或内容构建步骤。

```text
Current migration bridge:

Vue 3 + Pinia (Tauri WebView) ── IPC ──► Rust/Tauri shell (runtime info, tracing)
          │
          └── HTTP /api (development compatibility) ──► FastAPI ──► SQLite

Target:

Europe PMC / PubMed
        │
        ▼
reqwest collectors → Rust domain services + Rayon CPU work → SQLite
                           ▲                         │
Vue 3 + Pinia ── typed Tauri IPC ───────────────────┘
                           └── rig AI / pdf4rag PDF-to-Markdown
```

## 边界与分层

- **当前业务后端**（`src/dailypaper/`）：Python 3.12、FastAPI、SQLAlchemy 2、SQLite；只暴露 `/api/*`，不托管 HTML、静态资源或前端外壳。迁移期间继续服务尚未移植的功能。详见 [backend.md](backend.md) 与 [data.md](data.md)。
- **桌面后端目标**（`frontend/src-tauri/`）：Tauri 2 + Rust Cargo workspace。已拆分 core/runtime/storage/paths crate；storage 负责全部本地数据管理（SQLx/SQLite API、schema 增量迁移、bootstrap 与显式旧数据目录导入），paths 在 OS app-data 私有保存当前数据目录位置，首次启动写入默认路径，后续启动据此恢复；环境变量仍可显式覆盖。Tauri 启动时校验并打开解析出的数据库，轻量 bootstrap 通过 typed IPC 提供给 Vue；其余业务 API 仍逐步迁移。后续按领域拆分 `dailypaper-ai`、`dailypaper-pdf`、`dailypaper-collector` 与向前端提供 IPC 的 `dailypaper-api`。各 crate 先实现并稳定其 Rust API，再由 application crate 编排，Tauri commands/events 只作为薄 IPC adapter。reqwest/tracing/rig/pdf4rag/Rayon 分配到相应功能 crate。迁移须保留当前业务和私有数据兼容。
- **前端**（`frontend/`）：Vue 3 + TypeScript + Pinia + Vue Router + Vite，桌面版通过 Tauri WebView 运行。桌面路由使用 hash history；尚未迁移的业务服务暂时继续使用 HTTP compatibility path。详见 [frontend.md](frontend.md)。
- **本地数据**：当前 Python backend 默认 `<project>/runtime/`；Tauri shell 在 OS app-data 保存数据目录位置并创建所选 data/log 目录，启动时初始化/增量迁移 SQLite schema 并读取 bootstrap。论文、采集、推荐等业务仍由现有 Python 后端管理，尚未迁移。跨目录切换必须显式校验并可回滚。
- **公开来源**：Europe PMC 与 PubMed 采集候选论文，经校验、去重后直接事务写入 SQLite。功能细节见 [collection.md](../features/collection.md)。
- **AI 能力**：按需调用用户配置的 provider 进行摘要翻译、方法/贡献解读和可选的推荐偏好扩展；未配置或未启用时安全跳过/回退，API Key 仅保存在本地私有数据库。相关功能见 [paper-reading.md](../features/paper-reading.md) 与 [recommendations.md](../features/recommendations.md)。

功能行为、交互不变量与功能相关 API 按功能写在 `docs/features/`；整体文档地图见 [docs/README.md](../README.md)。
