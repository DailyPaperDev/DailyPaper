# 系统总览

DailyPaper 是本地优先、前后端分离的论文推荐与阅读跟踪应用。新安装启动时自动创建 SQLite schema 和默认元数据，不依赖预置论文语料或内容构建步骤。

```text
Europe PMC / PubMed
        │
        ▼
collector providers → normalize/de-duplicate → transactional ORM insert
                                                   │
Vue 3 + Pinia ── HTTP /api ──► FastAPI API ◄──── SQLite
                                                   │
                                                   └── ratings/archives, profile,
                                                       favorites, AI settings, PDFs,
                                                       PDF annotations/notes
```

## 边界与分层

- **后端**（`src/dailypaper/`）：Python 3.12、FastAPI、SQLAlchemy 2、SQLite；只暴露 `/api/*`，不托管 HTML、静态资源或前端外壳。详见 [backend.md](backend.md) 与 [data.md](data.md)。
- **前端**（`frontend/`）：Vue 3 + TypeScript + Pinia + Vue Router + Vite；开发时由 Vite 将 `/api` 代理到后端并配置本地 CORS。详见 [frontend.md](frontend.md)。
- **本地数据**：默认 `<project>/runtime/`；`DAILYPAPER_DATA_DIR` 可整体迁移数据库、PDF 和本地配置。SQLite 数据库是论文与读者状态的唯一运行时来源。
- **公开来源**：Europe PMC 与 PubMed 采集候选论文，经校验、去重后直接事务写入 SQLite。功能细节见 [collection.md](../features/collection.md)。
- **AI 能力**：按需调用用户配置的 provider 进行摘要翻译、方法/贡献解读和可选的推荐偏好扩展；未配置或未启用时安全跳过/回退，API Key 仅保存在本地私有数据库。相关功能见 [paper-reading.md](../features/paper-reading.md) 与 [recommendations.md](../features/recommendations.md)。

功能行为、交互不变量与功能相关 API 按功能写在 `docs/features/`；整体文档地图见 [docs/README.md](../README.md)。
