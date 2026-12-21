# DailyPaper

DailyPaper is a local-first paper recommendation and reading tracker for computational genomics and bioinformatics. It starts with an empty database, collects papers directly from public literature sources, and stores reader state locally.

## Architecture

- **Desktop target:** Tauri 2 + Rust in `frontend/src-tauri/`, with Vue retained in the Tauri WebView and typed IPC for native commands. The Rust shell provides runtime information and SQLx bootstrap data; remaining business routes are migrating in stages.
- **Current business backend:** Python 3.12, FastAPI, SQLAlchemy 2 and SQLite in `src/dailypaper/`. During migration, existing Vue services and HTTP `/api/*` routes remain the compatibility path until their Rust replacements are complete.
- **Rust target stack:** `dailypaper-storage` owns all local data (SQLite schema/migrations, bootstrap, verified legacy import; file data stays under the resolved data directory); `dailypaper-ai`, `dailypaper-pdf` and `dailypaper-collector` own their feature areas, and `dailypaper-api` exposes typed IPC to the Vue frontend. Feature crates use `reqwest` for async HTTP, `rig` for AI provider features, `pdf4rag` for PDF-to-Markdown, `rayon` for CPU-bound parallel work, and `tracing` for diagnostics. Core/runtime/storage/paths/collector/ai/pdf crates are in place; storage owns transactional collection-batch persistence, onboarding metadata, validated atomic private files under the data directory, explicit verified data-directory migration, verified local ZIP backup/restore, AI provider/feature settings and translation/insight caches, collector orchestrates providers via `reqwest` + `roxmltree`, persists config/state/staging through storage and manages progress/scheduling, AI uses `rig` with translation, full-text methods/contribution insights and recommendation-profile expansion wired through typed IPC, and PDF uses streaming `reqwest`, OpenAlex/Unpaywall lookup, per-paper locked `PdfService` orchestration, validated `FullTextService` `pdf4rag` Markdown/image cache with Europe PMC JATS fallback, stored PDF metadata/annotations with typed IPC and embedded PDFium.
- **Frontend:** Vue 3, TypeScript, Pinia, Vue Router and Vite in `frontend/`. The PDF reader uses the locally bundled PDFium WebAssembly engine (`@embedpdf/engine` + headless `@embedpdf/vue`); no runtime CDN or icon package is used.
- **Paper source:** Europe PMC and PubMed; validated collection results are inserted into the database in a transaction (including normalized keyword rows). No bundled paper corpus or `content/` directory is required.
- **Local data:** the Python app defaults to `<project>/runtime/`; Tauri debug keeps that location for compatibility, while packaged Tauri defaults to `<app-data>/data`. Tauri stores the selected data-directory path in a private app-data `data-location.json` so startup can restore it; use `DAILYPAPER_DATA_DIR` to explicitly override.

The Vite development server proxies `/api` to `http://127.0.0.1:8765` for the current Python backend. The backend never serves HTML or frontend build output. The Tauri shell uses hash-based in-app routing, a custom frameless titlebar (app icon only, drag/double-click maximize, theme toggle, update check, collector progress pill, window controls and a shrinking Chrome-style PDF tab strip with text-only active highlight), a collapsible desktop navigation rail, external HTTP(S) links opened in the system browser, kept-alive PDF reader state across page switches, and OS app-data for logs plus the persistent data-directory pointer; application icons are generated from `frontend/public/favicon.svg`. Tauri initializes the selected SQLite database and serves its lightweight bootstrap, first-run setup/path migration, rating/archive and favorite/note/favorites-page reads and mutations plus favorites Markdown export, collector, AI settings/translation/full-text insights/recommendation-profile save and PDF/annotation operations over IPC; remaining business APIs are still migrating.

## Features

- Complete paper pool (论文池) showing every collected paper, including `poolOnly` and 1-star/not-interested entries; filter by collection day or journal, sort by publication time (newest/oldest) or other keys, and paginate. Daily recommendations are selected from the same pool candidates.
- Page-scoped API payloads: `/api/data` is a lightweight bootstrap (metadata, summary counts and a state signature); recommendation, paper-pool, favorites and preferences views load only their current page/filtered data, and mutation endpoints return only the affected records.
- Streamlined paper cards: abstracts/methods/contributions remain multi-line and expandable; the title is the sole DOI link, resource/action entries use inline icons with single-character badges when no icon fits (`附`, `数`, `链`), and the chosen rating collapses with animated hover/focus expansion for reselection.
- Clickable card keywords aggregate related papers in the pool: normalized `keywords` / `paper_keywords` tables mirror paper tags idempotently, `GET /api/keywords` returns counts, `GET /api/pool?keyword=...` filters the complete pool, and `/daily?keyword=...` keeps the active keyword visibly clearable alongside date/journal/search filters.
- Compact resource icons distinguish brands and data sources (GitHub, GitLab, Gitee, Hugging Face, Kaggle, Zenodo, Figshare, OSF, Mendeley, ORCID, arXiv, PubMed, etc.) without runtime icon/CDN requests. Hover/focus shows a full-title tooltip above the icon (never covered by the pointer) and highlights the icon itself in its type color; PDF uses a dedicated PDF icon with red highlight; Zenodo and Kaggle use clear symbol marks; repeated links of the same kind collapse into one icon with a count badge and a clickable link panel above it.
- A circular back-to-top button with an upward arrow appears at the bottom-right when scrolled to the bottom of a long page and smoothly returns to the top.
- Paginated paper lists on 每日推荐, 论文池 and 收藏夹, with a top-of-list 每页篇数 selector (10/20/50, persisted locally) and previous/next page controls.
- URL-synced page and operation state: recommendation/favorites/pool filters, sorting, pagination and pool dates; global hidden-card, expanded card fields, Chinese abstract view, onboarding step/replay, settings panels/provider editing and PDF page/zoom/fit/notes/annotation selection live in the query string. Refresh, direct links and browser back/forward restore the same view; closing a viewer/onboarding/settings panel cleans its parameters while preserving unrelated state. Invalid or oversized query values are ignored/canonicalized, and sensitive drafts (API keys, notes, path input, preference text) are never written to the URL. See [frontend.md](docs/architecture/frontend.md#url-状态同步).
- Multi-signal explainable recommendations (topic/tag similarity, journal affinity, custom keywords/description, freshness, exploration/diversity and positive/negative feedback); cards show user-friendly dimensions instead of only raw keywords, and rating does not reorder the visible list.
- Custom recommendation keywords or free-text description with optional AI-assisted expansion (only when the reader enables AI recommendation with a configured provider; otherwise local keyword/description matching is used, with safe fallback on AI errors).
- Rating archives: archiving/resetting saves a restorable snapshot first, archived ratings can be re-enabled later (current ratings are auto-archived before restore), and archives use explicit delete confirmation.
- Favorites, notes, PDF lookup/download/viewing (no fixed PDF file-size cap; downloaded state is persisted in SQLite and reconciled from the Rust local PDF list on the favorites page), and Markdown export.
- In-app high-fidelity PDF reader: local PDFs render through PDFium WASM in a Web Worker with sharp re-rendering at every zoom (512px deep-zoom tiles), continuous scrolling, text selection and horizontal/vertical scrollbars; the original PDF is left untouched. Selecting text previews the current mark color and opens a compact toolbar: a single current-color brush dot (hover, click or tap expands the color palette without applying a mark) is separated from the text-operation icons for highlight, underline, strikeout or adding a note, and a selection spanning multiple pages is saved as one annotation with per-page quads; notes are edited in the sidebar, saved automatically, and stored in SQLite (`pdf_annotations`) independent of the PDF file. The reader follows the global light/dark theme while the paper stays true white, locks background page scrolling while open, and renders custom vertical/horizontal scrollbars that stay clickable on desktop and narrow screens; the annotation sidebar scrolls without showing a native scrollbar, and clicking a note or annotation jumps directly to its mark. The reader is lazy-loaded, uses icon-only controls with tooltips/accessibility labels and concise empty states, and falls back to the browser iframe (including for locked PDFs) only when needed.
- Global light/dark theme: starts from `prefers-color-scheme` (live system changes), and the top-bar icon toggle (`#theme-toggle`, tooltip and aria-label only) persists an explicit choice in `localStorage` (`dailypaper.theme`; legacy `dailypaper.pdfTheme` is migrated automatically). All pages, cards, forms, overlays, tooltips, toasts, resource panels, icon hovers, onboarding and the PDF reader shell use semantic color tokens in `frontend/src/styles.css`; light mode keeps the existing baseline.
- On-demand abstract translation and AI-generated methods/contribution insights through configurable AI providers. Stored abstracts are normalized to plain text (HTML/JATS tags and entities removed, with math comparisons and block boundaries preserved); existing abstracts and cached translations are repaired idempotently at startup. Methods and contributions are summarized from the full article (local PDF, open-access PDF, or Europe PMC full-text XML); if no full text can be obtained, generation is refused with a clear message instead of falling back to the abstract. PDF parsing uses the guttersnipe Python API in local-only mode: Markdown and extracted images are cached under the data directory. Insights are bulleted Chinese points that keep technical terms in English and are cached locally. AI is optional.
- A compact supplementary-material icon (`附`) only when a verified direct supplementary-material URL is available; otherwise no duplicate fallback is shown because the title already links to the DOI/publisher page.
- Scheduled and manually triggered literature collection, with parallel source/batch fetching, live progress and per-source errors.
- Resilient public-source requests: Europe PMC long queries are partitioned by journal ISSN groups, PubMed uses form POST with GET fallback, and transient 408/429/5xx failures are retried.
- First-run onboarding for data directory, journal selection and optional AI provider/API key.
- Compact user-focused settings; AI provider forms expand only when needed.
- Configurable multiple daily collection times (Asia/Shanghai) stored in the local collector configuration.
- In-settings data-directory migration: validates a new empty absolute path, copies and verifies the database, PDFs and local configuration with live stage/percentage progress, keeps the old directory as a backup, and switches the running service to the new path.
- Local ZIP backup and verified restore for the SQLite database and downloaded PDFs.

## Quick start

Requirements for the current web workflow: Python 3.12, [uv](https://docs.astral.sh/uv/), Node.js and npm. The Tauri desktop shell additionally requires Rust 1.95+ and the native build dependencies listed in [verification.md](docs/workflows/verification.md).

```sh
uv sync
uv run dailypaper serve
```

In another terminal:

```sh
cd frontend
npm install
npm run dev
```

Open `http://127.0.0.1:5173/`. The first backend launch creates the data directory, database schema, and default application metadata. A fresh installation opens a short onboarding flow: choose the local data directory, select journals, optionally configure an AI provider/key, then collect the first papers. No AI key or preloaded files are required; collection can also be started from **每日推荐**.

### Tauri desktop shell (migration in progress)

Run the existing Python API in one terminal, then launch the Vue UI inside Tauri in another:

```sh
uv run dailypaper serve
```

```sh
cd frontend
npm install
npm run tauri:dev
```

This currently exercises the frameless custom titlebar (app icon only, PDF multi-tabs, native window controls), external links opened in the system browser, Rust IPC runtime-info/local-PDF-state commands and desktop sidebar navigation; existing business features still use the Python API in development. The packaged Tauri shell is **not yet a standalone replacement** until all business services and data migration are ported to Rust.

### Start scripts

Linux:

```sh
chmod +x start.sh
./start.sh
```

Windows: run the root `start.cmd`, or use PowerShell:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/start.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/stop.ps1
```

The start scripts check service health and open the frontend. Linux writes logs and PID files under the data directory. Set `DAILYPAPER_NO_BROWSER=1` to skip opening a browser on Linux.

## Data directory and configuration

The default data directory is `runtime/`. Set `DAILYPAPER_DATA_DIR` before starting the application to use another directory. It contains:

The table below describes the current Python backend and Tauri debug data layout. Packaged Tauri defaults to `<OS app-data>/data`; it keeps the selected absolute data-directory path in `<OS app-data>/data-location.json` so later launches can restore it. This location record does not move or migrate database/PDF files.

| Path | Purpose |
| --- | --- |
| `radar.db` | Papers, ratings and rating archives, recommendation profile, favorites, notes, translations, AI insight metadata, provider settings, PDF metadata and PDF annotations/notes (`pdf_annotations`) |
| `pdfs/` | Downloaded open-access PDFs |
| `fulltext-cache/` | Reusable per-paper full-text cache: Markdown, extracted PNG images and `meta.json`. Tauri writes `pdf4rag` metadata and validates schema/parser/PDF fingerprint/image list before reuse; the Python compatibility backend uses `guttersnipe` and its cache entries are rebuilt when parsed by Tauri |
| `config/collector.json` | First-run copy of the bundled collection defaults; safe to customize locally |
| `collector-state.json` | Collection history and de-duplication state |
| `collector-journals.json` | The selected journal filter |
| `paths.json` | Optional data-directory/database/PDF path configuration written by onboarding or explicit migration |
| `logs/` | Start-script logs |

`DAILYPAPER_DB_PATH` and `DAILYPAPER_PDF_DIR` can override individual locations. `DAILYPAPER_PATHS_CONFIG` selects a different path configuration file. A custom collector configuration can be selected with `DAILYPAPER_COLLECTOR_CONFIG`. During first-run onboarding, an empty installation can select another data directory; existing papers or reader data are never moved implicitly and must use `dailypaper migrate`. The start scripts honor a saved `dataDir` in `runtime/paths.json` when `DAILYPAPER_DATA_DIR` is not explicitly set.

| Variable | Purpose |
| --- | --- |
| `DAILYPAPER_DATA_DIR` | Shared local data directory (default: `runtime/`) |
| `DAILYPAPER_DB_PATH` | SQLite database override |
| `DAILYPAPER_PDF_DIR` | PDF directory override |
| `DAILYPAPER_PATHS_CONFIG` | Path configuration file override |
| `DAILYPAPER_COLLECTOR_CONFIG` | Collector configuration override |
| `DAILYPAPER_COLLECTOR_EMAIL` | Optional contact email sent to collection services |
| `DAILYPAPER_CORS_ORIGINS` | Comma-separated backend CORS allowlist |
| `VITE_API_PROXY_TARGET` | Backend address for the Vite proxy (default: `http://127.0.0.1:8765`) |
| `VITE_API_BASE_URL` | Direct API base URL for frontend deployments; empty uses `/api` |

Protect and back up the data directory: the database can contain private reading history and AI API keys. Do not commit the data directory, database, PDFs, logs, or backups.

## CLI

```sh
uv run dailypaper serve [--open]
uv run dailypaper status
uv run dailypaper hints
uv run dailypaper collect --dry-run
uv run dailypaper collect --apply
uv run dailypaper backup --output /safe/location/dailypaper.zip
uv run dailypaper backup-check /safe/location/dailypaper.zip
uv run dailypaper restore /safe/location/dailypaper.zip --dry-run
uv run dailypaper restore /safe/location/dailypaper.zip
uv run dailypaper restore /safe/location/dailypaper.zip --overwrite
uv run dailypaper migrate --db-to /new/location/radar.db --pdf-to /new/location/pdfs
```

Restore verifies checksums and SQLite integrity before changing files. It refuses to overwrite existing data unless `--overwrite` is specified; overwrite first creates a `.rollback.zip` next to the database. Stop the running server before restoring. Backups contain sensitive database data, including any configured API keys.

Collection supports `--source pubmed|europepmc`, `--since`, `--until`, `--collected-date`, and `--limit`. `--apply` stores validated new candidates directly in SQLite; no paper content file is read or written. Collection defaults are copied from `config/collector.json` into the data directory on first `serve`.

## Project layout

```text
src/dailypaper/
  api.py                FastAPI API
  annotations.py        Local PDF annotation/note CRUD and validation
  backup.py             Verified local backup and restore
  onboarding.py         First-run status, empty data-directory switch and completion flag
  db.py                 SQLAlchemy ORM, schema initialization and sessions
  paths.py              Shared data-directory and resource-path resolution
  migration.py          Explicit database/PDF migration
  store.py              State, recommendation snapshots and reader operations (mutations return slim results)
  paper_pool.py         Shared paper-pool collection-day grouping and sorting rules
  fulltext.py           Full-article retrieval and cached guttersnipe Markdown/image parsing for AI insights
  page_data.py          Page-scoped API payloads: bootstrap, paper pool/recommendations/favorites pages and compact preferences
  collector/            Public-source providers, normalization, progress, atomic local JSON files and DB ingestion
  cli.py                Command-line entry point
frontend/src/
  pages/                Route-level pages plus app-level onboarding page
  components/           Shared paper, layout and paper-pool controls
  stores/               Pinia application and feature state
  services/             API clients
  domain/               Typed pure logic and DOM helpers (fit explanation, formatting, provider presets, inline icons, resource recognition, delegated tooltips, PDF annotation geometry, URL state parsing)
  composables/          Document title, shared server-pagination, URL query writers and global URL state sync
frontend/src-tauri/     Tauri desktop shell and Rust backend (migration in progress)
  crates/
    dailypaper-core/    Shared Rust errors and domain types
    dailypaper-api/     Thin Tauri IPC commands for runtime info, external link opening, bootstrap, legacy data import, setup/onboarding, path migration, collector control/schedule/journals, AI settings/providers/translation/insights/recommendation profile and PDF settings/downloads/local state/annotations
    dailypaper-runtime/ OS data/log directories, tracing, external URL validation/launch and runtime API
    dailypaper-storage/ All local data management: SQLx migrations, health/bootstrap APIs, verified legacy data import, paper source metadata (`paper_sources`), transactional collection batches, validated atomic private files and AI provider/feature/cache storage
    dailypaper-paths/   App-data data-location pointer, path-config read/write and runtime path resolution API
    dailypaper-collector/ Paper-source config/models, storage-backed state/staging/journals, normalization/dedup, reqwest HTTP retry/rate-limit client, Europe PMC/PubMed async providers, source metadata mapping, orchestration service, progress snapshots and collector manager/scheduler
    dailypaper-ai/      AI provider validation/redaction, safe errors, rig-backed completions and translation/insight/recommendation tasks
    dailypaper-pdf/     Safe PDF URL/file policy, streaming reqwest download, open-access lookup, PdfService orchestration/local PDF bytes, FullTextService cache/Europe PMC JATS fallback and pdf4rag full-text Markdown parsing
tests/                  Offline tests using synthetic paper records (including recommendation v2/archives/profile/page-scoped APIs, PDF download and PDF annotations)
docs/                   Layered workflows, architecture and feature documentation
config/collector.json   Public collection defaults (not a paper corpus)
scripts/                Windows start/stop scripts
start.sh                Linux start script
```

## Documentation

Detailed documentation is layered under [`docs/`](docs/README.md):

- [Documentation map and mandatory doc-update rules](docs/README.md)
- [Development workflow](docs/workflows/development.md) and [verification](docs/workflows/verification.md)
- [Architecture](docs/architecture/overview.md): [backend](docs/architecture/backend.md), [frontend](docs/architecture/frontend.md), [data](docs/architecture/data.md)
- Feature docs: [recommendations](docs/features/recommendations.md), [paper reading & AI](docs/features/paper-reading.md), [collection](docs/features/collection.md), [onboarding & settings](docs/features/onboarding-settings.md), [data management](docs/features/data-management.md)
- [`AGENTS.md`](AGENTS.md) is the repository file index. Every development must update the affected documentation listed in the docs update matrix.

Tests use temporary databases and synthetic records; they do not require private runtime data, API keys, or network access.

## Development and tests

```sh
uv sync --locked
uv run python -m unittest discover -s tests -v
cd frontend
npm run typecheck
npm run build
```
