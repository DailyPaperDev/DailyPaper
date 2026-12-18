"""Project-wide paths and constants.

All repository paths are ASCII and derived from the package location so the
application works from any checkout directory.
"""

from __future__ import annotations

from pathlib import Path

PROJECT_ROOT = Path(__file__).resolve().parents[2]
FRONTEND_DIR = PROJECT_ROOT / "frontend"
CONTENT_DIR = PROJECT_ROOT / "content"
CONTENT_PATH = CONTENT_DIR / "papers.json"
RUNTIME_DIR = PROJECT_ROOT / "runtime"
DEFAULT_DB_PATH = RUNTIME_DIR / "radar.db"

APP_NAME = "DailyPaper"
DEFAULT_HOST = "127.0.0.1"
DEFAULT_PORT = 8765

AI_BASE_URL = "https://opencode.ai/zen/go/v1"
AI_MODEL = "deepseek-v4.1-flash"
AI_SESSION_HEADER = "codex-cli"
