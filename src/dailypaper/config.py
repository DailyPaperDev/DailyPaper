"""Project-wide paths and constants.

All repository paths are ASCII and derived from the package location so the
application works from any checkout directory.
"""

from __future__ import annotations

import os
from pathlib import Path

PROJECT_ROOT = Path(__file__).resolve().parents[2]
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

CORS_ORIGINS = tuple(
    origin.strip()
    for origin in os.environ.get(
        "DAILYPAPER_CORS_ORIGINS",
        "http://127.0.0.1:5173,http://localhost:5173,http://127.0.0.1:4173,http://localhost:4173",
    ).split(",")
    if origin.strip()
)
