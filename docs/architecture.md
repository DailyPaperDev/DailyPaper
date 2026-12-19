# DailyPaper architecture

## System overview

DailyPaper is a local-first, frontend/backend-separated application. A new installation creates its SQLite schema and safe default metadata at startup; it does not depend on a preloaded paper corpus.

```text
Europe PMC / PubMed
        │
        ▼
collector providers → normalize/de-duplicate → transactional ORM insert
                                                   │
Vue 3 + Pinia ── HTTP /api ──► FastAPI API ◄──── SQLite
                                                   │
                                                   └── ratings, favorites,
                                                       provider settings, PDFs
```

- `src/dailypaper/` contains the API, SQLAlchemy 2 ORM, collection pipeline and CLI.
- `frontend/` contains the Vue 3 + TypeScript + Pinia + Vue Router application. Vite proxies `/api` during development.
- The backend is API-only: it does not serve HTML, static assets or a frontend shell.
- The default local data directory is `runtime/`; `DAILYPAPER_DATA_DIR` relocates the database, PDF directory and data-directory configuration together.

## Backend modules

| Module | Responsibility |
| --- | --- |
| `config.py` | Project paths, defaults, CORS and application constants |
| `paths.py` | Data directory, database/PDF path resolution and local path configuration |
| `db.py` | ORM schema, engine/session lifecycle and first-run schema/default metadata initialization |
| `store.py` | API state, daily recommendation snapshots/rebuilds, rating archives, recommendation profile, ratings, favorites and settings |
| `onboarding.py` | First-run setup status, safe empty data-directory switch and completion marker |
| `recommend.py` | Multi-signal explainable recommendation scoring, diversity reranking and collection hints |
| `api.py` | FastAPI routes, validation, exception handling and collector lifecycle |
| `ai.py`, `aiproviders.py` | On-demand abstract translation, title/abstract-grounded methods/contribution insights, optional AI recommendation-profile analysis and local provider CRUD; API keys remain in SQLite |
| `pdf.py`, `pdfstore.py` | Open-access lookup, validated PDF download, local file metadata and serving |
| `collector/config.py` | Bundled collection defaults and first-run local copy |
| `collector/normalize.py` | DOI/title/date normalization and stable deduplication keys |
| `collector/providers.py` | Europe PMC (bounded partitioned queries) and PubMed (form POST/GET fallback) adapters |
| `collector/state.py` | Local run state, selected journals and temporary candidate report |
| `collector/service.py` | Parallel collection orchestration and transactional paper/run/journal inserts |
| `collector/progress.py` | Thread-safe overall/source progress snapshots |
| `collector/scheduler.py` | Multi-time scheduled runs (Asia/Shanghai), manual trigger lock and progress/error state |
| `migration.py` | Explicit SQLite/PDF/data-directory migration with verification and rollback safeguards |
| `backup.py` | Consistent SQLite snapshots, PDF archive checksums, validation and restore |
| `cli.py` | `serve`, `collect`, `migrate`, `backup`, `backup-check`, `restore`, `status` and related commands |

### First-run database and collection

`dailypaper serve` initializes all ORM tables and inserts default application metadata if absent. Existing records are left intact. The UI can request collection immediately without an AI provider. Fresh installations see an onboarding flow that covers the data directory, journals and optional AI provider/key; completion is stored in the local database `meta` table. Empty installations may switch to a new data directory from onboarding (`POST /api/setup/data-dir`), which initializes an empty target and updates `paths.json`; installations with papers or reader data are refused and must use `dailypaper migrate`.

Collection runs Europe PMC and PubMed concurrently and fetches multi-batch PubMed details in parallel. A shared `Fetcher` serializes rate-limited request starts safely across threads, retries transient HTTP 408/425/429/5xx and network errors, and supports form-encoded POST bodies. Europe PMC splits long ISSN queries into bounded partitions (kept below edge-proxy URL limits) and fetches them concurrently; PubMed E-utilities uses form POST with a GET fallback on HTTP errors so long queries do not trigger 502/414 failures. Providers normalize and validate candidates; results are de-duplicated against database papers and local seen keys, then inserted with journal/run metadata in one transaction. Retry does not add a candidate already present by normalized DOI or title. A provider failure is reported independently and does not discard results from other sources. `CollectionProgress` records stage, percentage and per-source messages; `/api/collect/status` exposes it so the frontend can render a live progress bar.

`config/collector.json` contains public defaults such as queries, journals, date window, limits and schedule. On first `serve`, it is copied to `<data-dir>/config/collector.json`; that user-local copy is customized by settings (`POST /api/collect/schedule`) and persists `schedule.times` as one or more `HH:MM` values in Asia/Shanghai. Legacy `schedule.hour` remains supported; at least one time is required, duplicate values are normalized, and up to 12 times are allowed. The scheduler triggers at the latest passed time slot not yet satisfied by `lastRunAt`, so multiple daily slots run once each. Collection state and journal selections are stored under the local data directory, not in the repository.

Daily recommendation snapshots are created only for dates with papers. The API returns a client error for an empty date rather than creating a fake snapshot. After first collection, the recommendation page refreshes its data and generates the first snapshot.

### Path resolution and data directory

`paths.resolve_db_path()` and `paths.resolve_pdf_dir()` are the shared resource-path resolvers. An explicit CLI path takes precedence for that resource, followed by its environment override, `paths.json`, then the data-directory default (`radar.db` and `pdfs/`). The data directory is selected by `--data-dir` or `DAILYPAPER_DATA_DIR`, then a `dataDir` entry in `paths.json`, defaulting to `runtime/`. The paths configuration file defaults to `<base-data-dir>/paths.json`; `DAILYPAPER_PATHS_CONFIG` can override it. The start scripts also read `runtime/paths.json` `dataDir` when `DAILYPAPER_DATA_DIR` is unset.

The `GET /api/paths` response reports the data directory, effective resource paths, their sources and the configuration file. `POST /api/paths/migrate` accepts a new absolute path, rejects empty/relative/nested/occupied targets and active collection runs, stages and verifies a copy of the SQLite database, PDF directory and local collector configuration, then atomically switches the running service's database/PDF/configuration paths to the new directory while keeping the old directory as a rollback backup. `dailypaper migrate` remains available for CLI-driven database/PDF moves. The start scripts pass a common data directory to backend and frontend and keep logs/PID files there.

### Local backup and restore

`dailypaper backup --output PATH` creates a ZIP containing a SQLite online-backup snapshot (including committed WAL data) and local PDF files. A manifest records backup/schema format versions, source database path, per-file size and SHA-256. `backup-check` verifies every entry and runs SQLite integrity/schema checks without modifying application data. `restore` verifies into a temporary staging area before installation, supports dry-run, refuses existing data by default, and creates a rollback ZIP before explicit overwrite. The CLI warns that backups contain private data and possibly API keys; stop the server before restore.

## Database model and access

Every database read/write uses the SQLAlchemy ORM and session helpers in `db.py`. Business modules use mapped entities and ORM statements rather than string-built SQL. SQLite connections enable foreign keys and WAL journaling. `init_db` creates all current tables and safe first-run metadata.

| Model/table | Stored data |
| --- | --- |
| `Meta` | Site title, description, latest collection date and synchronization metadata |
| `Journal` | Journal name, group and ordering |
| `Run` | Collection date, source window, report and checked journals |
| `Paper` | Collected paper metadata, abstract, tags, availability and cached links |
| `PaperInsight` | 1:1 cache metadata for AI-generated method/contribution timestamps, model, and a verified supplementary-material URL; generated text stays in `Paper.method` / `Paper.contribution` |
| `Feedback` | Private active 1–5 ratings |
| `RatingArchive` | Restorable snapshots of private ratings with label/source/count |
| `RecommendationProfile` | User keywords/description, AI enable flag and derived AI keywords/summary |
| `DailyRecommendation` | Frozen per-day recommendation IDs |
| `Favorite` | Private favorites, folders and notes |
| `AiProvider` | Private AI provider configuration and API keys |
| `AppSetting` | Compatibility settings and PDF auto-download option |
| `LocalPdf` | Local PDF relative filename, source and status metadata |

The DB and local PDF directory are private runtime data and must not be used as committed test fixtures. Unit tests create temporary databases with synthetic papers.

## Daily recommendations and recommendation pipeline

1. Collection inserts candidate papers with a collection date and `pool_only` status.
2. `store.get_state` exposes papers grouped by collection date and any saved recommendation snapshot.
3. `POST /api/daily-recommendations/ensure` generates one snapshot for a date with papers; repeated calls reuse the existing snapshot. `POST /api/daily-recommendations/rebuild` refreshes an incomplete snapshot using the latest ratings/profile, while completed snapshots stay frozen.
4. The frontend keeps the order frozen while rating. After all recommended papers are rated, it displays the “今日推荐” group and the remaining non-hidden papers in a second group.

`recommend.py` is pure deterministic local logic inspired by social/content recommendation pipelines. It combines (a) weighted TF-IDF topic similarity and tag affinity to positive/negative ratings, (b) journal affinity, (c) custom keyword and description matching, (d) freshness, (e) exploration novelty with bounded diversity re-ranking across the top candidate pool, and (f) negative-feedback suppression. Cold start returns neutral/no fabricated reasons. Each candidate carries user-facing dimensions (e.g. 主题相近, 关键词匹配, 描述匹配, 期刊偏好, 新鲜度, 探索发现) with percentages and concise Chinese reasons; the frontend `PaperCard` renders these as compact dimension chips under the existing `entry-fit` line. Internal weights are never exposed.

User preference intent is stored in `RecommendationProfile` via `GET/POST /api/recommendation/profile` (`keywords`, `description`, `aiEnabled`). When AI recommendation is disabled or no provider is configured, matching uses only local keyword/description terms. When enabled with a configured active provider, the backend calls `ai.analyze_recommendation_profile` to derive bounded keywords/summary; provider keys remain private, responses never echo keys, and any AI error stores a safe message and falls back to local keyword matching. Saving a profile rebuilds the incomplete current daily snapshot in the frontend so the new intent takes effect immediately.

### Rating archives

Active ratings live in `Feedback`; historical sets are preserved in `RatingArchive`. `POST /api/feedback/archives` snapshots the current non-empty ratings (optionally clearing active ones, which the preferences UI does after two-step confirmation). `POST /api/feedback/archives/{id}/restore` re-enables an archive; if different active ratings exist they are auto-archived first so nothing is lost. `DELETE /api/feedback/archives/{id}` removes only an explicitly confirmed archive. Legacy `/api/feedback/reset` and `/api/feedback/clear` also archive active ratings before clearing, so no API path silently discards history.

## AI insights and supplementary-material links

- `POST /api/interpret` accepts `paperId` and `field` (`method` | `contribution`). It uses the active provider to turn the paper title and abstract into bulleted Simplified Chinese points: method covers algorithms, models, datasets, experimental design or analysis flow; contribution covers conclusions, key findings, evidence and significance. The prompt requires grounding in the supplied title/abstract, keeps professional terms in their English original form, and forbids inventing unsupported details. Existing `method`/`contribution` text is returned as a cache without calling the model; missing abstracts and unconfigured providers are rejected with a clear error.
- Generated answers are stored in `papers.method` / `papers.contribution`; `paper_insights` records `methodGeneratedAt`, `contributionGeneratedAt` and `insightModel`. The frontend renders newline-separated `- ` points as a bulleted list (with the existing expand/collapse action), labels generated text as AI-generated, and keeps rating/recommendation ordering untouched. `contentSignature` includes `aiConfigured`, so an already-open tab can pick up a provider/API-key change on polling or window focus without a reload.
- AI-generated `method` / `contribution` text is display-only and excluded from recommendation feature extraction (the model skips a field when its generated timestamp is present), so on-demand generation cannot change recommendation scores, feature counts or snapshot order.
- `paper_insights.supplementary_url` caches a verified direct supplementary-material URL from the publisher page when one can be established. `GET /api/data` exposes it as `supplementaryUrl`; the DOI area renders a 「补充材料」 link that uses this URL when present and otherwise falls back to the DOI publisher landing page. Links always open in a new tab.

## Frontend modules and routes

| Path | Responsibility |
| --- | --- |
| `frontend/src/App.vue` | Application initialization, first-run gate, tabs, global collection progress, route view and PDF overlay |
| `frontend/src/pages/` | Onboarding (app-level), recommendation, favorites, archive, preferences (profile form + archives) and compact settings pages |
| `frontend/src/components/` | Shared layout, unified paper card, favorite tools, PDF viewer and archive controls |
| `frontend/src/stores/` | Pinia state and cross-page operations, including onboarding and collector progress |
| `frontend/src/services/` | HTTP API functions, including setup, recommendation profile and archive operations |
| `frontend/src/domain/` | Pure sorting, formatting, signatures, prompt and provider preset logic |
| `frontend/src/router/index.ts` | `/recommend`, `/favorites`, `/daily/:date?`, `/preferences`, `/settings` and legacy-date redirect |
| `frontend/src/styles.css` | Sole source for the established visual design |

Pages compose UI and own page-level lifecycle. Reusable behavior belongs in stores/services/domain modules; avoid micro-components and avoid turning a complete page into one oversized component.

## API summary

| Method | Path | Purpose |
| --- | --- | --- |
| GET | `/api/health` | Health and database summary |
| GET/POST | `/api/setup/status`, `/api/setup/data-dir`, `/api/setup/complete` | First-run status, empty data-directory switch and onboarding completion |
| GET | `/api/data` | Papers, reader state, recommendations and local PDF metadata |
| POST | `/api/daily-recommendations/ensure`, `/api/daily-recommendations/rebuild` | Create/retrieve a snapshot or rebuild an incomplete snapshot |
| GET/POST | `/api/recommendation/profile` | Read/save custom recommendation keywords/description and optional AI assistance |
| POST | `/api/feedback`, `/api/feedback/bulk`, `/api/feedback/reset` | Rating operations (reset archives before clearing) |
| GET/POST/DELETE | `/api/feedback/archives`, `/api/feedback/archives/{id}/restore` | List/create, re-enable and delete rating archives |
| POST | `/api/favorites`, `/api/favorites/note`, `/api/favorites/pdf` | Favorite/note/PDF lookup operations |
| GET | `/api/paths` | Effective data/database/PDF paths |
| GET/POST | `/api/collect/status`, `/api/collect/run`, `/api/collect/journals`, `/api/collect/schedule` | Collector status/progress, trigger, grouped journal selection and multiple schedule times |
| POST/GET | `/api/paths/migrate`, `/api/paths/migrate/status` | Start validated background data-directory migration and poll live progress/result |
| GET/POST/PATCH/DELETE | `/api/ai/providers` and provider subroutes | Private provider configuration and connection tests |
| POST | `/api/translate` | Explicit on-demand abstract translation |
| POST | `/api/interpret` | On-demand, cached methods/contribution insight generated from title and abstract; field is `method` or `contribution` |
| GET/POST | `/api/pdf/settings` | PDF auto-download configuration |
| POST | `/api/papers/{id}/pdf/download` | Download/retry a local PDF |
| GET/HEAD | `/api/papers/{id}/pdf` | Serve a validated local PDF |

The server does not expose a frontend route. Vite runs on `127.0.0.1:5173`, with `/api` proxied to `127.0.0.1:8765` by default.

## Run and verify

- Backend: `uv run dailypaper serve` (API-only).
- Frontend: `cd frontend && npm run dev`.
- Linux start script: `./start.sh`; Windows: `start.cmd` or `scripts/start.ps1`.
- Tests: `uv run python -m unittest discover -s tests -v`.
- Frontend checks: `npm run typecheck` and `npm run build`.

Keep the existing UI baseline and verify visual/interaction changes in a real browser at desktop and approximately 390px mobile widths. See [AGENTS.md](../AGENTS.md) for the full contribution workflow and invariants.
