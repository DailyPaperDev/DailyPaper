"""Unified local path configuration.

Priority: explicit argument (CLI --db) > environment variable > local config
file > project default. The config file lives in the ignored ``runtime/``
directory so personal absolute paths never enter version control.
"""

from __future__ import annotations

import json
import os
from pathlib import Path
from typing import Any

from dailypaper.config import DEFAULT_DB_PATH, RUNTIME_DIR

ENV_DB_PATH = "DAILYPAPER_DB_PATH"
ENV_PDF_DIR = "DAILYPAPER_PDF_DIR"
ENV_CONFIG = "DAILYPAPER_PATHS_CONFIG"
DEFAULT_PDF_DIR = RUNTIME_DIR / "pdfs"


class PathConfigError(Exception):
    """Safe, user-facing path configuration error."""


def config_path() -> Path:
    raw = os.environ.get(ENV_CONFIG, "").strip()
    return Path(raw).expanduser().resolve() if raw else (RUNTIME_DIR / "paths.json").resolve()


def load_config() -> dict[str, str]:
    path = config_path()
    if not path.is_file():
        return {}
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        raise PathConfigError(f"路径配置读取失败：{path}") from exc
    if not isinstance(data, dict):
        raise PathConfigError(f"路径配置必须是 JSON 对象：{path}")
    result: dict[str, str] = {}
    for key in ("dbPath", "pdfDir"):
        value = data.get(key)
        if value is None or value == "":
            continue
        if not isinstance(value, str) or not value.strip():
            raise PathConfigError(f"路径配置 {key} 必须是非空字符串")
        result[key] = value.strip()
    return result


def resolve_db_path(explicit: str | Path | None = None) -> Path:
    if explicit:
        return Path(explicit).expanduser().resolve()
    env = os.environ.get(ENV_DB_PATH, "").strip()
    if env:
        return Path(env).expanduser().resolve()
    configured = load_config()
    if configured.get("dbPath"):
        return Path(configured["dbPath"]).expanduser().resolve()
    return DEFAULT_DB_PATH.resolve()


def resolve_pdf_dir() -> Path:
    env = os.environ.get(ENV_PDF_DIR, "").strip()
    if env:
        return Path(env).expanduser().resolve()
    configured = load_config()
    if configured.get("pdfDir"):
        return Path(configured["pdfDir"]).expanduser().resolve()
    return DEFAULT_PDF_DIR.resolve()


def _db_source() -> str:
    if os.environ.get(ENV_DB_PATH, "").strip():
        return "environment"
    return "config" if load_config().get("dbPath") else "default"


def _pdf_source() -> str:
    if os.environ.get(ENV_PDF_DIR, "").strip():
        return "environment"
    return "config" if load_config().get("pdfDir") else "default"


def describe() -> dict[str, Any]:
    return {
        "dbPath": str(resolve_db_path()),
        "pdfDir": str(resolve_pdf_dir()),
        "dbSource": _db_source(),
        "pdfSource": _pdf_source(),
        "configPath": str(config_path()),
        "configExists": config_path().is_file(),
    }


def write_config(*, db_to: str | Path | None = None, pdf_to: str | Path | None = None) -> dict[str, str]:
    """Atomically update the local config. Only called by an explicit migration."""
    data = load_config()
    if db_to:
        data["dbPath"] = str(Path(db_to).expanduser().resolve())
    if pdf_to:
        data["pdfDir"] = str(Path(pdf_to).expanduser().resolve())
    path = config_path()
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(path.name + ".tmp")
    tmp.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    os.replace(tmp, path)
    return data
